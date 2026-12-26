use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Endpoint,
    Wsl,
    Linux,
    Ssh,
    Spark,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SparkMode {
    Standalone,
    Supervisor,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SparkBar {
    pub compact: bool,
    pub minimized: bool,
    pub transparency: u8,
    pub hidden: Vec<String>,
}

impl SparkBar {
    fn valid(&self) -> bool {
        self.transparency <= 75
            && self.hidden.len() <= 8
            && self.hidden.iter().all(|key| {
                matches!(
                    key.as_str(),
                    "qwen4"
                        | "mistral-5-nano"
                        | "nemotron-decision"
                        | "vram"
                        | "shared"
                        | "ram"
                        | "skyuse"
                        | "decisions"
                )
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spark_mode: Option<SparkMode>,
    #[serde(default)]
    pub controller: Option<Kind>,
    #[serde(default)]
    pub service_type: String,
    #[serde(default)]
    pub service: String,
    pub target: String,
    pub url: String,
    pub port: u16,
    pub model: String,
    pub image: String,
    pub context: u32,
    pub gpu: u8,
    pub parallel: u16,
    pub offload: u16,
    pub kv: String,
}

/// A fixed model may additionally opt in to a local decision protocol.
/// These fields never reach a host, AI assistant or launcher.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DecisionProtocol {
    Decide,
    SystemOne,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DecisionOptions {
    pub protocol: DecisionProtocol,
    pub image: bool,
    pub motion: bool,
    pub authenticated: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Card {
    profile: String,
    role: String,
    alias: String,
    model: String,
    pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decision: Option<DecisionOptions>,
}

impl Card {
    fn valid(&self, profiles: &[Profile]) -> bool {
        profiles
            .iter()
            .any(|p| p.id == self.profile && p.kind != Kind::Spark)
            && matches!(
                self.role.as_str(),
                "auto" | "chat" | "decision" | "vision" | "embedding" | "other"
            )
            && self.alias.chars().count() <= 36
            && !self.alias.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            && (self.model.is_empty() || atom(&self.model, 128) || model_id(&self.model))
            && self.decision.as_ref().is_none_or(|d| {
                !self.model.is_empty()
                    && matches!(self.role.as_str(), "vision" | "decision")
                    && (!d.image || d.protocol == DecisionProtocol::SystemOne)
            })
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Library {
    pub profiles: Vec<Profile>,
    pub active: String,
    pub language: String,
    pub pinned: bool,
    pub show_load: bool,
    pub show_gpu: bool,
    pub monitor: String,
    pub position: f64,
    pub bar: bool,
    #[serde(default)]
    pub spark_bar: SparkBar,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<Card>,
}

pub fn atom(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !s.contains("..")
}

pub fn model_id(model: &str) -> bool {
    let parts: Vec<_> = model.split('/').collect();
    parts.len() == 2 && parts.iter().all(|p| atom(p, 96) && !p.ends_with('.'))
}

fn image_ref(image: &str) -> bool {
    ["vllm/vllm-openai", "nvcr.io/nvidia/vllm"]
        .iter()
        .any(|repo| {
            let Some(suffix) = image.strip_prefix(repo) else {
                return false;
            };
            if let Some(tag) = suffix.strip_prefix(':') {
                return atom(tag, 96) && tag.as_bytes()[0].is_ascii_digit()
                    || tag.starts_with('v')
                        && tag.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
                        && atom(tag, 96);
            }
            suffix
                .strip_prefix("@sha256:")
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|x| x.is_ascii_hexdigit()))
        })
}

pub fn endpoint(raw: &str) -> Result<String> {
    let bad = "Enter an HTTPS origin or an HTTP loopback address, without credentials or query parameters.";
    if raw.len() > 512
        || raw
            .chars()
            .any(|x| x.is_whitespace() || x.is_control() || matches!(x, '@' | '\\' | '#' | '?'))
    {
        return Err(bad.into());
    }
    let url = Url::parse(raw).map_err(|_| bad)?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && local))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "/" | "/v1" | "/v1/")
        || url.port() == Some(0)
    {
        return Err(bad.into());
    }
    Ok(url.origin().ascii_serialization())
}

impl Profile {
    pub fn transport(&self) -> Kind {
        self.controller.unwrap_or(self.kind)
    }

    pub fn validate(&self) -> Result<()> {
        if Uuid::parse_str(&self.id).is_err()
            || self.id.len() != 36
            || self.name.trim().is_empty()
            || self.name.chars().count() > 64
            || self.name.chars().any(char::is_control)
        {
            return Err("Invalid profile name or ID.".into());
        }
        if self.kind == Kind::Endpoint {
            endpoint(&self.url)?;
        }
        if self.kind == Kind::Spark {
            if !self.url.is_empty()
                || !self.model.is_empty()
                || self.port != 8000
                || !match self.spark_mode {
                    Some(SparkMode::Supervisor) => self.target.is_empty(),
                    Some(SparkMode::Standalone) => atom(&self.target, 96),
                    None => false,
                }
            {
                return Err("spark_profile".into());
            }
        } else if self.spark_mode.is_some() {
            return Err("spark_profile".into());
        }
        if let Some(ctrl) = self.controller {
            if self.kind != Kind::Endpoint
                || matches!(ctrl, Kind::Endpoint | Kind::Spark)
                || !matches!(self.service_type.as_str(), "docker" | "system" | "user")
                || (!self.service.is_empty() && !atom(&self.service, 128))
            {
                return Err("Invalid vLLM service selection.".into());
            }
        } else if !self.service.is_empty() || !self.service_type.is_empty() {
            return Err("Select a host controller first.".into());
        }
        match self.transport() {
            Kind::Wsl if !cfg!(windows) => {
                return Err("WSL control requires the Windows app.".into())
            }
            Kind::Linux if !cfg!(target_os = "linux") => {
                return Err("Local Docker control requires Linux. Use SSH or an endpoint.".into())
            }
            Kind::Ssh if !atom(&self.target, 128) => {
                return Err(
                    "Enter a host name or SSH config alias, without user, options or port.".into(),
                )
            }
            Kind::Wsl if !self.target.is_empty() && !atom(&self.target, 96) => {
                return Err("Invalid WSL distribution name.".into())
            }
            _ => {}
        }
        if self.target.len() > 128
            || (!self.target.is_empty() && !atom(&self.target, 128))
            || (!self.url.is_empty() && endpoint(&self.url).is_err())
            || self.port < 1024
            || !image_ref(&self.image)
            || (!self.model.is_empty() && !model_id(&self.model))
            || !(512..=4_194_304).contains(&self.context)
            || !(10..=98).contains(&self.gpu)
            || !(1..=512).contains(&self.parallel)
            || self.offload > 512
            || !matches!(self.kv.as_str(), "auto" | "fp8" | "fp8_e4m3" | "fp8_e5m2")
        {
            return Err("Check model ID, pinned vLLM image, port and serving limits.".into());
        }
        Ok(())
    }
}

impl Library {
    pub(super) fn decision_options(&self, id: &str) -> Option<(&str, &DecisionOptions)> {
        let card = self
            .cards
            .iter()
            .find(|c| c.profile == id && !c.model.is_empty())?;
        Some((&card.model, card.decision.as_ref()?))
    }

    pub(super) fn validate(&self) -> Result<()> {
        if !self.spark_bar.valid()
            || self
                .profiles
                .iter()
                .filter(|p| p.kind == Kind::Spark)
                .count()
                > 1
        {
            return Err("spark_profile".into());
        }
        if self.profiles.len() > 32
            || !matches!(self.language.as_str(), "en" | "de")
            || self.monitor.len() > 180
            || !(0.0..=1.0).contains(&self.position)
            || (!self.profiles.is_empty() && !self.profiles.iter().any(|p| p.id == self.active))
            || (self.profiles.is_empty() && !self.active.is_empty())
        {
            return Err("Invalid profile collection.".into());
        }
        if self.cards.len() > self.profiles.len()
            || self.cards.iter().enumerate().any(|(i, card)| {
                !card.valid(&self.profiles)
                    || self.cards[..i].iter().any(|c| c.profile == card.profile)
            })
        {
            return Err("Invalid model display settings.".into());
        }
        for (i, p) in self.profiles.iter().enumerate() {
            p.validate()?;
            if p.controller.is_some() && p.service.is_empty() {
                return Err("Select an existing vLLM service.".into());
            }
            if self.profiles[..i].iter().any(|q| q.id == p.id) {
                return Err("Duplicate profile.".into());
            }
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.try_exists().map_err(|_| "Cannot check settings.")? {
            return Ok(None);
        }
        let file = std::fs::File::open(path).map_err(|_| "Cannot open settings.")?;
        let data: Self = serde_json::from_reader(std::io::Read::take(file, 256 * 1024))
            .map_err(|_| "Invalid settings. The original file was left intact.")?;
        data.validate()?;
        Ok(Some(data))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let parent = path.parent().ok_or("Missing settings directory.")?;
        std::fs::create_dir_all(parent).map_err(|_| "Cannot create settings directory.")?;
        let mut f =
            tempfile::NamedTempFile::new_in(parent).map_err(|_| "Cannot create settings file.")?;
        serde_json::to_writer_pretty(&mut f, self).map_err(|_| "Cannot encode settings.")?;
        f.flush().map_err(|_| "Cannot write settings.")?;
        f.persist(path).map_err(|_| "Cannot save settings.")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connected_service_round_trip_has_no_credential_field() {
        let mut p:Profile=serde_json::from_value(serde_json::json!({
            "id":Uuid::new_v4().to_string(),"name":"Lab","kind":"endpoint","target":"lab",
            "controller":"ssh","service":"vllm.service","serviceType":"user","url":"https://example.org",
            "port":8000,"model":"","image":"vllm/vllm-openai:v0.35.0","context":8192,"gpu":80,"parallel":4,
            "offload":0,"kv":"auto"
        })).unwrap();
        let lib = Library {
            profiles: vec![p.clone()],
            active: p.id.clone(),
            language: "de".into(),
            pinned: true,
            show_load: true,
            show_gpu: true,
            monitor: String::new(),
            position: 0.5,
            bar: false,
            spark_bar: SparkBar::default(),
            cards: vec![],
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("profiles.json");
        lib.save(&path).unwrap();
        let mut stored = serde_json::to_value(&lib).unwrap();
        assert!(stored.get("cards").is_none());
        stored["cards"] = serde_json::json!([{"profile":p.id,"role":"vision","model":"lab/eye","alias":"Eye","pinned":true}]);
        let configured: Library = serde_json::from_value(stored.clone()).unwrap();
        configured.validate().unwrap();
        assert!(serde_json::to_value(configured).unwrap() == stored);
        for (key, value) in [
            ("role", "admin"),
            ("profile", "deleted"),
            ("model", "https://example.org"),
            ("alias", "a\nb"),
        ] {
            let mut bad = stored.clone();
            bad["cards"][0][key] = value.into();
            assert!(serde_json::from_value::<Library>(bad)
                .unwrap()
                .validate()
                .is_err());
        }
        stored["cards"] = serde_json::json!([stored["cards"][0], stored["cards"][0]]);
        assert!(serde_json::from_value::<Library>(stored)
            .unwrap()
            .validate()
            .is_err());
        assert_eq!(
            Library::load(&path).unwrap().unwrap().profiles[0].service,
            "vllm.service"
        );
        let mut value = serde_json::to_value(&p).unwrap();
        value["token"] = serde_json::json!("fixture");
        assert!(serde_json::from_value::<Profile>(value).is_err());
        p.service = "--all".into();
        assert!(p.validate().is_err());
        p.service = "vllm.service".into();
        p.target = "-oSomeOption".into();
        assert!(p.validate().is_err());
    }
    #[test]
    #[ignore = "read-only compatibility check for an installed Eclipse library"]
    fn existing_settings_are_preserved() {
        let path = std::path::PathBuf::from(std::env::var_os("ECLIPSE_EXISTING_LIBRARY").unwrap());
        let original = std::fs::read(&path).unwrap();
        let previous: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let lib = Library::load(&path).unwrap().unwrap();
        // Check the whole document without printing or exporting personal data.
        assert!(serde_json::to_value(&lib).unwrap() == previous);
        assert!(std::fs::read(path).unwrap() == original);
    }

    #[test]
    fn sources_are_bounded() {
        for value in [
            "https://user:pass@example.org",
            "http://192.168.1.1",
            "https://example.org/x",
            "https://example.org/?token=a",
            "file:///tmp/foo",
            "http://localhost.example.org",
        ] {
            assert!(endpoint(value).is_err());
        }
        assert_eq!(
            endpoint("http://[::1]:8000/v1").unwrap(),
            "http://[::1]:8000"
        );
        assert_eq!(
            endpoint("https://example.org/v1/").unwrap(),
            "https://example.org"
        );
        assert!(model_id("Qwen/Qwen3-0.6B"));
        for id in [
            "-V",
            "test/a;echo",
            "org/../model",
            "a/--flag",
            "/path",
            "org/name\n",
        ] {
            assert!(!model_id(id));
        }
        assert!(image_ref("vllm/vllm-openai:v0.35.0"));
        for img in [
            "untrusted/repo:v1",
            "vllm/vllm-openai:latest",
            "vllm/vllm-openai:v1 --x",
        ] {
            assert!(!image_ref(img));
        }
    }
}
