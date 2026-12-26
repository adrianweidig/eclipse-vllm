use super::clef;
use crate::profile::{DecisionProtocol, Kind, Library, Profile, Result, SparkMode};
use crate::supervisor::DECISION;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const CLEF: &str = "clef-flash";
pub const NVIDIA: &str = DECISION;
pub const NVIDIA_URL: &str = "http://127.0.0.1:8002";
pub const TTL: u64 = 45;
pub const CLIENT_KEY: &str = "env:ECLIPSE_DECISION_API_KEY";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub profile: String,
    pub model: String,
    pub url: String,
    pub protocol: DecisionProtocol,
    pub capabilities: Vec<String>,
    pub auth_ref: String,
}

pub fn loopback(raw: &str) -> Option<String> {
    let s = raw.strip_suffix('/').unwrap_or(raw);
    let s = s.strip_suffix("/v1").unwrap_or(s);
    let port = s.strip_prefix("http://127.0.0.1:")?;
    let n = port.parse::<u16>().ok()?;
    (n >= 1024 && n.to_string() == port).then(|| s.to_owned())
}

impl Target {
    // All transport data comes from a validated, saved profile. IPC supplies
    // an ID only, never a URL, shell fragment, capability set or key path.
    pub fn from_library(lib: &Library, id: &str) -> Option<Self> {
        let builtin = matches!(id, CLEF | NVIDIA);
        let p = lib.profiles.iter().find(|p| {
            if builtin {
                p.kind == Kind::Spark
            } else {
                p.id == id
            }
        })?;
        let (model, url, protocol, image, motion, auth_ref) = match id {
            NVIDIA => (
                DECISION.to_owned(),
                NVIDIA_URL.to_owned(),
                DecisionProtocol::Decide,
                false,
                true,
                if p.spark_mode == Some(SparkMode::Supervisor) {
                    "asus-engine"
                } else {
                    CLIENT_KEY
                },
            ),
            CLEF => (
                clef::MODEL.to_owned(),
                clef::URL.to_owned(),
                DecisionProtocol::SystemOne,
                true,
                true,
                "none",
            ),
            _ => {
                let (model, c) = lib.decision_options(id)?;
                let base = match p.kind {
                    Kind::Endpoint => loopback(&p.url)?,
                    Kind::Wsl | Kind::Linux if p.model == model && p.port >= 1024 => {
                        format!("http://127.0.0.1:{}", p.port)
                    }
                    _ => return None,
                };
                // A custom card cannot claim a built-in port on a machine
                // where an N1X owner already controls that exact endpoint.
                if lib.profiles.iter().any(|a| a.kind == Kind::Spark)
                    && matches!(base.as_str(), NVIDIA_URL | clef::URL)
                {
                    return None;
                }
                (
                    model.to_owned(),
                    base,
                    c.protocol.clone(),
                    c.image,
                    c.motion,
                    if c.authenticated { CLIENT_KEY } else { "none" },
                )
            }
        };
        let mut capabilities = vec!["choice".into(), "text".into()];
        if image {
            capabilities.push("image".into())
        }
        if motion {
            capabilities.push("motion_facts".into())
        }
        Some(Self {
            id: id.into(),
            profile: p.id.clone(),
            model,
            url,
            protocol,
            capabilities,
            auth_ref: auth_ref.into(),
        })
    }

    pub fn current(&self, lib: &Library) -> bool {
        Self::from_library(lib, &self.id).as_ref() == Some(self)
    }
    pub fn profile<'a>(&self, lib: &'a Library) -> Result<&'a Profile> {
        lib.profiles
            .iter()
            .find(|p| p.id == self.profile)
            .ok_or("decision_target".into())
    }
    pub fn builtin(&self) -> bool {
        matches!(self.id.as_str(), NVIDIA | CLEF)
    }
    pub fn wire(&self, now: u64) -> Value {
        json!({"schema":1,"state":"ready","url":self.url,"model":self.model,
               "protocol":self.protocol,"capabilities":self.capabilities,
               "auth_ref":self.auth_ref,"expires_at":now.saturating_add(TTL)})
    }
}
pub fn off() -> Value {
    json!({"schema":1,"state":"off"})
}

