//! Service controls and health checks are independent of client selection.
use super::{
    clef,
    target::{Target, CLEF, CLIENT_KEY, NVIDIA},
};
use crate::{
    host,
    profile::{DecisionProtocol, Kind, Library, Profile, Result, SparkMode},
    spark, supervisor,
};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    /// No reachable listener. This alone says nothing about operator intent.
    Off,
    /// The controller explicitly disabled this service or its pairing.
    Stopped,
    Other,
    Locked,
    Starting,
    Timeout,
    Failed,
}
impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Off | Self::Stopped => "off",
            Self::Other => "other",
            Self::Locked => "auth",
            Self::Starting => "starting",
            Self::Timeout => "unknown",
            Self::Failed => "failed",
        }
    }

    pub fn transient(self) -> bool {
        matches!(
            self,
            Self::Off | Self::Starting | Self::Timeout | Self::Failed
        )
    }
}

fn classify(t: &Target, v: &Value) -> Health {
    if t.protocol == DecisionProtocol::SystemOne {
        if v["data"].as_array().is_some_and(Vec::is_empty) {
            Health::Starting
        } else if v["data"].as_array().is_some_and(|rows| {
            rows.iter()
                .any(|m| m["id"].as_str() == Some(&t.model) && m["owned_by"] == "vllm")
        }) {
            Health::Ready
        } else {
            Health::Other
        }
    } else if v["model"] != t.model {
        Health::Other
    } else if v["desired"] == "off" || v["state"] == "stopped" {
        Health::Stopped
    } else {
        match v["state"].as_str() {
            Some("ready") => Health::Ready,
            Some("loading" | "starting") => Health::Starting,
            _ => Health::Failed,
        }
    }
}

/// A readiness check never sends prompts, images or an auth key read from a
/// file. Only a token entered in this session for this exact API may be used.
pub fn check(t: &Target, token: &str) -> Health {
    let path = match t.protocol {
        DecisionProtocol::SystemOne => "/v1/models",
        DecisionProtocol::Decide => "/health",
    };
    let Ok(client) = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_millis(1500))
        .connect_timeout(Duration::from_millis(500))
        .build()
    else {
        return Health::Failed;
    };
    let mut req = client.get(format!("{}{path}", t.url));
    if !token.is_empty() && !t.builtin() && t.auth_ref == CLIENT_KEY {
        req = req.bearer_auth(token)
    }
    let res = match req.send() {
        Ok(res) => res,
        Err(e) if e.is_connect() => return Health::Off,
        Err(e) if e.is_timeout() => return Health::Timeout,
        // A connected but unresponsive listener is not an empty port.
        Err(_) => return Health::Failed,
    };
    match res.status().as_u16() {
        200 => {}
        401 | 403 => return Health::Locked,
        503 => return Health::Starting,
        408 | 429 | 500..=599 => return Health::Failed,
        _ => return Health::Other,
    }
    let mut body = Vec::new();
    if res.take(262145).read_to_end(&mut body).is_err() {
        return Health::Failed;
    }
    if body.len() > 262144 {
        return Health::Other;
    }
    serde_json::from_slice(&body).map_or(Health::Other, |v| classify(t, &v))
}

fn spark_request(p: &Profile, mut request: Value) -> Result<Value> {
    request["id"] = json!(p.id);
    request["port"] = json!(8000);
    request["decisionPort"] = json!(8002);
    match p.spark_mode {
        Some(SparkMode::Supervisor) => supervisor::execute(&request, &|_| {}),
        Some(SparkMode::Standalone) => spark::standalone(p, &request),
        None => Err("spark_profile".into()),
    }
}

// Both NVIDIA runtimes protect GET /health. The supervisor validates the
// checkpoint in its engine report and the standalone worker verifies it
// over its authenticated Docker binding. Keep engine keys in those runtimes.
fn nvidia_health(s: &Value) -> Health {
    if s["profile"] == "gaming" || s["desired"] == "off" {
        return Health::Stopped;
    }
    if s["docker"] == false || s["state"] == "unavailable" {
        return Health::Failed;
    }
    if s["desired"] != "on" {
        return Health::Other;
    }
    let standalone = s["variant"] == NVIDIA || s["model"] == NVIDIA;
    let paired = s["settings"]["with_decision"] == true;
    if !standalone && !paired {
        return if s["decision_ready"] == true {
            Health::Other
        } else {
            Health::Stopped
        };
    }
    match s["state"].as_str() {
        Some("starting" | "checking") => Health::Starting,
        Some("ready")
            if s["ready"] == true
                && s["decision_ready"] == true
                && (standalone || s["chat_ready"] == true) =>
        {
            Health::Ready
        }
        // A temporarily missing partner or an engine restart is not a stop.
        // Only the full readiness check above can restore client access.
        Some("failed" | "ready" | "battery" | "maintenance" | "stopping" | "off") => Health::Failed,
        _ => Health::Other,
    }
}

