//! Read-only companion to the local SkyUse installation. No Python execution,
//! session, capture, input, API keys, remote requests or lifecycle operations.
use crate::profile::Result;
use serde_json::Value;

#[tauri::command]
pub async fn skyuse_status(app: tauri::AppHandle) -> Result<Value> {
    #[cfg(windows)]
    return crate::worker(move || {
        let library = crate::data_dir(&app)
            .ok()
            .map(|dir| dir.join("profiles.json"));
        Ok(local::snapshot(library.as_deref()))
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = app;
        Ok(Value::Null)
    }
}

#[cfg(any(windows, test))]
mod local {
    use crate::profile::{Kind, Library};
    use crate::supervisor::{CHECKPOINT, DECIDE, DECISION};
    use reqwest::{blocking::Client, redirect::Policy, Url};
    use serde::Deserialize;
    use serde_json::{json, Value};
    use std::{collections::BTreeMap, fs, io::Read, path::Path, time::Duration};

    const CLEF: &str = "Cloudflare/clef-flash";
    const D3: &str = "vllm-sr/d3-flash";
    const MAX_CONFIG: u64 = 64 * 1024;
    #[derive(Deserialize, Default, Clone, Copy)]
    #[serde(deny_unknown_fields)]
    struct Schedule {
        parallel: Option<u8>,
        stagger_ms: Option<u16>,
        latency_target_ms: Option<u16>,
    }

    #[derive(Deserialize)]
    struct Endpoint {
        model: String,
        url: String,
        protocol: Option<String>,
        live: Option<Schedule>,
        #[serde(default)]
        allow_remote_images: bool,
    }

    // User endpoints are separate from the bundled YAML. If a newer SkyUse
    // configuration is not understood, never report an older local default.
    fn custom_config(raw: &str) -> Option<Endpoint> {
        let value: Value = serde_json::from_str(raw).ok()?;
        if value.as_object()?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "url"
                    | "model"
                    | "protocol"
                    | "live"
                    | "token_env"
                    | "timeout_s"
                    | "allow_remote_images"
            )
        }) {
            return None;
        }
        if let Some(name) = value.get("token_env") {
            let name = name.as_str()?;
            if name.len() > 127
                || name.starts_with(|c: char| c.is_ascii_digit())
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return None;
            }
        }
        if let Some(timeout) = value.get("timeout_s") {
            let t = timeout.as_f64()?;
            if t <= 0.0 || t > 120.0 {
                return None;
            }
        }
        if let Some(live) = value.get("live") {
            if !live.is_object()
                || ["parallel", "stagger_ms"]
                    .iter()
                    .any(|k| live.get(*k).is_some_and(Value::is_null))
            {
                return None;
            }
        }
        let ep: Endpoint = serde_json::from_value(value).ok()?;
        if ep.protocol.is_none()
            || !ep
                .model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:/@+-".contains(&c))
        {
            return None;
        }
        Some(ep)
    }

    #[derive(Deserialize)]
    struct Profile {
        model: String,
        port: u16,
    }

    #[derive(Default, Deserialize)]
    struct Serving {
        #[serde(default)]
        profiles: BTreeMap<String, Profile>,
    }

    #[derive(Deserialize)]
    struct Settings {
        decision: Endpoint,
        grounding: Option<Endpoint>,
        planner: Option<Endpoint>,
        decision_mode: Option<String>,
        #[serde(default)]
        manage_live_model: bool,
        #[serde(default)]
        live: Schedule,
        #[serde(default)]
        serving: Serving,
    }

    fn bounded(path: &Path) -> Option<String> {
        let info = fs::symlink_metadata(path).ok()?;
        if !info.is_file() || info.len() > MAX_CONFIG {
            return None;
        }
        let mut data = String::new();
        fs::File::open(path)
            .ok()?
            .take(MAX_CONFIG + 1)
            .read_to_string(&mut data)
            .ok()?;
        (data.len() as u64 <= MAX_CONFIG).then(|| data.trim_start_matches('\u{feff}').to_owned())
    }

    // Configuration only. No credentials, requests or additional model process.
    enum MotionBinding {
        Supervisor,
        Local {
            origin: String,
            model: String,
            shared: bool,
        },
    }

    fn base_url(url: &str) -> &str {
        let url = url.trim_end_matches('/');
        url.strip_suffix("/v1").unwrap_or(url)
    }

    impl MotionBinding {
        fn shares_vision(&self, image: &Endpoint) -> bool {
            matches!(self, Self::Local { origin, model, shared: true }
                if image.protocol.as_deref().unwrap_or("systemone") == "systemone"
                    && *model == image.model && base_url(&image.url) == origin.as_str())
        }

        fn annotate(&self, status: &mut Value, path: Option<&Path>) {
            match self {
                Self::Supervisor => status["motionUsesDecision"] = json!(true),
                Self::Local {
                    origin,
                    model,
                    shared,
                } => {
                    if *shared && status["motionOnVision"] != true {
                        return;
                    }
                    let Some(lib) = path.and_then(|p| Library::load(p).ok().flatten()) else {
                        return;
                    };
                    // Only existing card IDs cross the webview boundary. No inferred
                    // host mappings, remote aliases, model names or connection data.
                    let matches: Vec<_> = lib
                        .profiles
                        .iter()
                        .filter(|p| {
                            if p.kind != Kind::Endpoint
                                || lib.selected_model(&p.id) != Some(model.as_str())
                            {
                                return false;
                            }
                            base_url(&p.url) == origin.as_str()
                        })
                        .map(|p| &p.id)
                        .collect();
                    if !matches.is_empty() {
                        status["motionProfiles"] = json!(matches);
                    }
                }
            }
        }
    }

    fn motion_binding(raw: &str) -> Option<MotionBinding> {
        let mut m: BTreeMap<String, Value> = serde_json::from_str(raw).ok()?;
        let url = m.remove("url")?;
        let origin = url.as_str()?;
        let model = m.remove("model")?;
        let model = model.as_str()?;
        let auth = m.remove("auth").unwrap_or(json!("local"));
        let protocol = m.remove("protocol");
        let checkpoint = m.remove("checkpoint").unwrap_or(json!(""));
        let token = m.remove("token_env").unwrap_or(json!(""));
        let timeout = m.remove("timeout_s").unwrap_or(json!(3)).as_f64()?;
        let live = m.remove("live").unwrap_or(json!({}));
        let valid_schedule = live.as_object()?.iter().all(|(k, v)| match k.as_str() {
            "parallel" => matches!(v.as_u64(), Some(1..=16)),
            "stagger_ms" => matches!(v.as_u64(), Some(0..=3000)),
            "latency_target_ms" => v.is_null() || matches!(v.as_u64(), Some(50..=3000)),
            _ => false,
        });
        if !m.is_empty() || !valid_schedule || timeout <= 0.0 || timeout > 15.0 {
            return None;
        }
        if auth == "asus" {
            return (protocol.as_ref().is_none_or(|v| v == "decide")
                && Some(origin) == DECIDE.strip_suffix("/v1/decide")
                && model == DECISION
                && checkpoint == CHECKPOINT
                && token == "")
                .then_some(MotionBinding::Supervisor);
        }
        let port = origin
            .strip_prefix("http://127.0.0.1:")
            .or_else(|| origin.strip_prefix("http://[::1]:"))?;
        let token = token.as_str()?;
        let id = |s: &str| {
            s.len() <= 256
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._:/@+-".contains(&c))
        };
        let shared = match auth.as_str()? {
            "shared"
                if protocol.as_ref().is_some_and(|v| v == "systemone")
                    && token.is_empty()
                    && checkpoint == "" =>
            {
                true
            }
            "local" if protocol.as_ref().is_none_or(|v| v == "decide") => false,
            _ => return None,
        };
        if port.parse::<u16>().ok()? == 0
            || port.starts_with('0')
            || !port.bytes().all(|c| c.is_ascii_digit())
            || model.is_empty()
            || !id(model)
            || !id(checkpoint.as_str()?)
            || token.len() > 127
            || token.starts_with(|c: char| c.is_ascii_digit())
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return None;
        }
        Some(MotionBinding::Local {
            origin: origin.to_owned(),
            model: model.to_owned(),
            shared,
        })
    }

    // Only the exact IDs of known public models enter the UI. A custom name
    // can itself contain an account identifier or a credential.
    fn known(id: &str) -> Option<&'static str> {
        [
            CLEF,
            D3,
            "eschatialabs/Deixis-4B",
            "Qwen/Qwen2.5-VL-32B-Instruct",
            "ByteDance-Seed/UI-TARS-1.5-7B",
        ]
        .into_iter()
        .find(|k| id == *k)
    }

    fn endpoint(ep: &Endpoint) -> Option<(Url, bool)> {
        if ep.model.is_empty()
            || ep.model.len() > 256
            || ep.url.len() > 1024
            || !ep.url.is_ascii()
            || ep
                .url
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || "\\@%?#".contains(c))
        {
            return None;
        }
        // Avoid treating non-canonical IPv4 addresses such as 127.1 as
        // loopback when the installed companion regards them as external.
        let (_, address) = ep.url.split_once("://")?;
        let (authority, path) = address.split_once('/').unwrap_or((address, ""));
        let bare = authority
            .strip_prefix("[::1]")
            .map(|_| "[::1]")
            .unwrap_or_else(|| authority.split(':').next().unwrap_or_default());
        let mut url = Url::parse(&ep.url).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !matches!(path, "" | "v1" | "v1/")
            || !bare.eq_ignore_ascii_case(url.host_str()?)
            || (bare != "[::1]"
                && !bare
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c)))
            || url.port() == Some(0)
        {
            return None;
        }
        let remote = !matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        if remote && (url.scheme() != "https" || !ep.allow_remote_images) {
            return None;
        }
        url.set_path("/v1/models");
        Some((url, remote))
    }

    fn probe(client: &Client, url: Url, model: &str) -> &'static str {
        // This check matches SkyUse's readiness criterion, not process names
        // or GPU activity. Never follow redirects, even to another local port.
        let res = match client.get(url).send() {
            Ok(res) => res,
            Err(e) if e.is_timeout() => return "timeout",
            Err(_) => return "unreachable",
        };
        match res.status().as_u16() {
            401 | 403 => return "auth",
            200 => {}
            _ => return "unconfirmed",
        }
        let mut bytes = Vec::new();
        if res.take(262145).read_to_end(&mut bytes).is_err() || bytes.len() > 262144 {
            return "unconfirmed";
        }
        let Ok(payload) = serde_json::from_slice::<Value>(&bytes) else {
            return "unconfirmed";
        };
        let Some(list) = payload["data"].as_array() else {
            return "unconfirmed";
        };
        if list.iter().any(|row| row["id"].as_str() == Some(model)) {
            "ready"
        } else {
            "different"
        }
    }

    fn observe(cfg: Settings, custom: Option<Endpoint>, client: &Client) -> Option<Value> {
        let ep = custom.as_ref().unwrap_or(&cfg.decision);
        let is_custom = custom.is_some() || ep.protocol.is_some();
        let (url, remote) = endpoint(ep)?;
        if !is_custom && (remote || known(&ep.model).is_none() || url.scheme() != "http") {
            return None;
        }
        let protocol = match ep.protocol.as_deref() {
            Some("systemone") => "systemone",
            Some("openai") => "openai",
            None if !is_custom => "systemone",
            _ => return None,
        };
        let enabled = match cfg.decision_mode.as_deref() {
            None | Some("model") => true,
            Some("events") => false,
            _ => return None,
        };
        let schedule = if is_custom {
            ep.live.unwrap_or_default()
        } else {
            cfg.live
        };
        let cap = if remote { 1 } else { 16 };
        let count = schedule.parallel.unwrap_or(1);
        let stagger = schedule.stagger_ms.unwrap_or(0);
        if count == 0
            || count > cap
            || stagger > 3000
            || schedule
                .latency_target_ms
                .is_some_and(|x| !(50..=3000).contains(&x))
        {
            return None;
        }
        let valid_profile = |key: &str, id: &str| {
            cfg.serving
                .profiles
                .get(key)
                .filter(|p| p.port >= 1024 && p.model == id)
        };
        let profiles = [("clef", CLEF), ("d3", D3)];
        let managed = !is_custom
            && enabled
            && cfg.manage_live_model
            && protocol == "systemone"
            && profiles.iter().any(|(key, id)| {
                ep.model == *id
                    && valid_profile(key, id).is_some_and(|p| {
                        ep.url.trim_end_matches('/') == format!("http://127.0.0.1:{}", p.port)
                    })
            });
        let alternatives: Vec<_> = profiles
            .iter()
            .filter(|(k, id)| *id != ep.model && valid_profile(k, id).is_some())
            .map(|(_, id)| *id)
            .collect();
        let role = |ep: &Endpoint, url, remote: bool, protocol: &str| {
            let service = if remote {
                "external"
            } else {
                probe(client, url, &ep.model)
            };
            json!({"model":known(&ep.model),"protocol":protocol,"service":service})
        };
        let auxiliary = |ep: &Endpoint| {
            let (url, remote) = endpoint(ep)?;
            if remote || known(&ep.model).is_none() {
                return None;
            }
            Some(role(ep, url, false, "openai"))
        };
        let (primary, grounding, planner) = std::thread::scope(|s| {
            let g = s.spawn(|| cfg.grounding.as_ref().and_then(auxiliary));
            let p = s.spawn(|| cfg.planner.as_ref().and_then(auxiliary));
            (
                role(ep, url, remote, protocol),
                g.join().ok().flatten(),
                p.join().ok().flatten(),
            )
        });
        Some(json!({
            "source": if remote{"external"}else if is_custom{"custom"}else if managed{"managed"}else{"local"},
            "enabled":enabled,"onDemand":managed,"decision":primary,
            "grounding":grounding,"planner":planner,"otherProfiles":alternatives,
            "schedule":{"parallel":count,"stagger":stagger,"target":schedule.latency_target_ms,"limit":cap}
        }))
    }

    fn read(
        path: &Path,
        override_path: &Path,
        required: bool,
        motion: Option<&MotionBinding>,
    ) -> Option<Value> {
        let yaml = bounded(path)?;
        let cfg: Settings = serde_saphyr::from_str(&yaml).ok()?;
        let custom = if required || override_path.try_exists().ok()? {
            Some(custom_config(&bounded(override_path)?)?)
        } else {
            None
        };
        let shared =
            motion.is_some_and(|m| m.shares_vision(custom.as_ref().unwrap_or(&cfg.decision)));
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_millis(650))
            .connect_timeout(Duration::from_millis(350))
            .build()
            .ok()?;
        let mut state = observe(cfg, custom, &client)?;
        if shared && state["enabled"] == true && state["source"] != "external" {
            state["motionOnVision"] = json!(true);
        }
        Some(state)
    }

    #[cfg(windows)]
    pub(super) fn snapshot(library: Option<&Path>) -> Value {
        use std::path::{Component, PathBuf, Prefix};
        let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
            return Value::Null;
        };
        let dir = base.join("SkydiveLocal/scripts");
        if !dir.join("skydive_pipeline/config.py").is_file() {
            return Value::Null;
        }
        let uncertain = json!({"source":"unknown"});
        let override_file = std::env::var_os("SKYUSE_MODEL_CONFIG").map(PathBuf::from);
        let path = override_file
            .clone()
            .unwrap_or_else(|| base.join("SkyUse/model.json"));
        let local_file = |file: &Path| {
            file.is_absolute()
                && matches!(file.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        };
        if !local_file(&path) {
            return uncertain;
        }
        let motion = std::env::var_os("SKYUSE_MOTION_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| path.with_file_name("motion.json"));
        let binding = if dir.join("skydive_pipeline/motion_service.py").is_file()
            && local_file(&motion)
            && !motion.as_os_str().eq_ignore_ascii_case(path.as_os_str())
        {
            bounded(&motion).and_then(|raw| motion_binding(&raw))
        } else {
            None
        };
        let mut status = read(
            &dir.join("config.yaml"),
            &path,
            override_file.is_some(),
            binding.as_ref(),
        )
        .unwrap_or(uncertain);
        if let Some(binding) = binding {
            binding.annotate(&mut status, library);
        }
        status
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{io::Write, net::TcpListener};
        const SAMPLE:&str="decision:\n  model: Cloudflare/clef-flash\n  url: http://127.0.0.1:8101\nmanage_live_model: true\nlive: { parallel: 8, stagger_ms: 50, latency_target_ms: 780 }\nserving:\n  profiles:\n    clef: { model: Cloudflare/clef-flash, port: 8101 }\n    d3: { model: vllm-sr/d3-flash, port: 8100 }\n";
        #[test]
        fn idle_and_verified_live_are_separate() {
            for (id, status) in [(CLEF, "ready"), ("other", "different")] {
                let sock = TcpListener::bind("127.0.0.1:0").unwrap();
                let addr = sock.local_addr().unwrap();
                let cfg: Settings =
                    serde_saphyr::from_str(&SAMPLE.replace("8101", &addr.port().to_string()))
                        .unwrap();
                let worker = std::thread::spawn(move || {
                    let (mut s, _) = sock.accept().unwrap();
                    let mut buf = [0; 1536];
                    let n = s.read(&mut buf).unwrap();
                    let req = String::from_utf8_lossy(&buf[..n]);
                    assert!(
                        req.starts_with("GET /v1/models ")
                            && !req.to_lowercase().contains("authorization:")
                    );
                    let body = json!({"data":[{"id":id}]}).to_string();
                    write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    )
                    .unwrap();
                });
                let client = Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(2))
                    .build()
                    .unwrap();
                let r = observe(cfg, None, &client).unwrap();
                worker.join().unwrap();
                assert_eq!(r["onDemand"], true);
                assert_eq!(r["otherProfiles"], json!([D3]));
                assert_eq!(r["decision"]["service"], status);
                assert_eq!(r["schedule"]["target"], 780);
                let cfg = serde_saphyr::from_str(&SAMPLE.replace("8101", &addr.port().to_string()))
                    .unwrap();
                let idle = observe(cfg, None, &client).unwrap();
                assert_eq!(idle["source"], "managed");
                // A closed loopback port can time out on Windows or refuse
                // immediately. Neither result proves the weights are loaded.
                assert!(matches!(
                    idle["decision"]["service"].as_str(),
                    Some("unreachable" | "timeout")
                ));
            }
        }

        #[test]
        fn external_and_invalid_overrides_never_fall_back_to_local() {
            let tmp = tempfile::tempdir().unwrap();
            let config = tmp.path().join("config.yaml");
            let custom = tmp.path().join("model.json");
            fs::write(&config, SAMPLE).unwrap();
            assert!(read(&config, &custom, true, None).is_none());
            let mut cfg = json!({"url":"https://private.invalid/v1","model":"private-value","protocol":"openai","token_env":"SECRET_NAME","allow_remote_images":true,"live":{"parallel":1}});
            fs::write(&custom, cfg.to_string()).unwrap();
            let r = read(&config, &custom, false, None).unwrap();
            assert_eq!(r["source"], "external");
            assert_eq!(r["onDemand"], false);
            assert_eq!(r["schedule"]["limit"], 1);
            assert_eq!(r["decision"]["service"], "external");
            assert!(!r.to_string().contains("private") && !r.to_string().contains("SECRET"));
            cfg["live"]["parallel"] = json!(2);
            fs::write(&custom, cfg.to_string()).unwrap();
            assert!(read(&config, &custom, false, None).is_none());
            cfg["url"] = json!("http://127.0.0.1:0/");
            fs::write(&custom, cfg.to_string()).unwrap();
            assert!(read(&config, &custom, false, None).is_none());
            cfg["live"]["parallel"] = json!(1);
            for url in [
                "http://127.1",
                "http://localhost/bad/../v1",
                "http://example.invalid",
                "https://127.0.0.1?key=test",
            ] {
                cfg["url"] = json!(url);
                let ep = custom_config(&cfg.to_string()).unwrap();
                assert!(endpoint(&ep).is_none());
            }
            cfg["url"] = json!("http://[::1]:8000/v1/");
            let ep = custom_config(&cfg.to_string()).unwrap();
            assert!(!endpoint(&ep).unwrap().1);
            cfg["token"] = json!("invalid");
            assert!(custom_config(&cfg.to_string()).is_none());
            cfg.as_object_mut().unwrap().remove("token");
            cfg["model"] = json!("not a valid id");
            assert!(custom_config(&cfg.to_string()).is_none());
        }

        #[test]
        fn motion_link_requires_the_exact_local_decision_binding() {
            let uses_decision =
                |raw: &str| matches!(motion_binding(raw), Some(MotionBinding::Supervisor));
            let mut cfg = json!({
                "model": DECISION, "checkpoint": CHECKPOINT, "auth": "asus",
                "url": "http://127.0.0.1:8002"
            });
            assert!(uses_decision(&cfg.to_string()));
            cfg["timeout_s"] = json!(3.0);
            cfg["token_env"] = json!("");
            cfg["live"] = json!({"parallel": 8, "stagger_ms": 110, "latency_target_ms": 435});
            assert!(uses_decision(&cfg.to_string()));
            for (key, value) in [
                ("auth", json!("local")),
                ("url", json!("http://127.0.0.1:8101")),
                ("url", json!("https://example.invalid")),
                ("model", json!("other")),
                ("checkpoint", json!("different")),
                ("token_env", json!("OTHER_TOKEN")),
                ("timeout_s", json!(16)),
                ("live", json!({"parallel": null})),
                ("live", json!({"latency_target_ms": 49})),
                ("live", json!({"parallel": 17})),
                ("live", json!({"stagger_ms": 3001})),
                ("unrecognized", json!(true)),
            ] {
                let mut other = cfg.clone();
                other[key] = value;
                assert!(!uses_decision(&other.to_string()), "{key}");
            }
            assert!(!uses_decision("bad json"));
            assert!(!uses_decision(
                r#"{"configured":true,"model":"nemotron-decision"}"#
            ));
        }

        #[test]
        fn shared_motion_belongs_only_to_the_same_systemone_endpoint() {
            let tmp = tempfile::tempdir().unwrap();
            let config = tmp.path().join("config.yaml");
            let custom = tmp.path().join("model.json");
            fs::write(&config, SAMPLE).unwrap();
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = format!("http://{}", socket.local_addr().unwrap());
            let raw = json!({"auth":"shared","protocol":"systemone",
                "model":"lab/private-id","url":address});
            let binding = motion_binding(&raw.to_string()).unwrap();
            let mut image = json!({"model":"lab/private-id","url":format!("{address}/v1/"),"protocol":"systemone"});
            fs::write(&custom, image.to_string()).unwrap();
            // A valid shared binding on an idle server does not confer readiness.
            drop(socket);
            let idle = read(&config, &custom, false, Some(&binding)).unwrap();
            assert_eq!(idle["motionOnVision"], true);
            assert_ne!(idle["decision"]["service"], "ready");
            assert!(
                !idle.to_string().contains("private-id") && !idle.to_string().contains(&address)
            );
            for (key, value) in [
                ("model", "other"),
                ("protocol", "openai"),
                ("url", "http://127.0.0.1:9022"),
            ] {
                let mut other = image.clone();
                other[key] = json!(value);
                assert!(!binding.shares_vision(&custom_config(&other.to_string()).unwrap()));
            }
            for (key, value) in [
                ("auth", "local"),
                ("protocol", "decide"),
                ("protocol", "openai"),
                ("url", "http://127.0.0.1:8000/v1"),
                ("url", "http://127.1:9000"),
                ("url", "http://[::1]:0009"),
                ("url", "https://example.invalid"),
                ("url", "http://127.0.0.1:65536"),
                ("url", "http://localhost:9000"),
                ("checkpoint", "different"),
                ("token_env", "SECRET_NAME"),
            ] {
                let mut cfg = raw.clone();
                cfg[key] = json!(value);
                assert!(motion_binding(&cfg.to_string()).is_none(), "{key}");
            }
            image["url"] = json!(address);
            let local =
                motion_binding(&json!({"model":"lab/private-id","url":address}).to_string())
                    .unwrap();
            assert!(!local.shares_vision(&custom_config(&image.to_string()).unwrap()));
        }

        #[test]
        fn user_api_motion_mapping_exposes_only_matching_existing_profile_ids() {
            let tmp = tempfile::tempdir().unwrap();
            let path = tmp.path().join("profiles.json");
            let id = uuid::Uuid::new_v4().to_string();
            let mut lib = json!({
                "active":id,"language":"en","monitor":"","position":0.5,
                "pinned":true,"bar":true,"showLoad":true,"showGpu":false,
                "profiles":[{"id":id,"name":"Local API","kind":"endpoint","target":"",
                    "url":"http://[::1]:9001/v1/","port":8000,"model":"",
                    "image":"vllm/vllm-openai:v0.35.0","context":8192,"gpu":80,"parallel":4,"offload":0,"kv":"auto"}],
                "cards":[{"profile":id,"role":"auto","model":"lab/choice","alias":"Custom","pinned":false}]
            });
            let local = motion_binding(
                r#"{"url":"http://[::1]:9001","model":"lab/choice","token_env":"DEMO_TOKEN"}"#,
            )
            .unwrap();
            let check = |library: &Value| {
                fs::write(&path, library.to_string()).unwrap();
                let mut output = json!({});
                local.annotate(&mut output, Some(&path));
                output
            };
            assert_eq!(check(&lib), json!({"motionProfiles":[id]}));
            for url in [
                "http://[::1]:9002",
                "http://127.0.0.1:9001",
                "https://example.org",
            ] {
                let mut other = lib.clone();
                other["profiles"][0]["url"] = json!(url);
                assert_eq!(check(&other), json!({}));
            }
            for model in ["lab/other", "", "Lab/choice"] {
                lib["cards"][0]["model"] = json!(model);
                assert_eq!(check(&lib), json!({}));
            }
        }

        #[cfg(windows)]
        #[test]
        #[ignore = "requires local SkyUse installation"]
        fn installed_configuration() {
            let r = snapshot(None);
            assert!(r["source"].as_str().is_some_and(|s| s != "unknown"));
            println!(
                "ASUS motion profile detected: {}",
                r["motionUsesDecision"] == true
            );
        }
    }
}