#[cfg(test)]
pub fn fixture(with_spark: bool) -> Library {
    let a = "f8537375-7bf4-47b6-a4c4-b00404dbb666";
    let p = json!({"id":a,"name":"Fixture","kind":"endpoint","target":"","url":"http://127.0.0.1:9010/v1",
        "port":9010,"model":"","image":"vllm/vllm-openai:v0.35.0","context":8192,"gpu":80,"parallel":4,"offload":0,"kv":"auto"});
    let mut lib = json!({"profiles":[p],"active":a,"language":"de","pinned":true,"showLoad":true,"showGpu":false,
       "monitor":"","position":0.65,"bar":true,"cards":[{"profile":a,"role":"decision","model":"lab/eye",
       "alias":"private name","pinned":true,"decision":{"protocol":"systemone","image":true,"motion":false,"authenticated":false}}]});
    if with_spark {
        let mut sp = lib["profiles"][0].clone();
        sp["id"] = json!("0f930c2b-bd4b-4251-99ef-a22655dda780");
        sp["kind"] = json!("spark");
        sp["sparkMode"] = json!("supervisor");
        sp["url"] = json!("");
        sp["port"] = json!(8000);
        lib["profiles"].as_array_mut().unwrap().push(sp);
    }
    serde_json::from_value(lib).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_contract_and_no_personal_fields() {
        let lib = fixture(true);
        assert_eq!(
            Target::from_library(&lib, CLEF).unwrap().wire(100),
            json!({
          "schema":1,"state":"ready","url":"http://127.0.0.1:8101","model":"Cloudflare/clef-flash",
          "protocol":"systemone","capabilities":["choice","text","image","motion_facts"],"auth_ref":"none","expires_at":145})
        );
        assert_eq!(
            Target::from_library(&lib, NVIDIA).unwrap().wire(100),
            json!({
          "schema":1,"state":"ready","url":"http://127.0.0.1:8002","model":"nemotron-decision",
          "protocol":"decide","capabilities":["choice","text","motion_facts"],"auth_ref":"asus-engine","expires_at":145})
        );
        assert_eq!(off(), json!({"state":"off","schema":1}));
        let generic = fixture(false);
        assert!(Target::from_library(&generic, CLEF).is_none());
        assert!(Target::from_library(&generic, NVIDIA).is_none());
        let target = Target::from_library(&generic, &generic.active).unwrap();
        assert_eq!(target.url, "http://127.0.0.1:9010");
        assert_eq!(target.capabilities, ["choice", "text", "image"]);
        let body = target.wire(100).to_string();
        assert!(!body.contains("private name") && !body.contains(&generic.active));
    }
    #[test]
    fn do_not_publish_renamed_or_ambiguous_services() {
        let mut lib = fixture(true);
        let t = Target::from_library(&lib, &lib.active).unwrap();
        for url in [
            "https://service.invalid",
            "http://localhost:9000",
            "http://127.1:9000",
            "http://127.0.0.1:9000/private",
            "http://127.0.0.1:8002",
            "http://127.0.0.1:8101",
            "http://127.0.0.1:9000?key=hidden",
            "http://127.0.0.1:0009",
            "http://127.0.0.1:9010//",
        ] {
            lib.profiles[0].url = url.into();
            assert!(Target::from_library(&lib, &lib.active).is_none(), "{url}");
        }
        lib.profiles[0].url = "http://127.0.0.1:9911".into();
        assert!(!t.current(&lib));
        lib.profiles[0].url = t.url.clone();
        let mut raw = serde_json::to_value(lib).unwrap();
        raw["cards"][0]["decision"]["authenticated"] = json!(true);
        let edited: Library = serde_json::from_value(raw.clone()).unwrap();
        let b = Target::from_library(&edited, &edited.active).unwrap();
        assert_eq!(b.auth_ref, CLIENT_KEY);
        assert!(!t.current(&edited));
        raw["cards"][0]["model"] = json!("");
        let following = serde_json::from_value(raw).unwrap();
        assert!(Target::from_library(&following, &t.id).is_none());
    }
}