pub(super) fn probe_error(code: &str) -> Health {
    match code {
        "auth" | "spark_key" => Health::Locked,
        "timeout" | "spark_timeout" => Health::Timeout,
        "network" | "not_ready" | "busy" | "docker" | "wsl" | "spark_offline" => Health::Failed,
        _ => Health::Other,
    }
}

pub fn verify(t: &Target, lib: &Library, token: &str) -> Health {
    let Ok(p) = t.profile(lib) else {
        return Health::Other;
    };
    if t.id != NVIDIA {
        return check(t, token);
    }
    let status = match spark_request(p, json!({"action":"probe"})) {
        Ok(status) => status,
        Err(e) => return probe_error(&e),
    };
    let health = nvidia_health(&status);
    if health == Health::Ready && p.spark_mode == Some(SparkMode::Supervisor) {
        if let Err(e) = supervisor::verify_decision_listener() {
            return probe_error(&e);
        }
    }
    health
}

fn in_use(r: &Value) -> bool {
    [
        &r["active"],
        &r["queued"],
        &r["decision_metrics"]["running"],
        &r["decision_metrics"]["waiting"],
    ]
    .iter()
    .any(|x| x.as_f64().is_some_and(|n| n > 0.))
}

/// Pairing is a property of the existing N1X chat launcher. Keep the same
/// chat variant and all of its settings when changing the NVIDIA partner.
fn nvidia_request(r: &Value, start: bool, confirm_pair: bool) -> Result<Option<Value>> {
    if r["profile"] == "gaming" && start {
        return Err("gaming".into());
    }
    let on = r["desired"] == "on";
    if start
        && on
        && r["variant"] == NVIDIA
        && matches!(r["state"].as_str(), Some("starting" | "stopping" | "ready"))
    {
        return Err("not_ready".into());
    }
    if on && r["variant"] != NVIDIA {
        let paired = r["settings"]["with_decision"] == true;
        if paired == start {
            if start && r["decision_ready"] != true {
                return Err("not_ready".into());
            }
            return Ok(None);
        }
        if !confirm_pair || in_use(r) || r["state"] != "ready" {
            return Err("decision_pair".into());
        }
        let mut settings = r["settings"].clone();
        if !settings.is_object() {
            return Err("protocol".into());
        }
        settings["with_decision"] = json!(start);
        Ok(Some(
            json!({"action":"start","variant":r["variant"],"settings":settings}),
        ))
    } else if start {
        Ok(Some(json!({"action":"start","variant":NVIDIA})))
    } else if on {
        if in_use(r) {
            return Err("active".into());
        }
        Ok(Some(json!({"action":"stop"})))
    } else {
        Ok(None)
    }
}

fn nvidia(p: &Profile, start: bool, confirmed: bool) -> Result<()> {
    let r = spark_request(p, json!({"action":"probe"}))?;
    if let Some(req) = nvidia_request(&r, start, confirmed)? {
        spark_request(p, req)?;
    }
    Ok(())
}

pub fn preflight(t: &Target, p: &Profile, confirmed: bool) -> Result<Option<&'static str>> {
    match t.id.as_str() {
        CLEF => {
            // Never resume an existing gaming pause.
            let r = spark_request(p, json!({"action":"probe"}))?;
            if r["profile"] == "gaming" {
                return Err("gaming".into());
            }
            clef::preflight(p).map(Some)
        }
        NVIDIA => {
            let r = spark_request(p, json!({"action":"info"}))?;
            if r["prepared"][NVIDIA] == false {
                return Err("spark_prepare".into());
            }
            nvidia_request(&r, true, confirmed)?;
            Ok(None)
        }
        _ if p.kind == Kind::Endpoint && p.controller.is_none() => Err("read_only".into()),
        _ => Ok(None),
    }
}

pub fn start(t: &Target, p: &Profile, cache: Option<&str>, confirmed: bool) -> Result<()> {
    match t.id.as_str() {
        CLEF => clef::start(p, cache.ok_or("decision_cache")?),
        NVIDIA => nvidia(p, true, confirmed),
        _ => host::execute(p, "start").map(|_| ()),
    }
}

/// Check before revoking a working lease. The actual stop rechecks the
/// running state so a newly busy chat cannot be interrupted by this path.
pub fn pre_stop(t: &Target, p: &Profile, confirmed: bool) -> Result<()> {
    match t.id.as_str() {
        NVIDIA => {
            let r = spark_request(p, json!({"action":"probe"}))?;
            nvidia_request(&r, false, confirmed)?;
        }
        CLEF => {
            if !clef::running(p)? {
                return Err("not_owned".into());
            }
        }
        _ if p.kind == Kind::Endpoint && p.controller.is_none() => return Err("read_only".into()),
        _ => {}
    }
    Ok(())
}

