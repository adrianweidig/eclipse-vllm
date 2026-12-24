//! Read-only companion to the local SkyUse installation. No Python execution,
//! session, capture, input, API keys, remote requests or lifecycle operations.
use crate::profile::Result;
use serde_json::Value;

#[tauri::command]
pub async fn skyuse_status() -> Result<Value> {
    #[cfg(windows)]
    return crate::worker(|| Ok(local::snapshot())).await;
    #[cfg(not(windows))]
    Ok(Value::Null)
}

#[cfg(any(windows, test))]
mod local {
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

    fn read(path: &Path, override_path: &Path, required: bool) -> Option<Value> {
        let yaml = bounded(path)?;
        let cfg: Settings = serde_saphyr::from_str(&yaml).ok()?;
        let custom = if required || override_path.try_exists().ok()? {
            Some(custom_config(&bounded(override_path)?)?)
        } else {
            None
        };
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_millis(650))
            .connect_timeout(Duration::from_millis(350))
            .build()
            .ok()?;
        observe(cfg, custom, &client)
    }

    #[cfg(windows)]
    pub(super) fn snapshot() -> Value {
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
        if !path.is_absolute()
            || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        {
            return uncertain;
        }
        read(&dir.join("config.yaml"), &path, override_file.is_some()).unwrap_or(uncertain)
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
            assert!(read(&config, &custom, true).is_none());
            let mut cfg = json!({"url":"https://private.invalid/v1","model":"private-value","protocol":"openai","token_env":"SECRET_NAME","allow_remote_images":true,"live":{"parallel":1}});
            fs::write(&custom, cfg.to_string()).unwrap();
            let r = read(&config, &custom, false).unwrap();
            assert_eq!(r["source"], "external");
            assert_eq!(r["onDemand"], false);
            assert_eq!(r["schedule"]["limit"], 1);
            assert_eq!(r["decision"]["service"], "external");
            assert!(!r.to_string().contains("private") && !r.to_string().contains("SECRET"));
            cfg["live"]["parallel"] = json!(2);
            fs::write(&custom, cfg.to_string()).unwrap();
            assert!(read(&config, &custom, false).is_none());
            cfg["url"] = json!("http://127.0.0.1:0/");
            fs::write(&custom, cfg.to_string()).unwrap();
            assert!(read(&config, &custom, false).is_none());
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

        #[cfg(windows)]
        #[test]
        #[ignore = "requires local SkyUse installation"]
        fn installed_configuration() {
            let r = snapshot();
            assert!(r["source"].as_str().is_some_and(|s| s != "unknown"));
            println!("{}", r);
        }
    }
}
