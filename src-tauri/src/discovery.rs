//! A CLI can propose connections only. No path, command, credential, service
//! action, profile ID, custom image, or update preference crosses this boundary.
use crate::{
    assistant::{self, Action, Assistant},
    profile::{endpoint, Kind, Profile, Result, SparkMode},
};
use serde::Deserialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::AppHandle;
use uuid::Uuid;

const TEMPLATE: &str = include_str!("../discovery.md");
const OUTPUT: &str = "ECLIPSE-RESULT.json";
const MAX: u64 = 16 * 1024;
const IMAGE: &str =
    "vllm/vllm-openai@sha256:626d4b152473e627bf5e90e91e4e37a654e9e3701c27926e89acec55a6cc3c56";
struct Session {
    id: String,
    path: PathBuf,
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    schema: u8,
    connections: Vec<Connection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connection {
    name: String,
    url: Option<String>,
    ssh: Option<String>,
    wsl: Option<String>,
    linux: Option<bool>,
    n1x: Option<bool>,
    manager: Option<String>,
    service: Option<String>,
    port: Option<u16>,
    model: Option<String>,
}

impl Connection {
    fn profile(self) -> Result<Profile> {
        let kind_fields =
            self.ssh.is_some() as u8 + self.wsl.is_some() as u8 + self.linux.is_some() as u8;
        if kind_fields > 1
            || self.linux == Some(false)
            || self.n1x == Some(false)
            || self.name.trim().is_empty()
            || self
                .name
                .chars()
                .any(|c| !(c.is_alphanumeric() || " _-.()·".contains(c)))
            || self.ssh.as_ref().is_some_and(String::is_empty)
            || self.wsl.as_ref().is_some_and(String::is_empty)
        {
            return Err("discovery_invalid".into());
        }
        let host = if self.ssh.is_some() {
            Some(Kind::Ssh)
        } else if self.wsl.is_some() {
            Some(Kind::Wsl)
        } else {
            self.linux.map(|_| Kind::Linux)
        };
        let n1x = self.n1x == Some(true);
        let service = self.manager.is_some() || self.service.is_some();
        let kind = if n1x {
            if !cfg!(windows)
                || !matches!(host, None | Some(Kind::Wsl))
                || self.url.is_some()
                || self.model.is_some()
                || self.port.is_some()
                || service
            {
                return Err("discovery_invalid".into());
            }
            Kind::Spark
        } else if self.url.is_some() {
            if self.model.is_some()
                || self.port.is_some()
                || service != host.is_some()
                || (service
                    && (self.manager.as_deref().unwrap_or("").is_empty()
                        || self.service.as_deref().unwrap_or("").is_empty()))
            {
                return Err("discovery_invalid".into());
            }
            Kind::Endpoint
        } else {
            if service {
                return Err("discovery_invalid".into());
            }
            host.ok_or("discovery_invalid")?
        };
        let url = if let Some(raw) = self.url {
            endpoint(&raw).map_err(|_| "discovery_invalid")?
        } else {
            String::new()
        };
        let p = Profile {
            id: Uuid::new_v4().to_string(),
            name: self.name.trim().to_owned(),
            kind,
            spark_mode: n1x.then_some(if self.wsl.is_some() {
                SparkMode::Standalone
            } else {
                SparkMode::Supervisor
            }),
            controller: if kind == Kind::Endpoint { host } else { None },
            service_type: self.manager.unwrap_or_default(),
            service: self.service.unwrap_or_default(),
            target: self.ssh.or(self.wsl).unwrap_or_default(),
            url,
            port: self.port.unwrap_or(8000),
            model: self.model.unwrap_or_default(),
            image: IMAGE.to_owned(),
            context: 8192,
            gpu: 80,
            parallel: 4,
            offload: 0,
            kv: "auto".into(),
        };
        p.validate().map_err(|_| "discovery_invalid")?;
        Ok(p)
    }
}

fn parse(bytes: &[u8]) -> Result<Vec<Profile>> {
    if bytes.len() as u64 > MAX {
        return Err("discovery_invalid".into());
    }
    let reply: Reply = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| "discovery_invalid")?;
    if reply.schema != 1 || !(1..=8).contains(&reply.connections.len()) {
        return Err("discovery_invalid".into());
    }
    let mut list = Vec::<Profile>::new();
    for spec in reply.connections {
        let p = spec.profile()?;
        if list.iter().any(|old| {
            old.kind == p.kind
                && match p.kind {
                    Kind::Spark => true,
                    Kind::Endpoint => old.url == p.url,
                    _ => old.target.eq_ignore_ascii_case(&p.target) && old.port == p.port,
                }
        }) {
            return Err("discovery_duplicate".into());
        }
        list.push(p);
    }
    Ok(list)
}

fn safe_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !link(&m))
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reparse points include junctions.
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
fn proposal(dir: &Path) -> Result<Option<Vec<Profile>>> {
    if !safe_directory(dir) {
        return Err("discovery_invalid".into());
    }
    let path = dir.join(OUTPUT);
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("discovery_invalid".into()),
    };
    if !meta.is_file() || link(&meta) || meta.len() > MAX {
        return Err("discovery_invalid".into());
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX + 1).read_to_end(&mut data))
        .map_err(|_| "discovery_invalid")?;
    parse(&data).map(Some)
}
fn cleanup(dir: &Path) {
    if !safe_directory(dir) {
        return;
    }
    // Never recursively delete the interactive assistant's workspace.
    for name in ["ECLIPSE-SETUP.md", OUTPUT, "Eclipse.command"] {
        let file = dir.join(name);
        if fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && !link(&m)) {
            let _ = fs::remove_file(file);
        }
    }
    let _ = fs::remove_dir(dir);
}
fn request(description: &str) -> Result<String> {
    if description.chars().count() > 500
        || description
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
    {
        return Err("discovery_invalid".into());
    }
    // Never include account material, existing profiles or a host inventory.
    Ok(format!(
        "{TEMPLATE}\n\nClient OS: {}. User description as JSON data:\n{}\n",
        std::env::consts::OS,
        serde_json::json!(description.trim())
    ))
}