pub fn stop(t: &Target, p: &Profile, confirmed: bool) -> Result<()> {
    match t.id.as_str() {
        CLEF => clef::stop(p),
        NVIDIA => nvidia(p, false, confirmed),
        _ => host::execute(p, "stop").map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::target::fixture;
    use super::*;
    #[test]
    fn exact_id_and_service_required() {
        let lib = fixture(true);
        let c = Target::from_library(&lib, CLEF).unwrap();
        let mut d = Target::from_library(&lib, &lib.active).unwrap();
        d.protocol = DecisionProtocol::Decide;
        assert_eq!(
            classify(
                &c,
                &json!({"data":[{"id":"other"},{"id":clef::MODEL,"owned_by":"vllm"}]})
            ),
            Health::Ready
        );
        assert_eq!(
            classify(
                &c,
                &json!({"data":[{"id":clef::MODEL,"owned_by":"unrelated"}]})
            ),
            Health::Other
        );
        assert_eq!(
            classify(&c, &json!({"data":[{"id":"clef-flash","owned_by":"vllm"}]})),
            Health::Other
        );
        assert_eq!(
            classify(&d, &json!({"model":"other","state":"ready"})),
            Health::Other
        );
        assert_eq!(
            classify(&d, &json!({"model":d.model,"state":"ready"})),
            Health::Ready
        );
        assert_eq!(
            classify(&d, &json!({"model":d.model,"state":"starting"})),
            Health::Starting
        );
        assert_eq!(
            classify(
                &d,
                &json!({"model":d.model,"state":"ready","desired":"off"})
            ),
            Health::Stopped
        );
        assert_eq!(classify(&c, &json!({"data":[]})), Health::Starting);
    }

    #[test]
    fn only_transport_and_runtime_failures_allow_passive_recovery() {
        for code in [
            "timeout",
            "network",
            "not_ready",
            "wsl",
            "docker",
            "spark_offline",
        ] {
            assert!(probe_error(code).transient(), "{code}");
        }
        for code in [
            "auth",
            "spark_key",
            "protocol",
            "not_owned",
            "invalid",
            "unknown",
        ] {
            assert!(!probe_error(code).transient(), "{code}");
        }
    }

    #[test]
    fn protected_nvidia_health_uses_only_verified_controller_results() {
        let mut s = json!({"model":NVIDIA,"variant":NVIDIA,"desired":"on","profile":"normal","state":"ready","ready":true,"decision_ready":true});
        assert_eq!(nvidia_health(&s), Health::Ready);
        s["desired"] = json!("off");
        assert_eq!(nvidia_health(&s), Health::Stopped);
        s["docker"] = json!(false);
        assert_eq!(nvidia_health(&s), Health::Stopped);
        s["desired"] = json!("on");
        assert_eq!(nvidia_health(&s), Health::Failed);
        s["docker"] = json!(true);
        s["state"] = json!("starting");
        assert_eq!(nvidia_health(&s), Health::Starting);
        s["state"] = json!("ready");
        s["model"] = json!("qwen4");
        s["variant"] = json!("nvfp4-256k");
        assert_eq!(nvidia_health(&s), Health::Other);
        s["decision_ready"] = json!(false);
        assert_eq!(nvidia_health(&s), Health::Stopped);
        s["settings"] = json!({"with_decision":true});
        s["chat_ready"] = json!(true);
        for phase in [
            "failed",
            "off",
            "checking",
            "maintenance",
            "battery",
            "stopping",
            "ready",
        ] {
            s["state"] = json!(phase);
            assert!(nvidia_health(&s).transient(), "{phase}");
        }
        s["decision_ready"] = json!(true);
        assert_eq!(nvidia_health(&s), Health::Ready);
        s["profile"] = json!("gaming");
        assert_eq!(nvidia_health(&s), Health::Stopped);
    }

    #[test]
    fn no_second_launch_while_engine_is_starting() {
        for phase in ["starting", "ready", "stopping"] {
            let s = json!({"variant":NVIDIA,"state":phase,"desired":"on"});
            assert_eq!(nvidia_request(&s, true, true).unwrap_err(), "not_ready");
        }
    }

    #[test]
    fn optional_partner_preserves_chat_and_never_switches_a_busy_chat() {
        let mut s = json!({"variant":"mistral-5-nano","state":"ready","desired":"on","settings":{"with_decision":false,"context_window":32768,"vision":true}});
        assert!(nvidia_request(&s, true, false).is_err());
        let next = nvidia_request(&s, true, true).unwrap().unwrap();
        assert_eq!(next["variant"], s["variant"]);
        assert_eq!(
            next["settings"],
            json!({"with_decision":true,"context_window":32768,"vision":true})
        );
        s["settings"] = next["settings"].clone();
        assert!(nvidia_request(&s, true, true).is_err());
        s["decision_ready"] = json!(true);
        assert!(nvidia_request(&s, true, true).unwrap().is_none());
        assert_eq!(
            nvidia_request(&s, false, true).unwrap().unwrap()["settings"]["with_decision"],
            false
        );
        s["active"] = json!(1);
        assert!(nvidia_request(&s, false, true).is_err());
        s["profile"] = json!("gaming");
        assert!(nvidia_request(&s, true, true).is_err());
        s["desired"] = json!("off");
        assert!(nvidia_request(&s, false, true).unwrap().is_none());
    }
}