#[tauri::command]
pub async fn begin_discovery(
    app: AppHandle,
    agent: Assistant,
    description: String,
) -> Result<String> {
    let root = crate::data_dir(&app)?.join("assistant");
    crate::worker(move || {
        let mut slot = SESSION.lock().map_err(|_| "discovery_invalid")?;
        if slot.is_some() {
            return Err("busy".into());
        }
        let text = request(&description)?;
        let path = assistant::folder(&root)?;
        if let Err(e) = assistant::open_in(agent, Action::Setup, path.clone(), Some(&text)) {
            cleanup(&path);
            return Err(e);
        }
        let id = Uuid::new_v4().to_string();
        *slot = Some(Session {
            id: id.clone(),
            path,
        });
        Ok(id)
    })
    .await
}

#[tauri::command]
pub async fn read_discovery(id: String) -> Result<Option<Vec<Profile>>> {
    crate::worker(move || {
        let slot = SESSION.lock().map_err(|_| "discovery_invalid")?;
        let session = slot
            .as_ref()
            .filter(|s| s.id == id)
            .ok_or("discovery_invalid")?;
        proposal(&session.path)
    })
    .await
}

#[tauri::command]
pub fn end_discovery(id: String) -> Result<()> {
    let mut slot = SESSION.lock().map_err(|_| "discovery_invalid")?;
    if let Some(session) = slot.as_ref().filter(|s| s.id == id) {
        cleanup(&session.path);
        *slot = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn imports_multiple_hosts_without_profile_edits() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        assert!(proposal(dir).unwrap().is_none());
        let reply = json!({"schema":1,"connections":[
            {"name":"My Spark","ssh":"gpu-lab","model":"org/Model","port":8111},
            {"name":"Local proxy","url":"http://127.0.0.1:8000/v1","ssh":"gpu-lab","service":"chat.service","manager":"user"},
            {"name":"API","url":"https://gpu.invalid/v1/"}
        ]});
        fs::write(dir.join(OUTPUT), reply.to_string()).unwrap();
        let result = proposal(dir).unwrap().unwrap();
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].kind, Kind::Ssh);
        assert_eq!(result[1].transport(), Kind::Ssh);
        assert_eq!(result[1].service, "chat.service");
        assert_eq!(result[2].url, "https://gpu.invalid");
        assert_eq!(result[2].controller, None);
        assert_ne!(result[0].id, result[2].id);
        assert!(include_str!("../../ui/state.mjs").contains(IMAGE));
        fs::write(dir.join("notes.txt"), "keep").unwrap();
        cleanup(dir);
        assert!(dir.join("notes.txt").exists());
        assert!(!dir.join(OUTPUT).exists());
    }
    #[test]
    fn never_accept_partial_or_executable_descriptions() {
        for invalid in [
            json!({"name":"A","ssh":"-oX"}),
            json!({"name":"A","url":"https://gpu.invalid/?auth=test"}),
            json!({"name":"A","url":"http://remote.invalid"}),
            json!({"name":"A","url":"https://gpu.invalid","apiKey":"test"}),
            json!({"name":"A","ssh":"gpu","command":"echo 1"}),
            json!({"name":"A","ssh":"gpu","linux":true}),
            json!({"name":"A","url":"https://gpu.invalid","ssh":"gpu"}),
            json!({"name":"A","ssh":"gpu","port":22}),
            json!({"name":"A","url":"https://gpu.invalid","ssh":"gpu","manager":"docker","service":"x;bad"}),
            json!({"name":"A","ssh":"gpu","model":"../../bad"}),
            json!({"name":"A","ssh":"gpu","image":"private.invalid/untrusted"}),
        ] {
            let reply = json!({"schema":1,"connections":[{"name":"valid","ssh":"lab"},invalid]});
            assert!(parse(reply.to_string().as_bytes()).is_err());
        }
        let same = json!({"schema":1,"connections":[{"name":"a","url":"https://gpu.invalid/v1"},{"name":"b","url":"https://gpu.invalid"}]});
        assert_eq!(
            parse(same.to_string().as_bytes()).unwrap_err(),
            "discovery_duplicate"
        );
        assert!(parse(&vec![0; MAX as usize + 1]).is_err());
        assert!(request(&"a".repeat(501)).is_err());
    }
    #[test]
    #[cfg(windows)]
    fn windows_setup_can_infer_n1x_and_wsl() {
        let reply = json!({"schema":1,"connections":[{"name":"Local","wsl":"Ubuntu"},{"name":"N1X","n1x":true}]});
        let p = parse(reply.to_string().as_bytes()).unwrap();
        assert_eq!(p[0].kind, Kind::Wsl);
        assert_eq!(p[1].spark_mode, Some(SparkMode::Supervisor));
    }
}
