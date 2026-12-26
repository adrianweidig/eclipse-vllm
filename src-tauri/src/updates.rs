//! Stable releases only. The webview never supplies a URL, a filename, a
//! version or bytes to install. The signed index binds platform to package.
use crate::profile::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use reqwest::{blocking::Client, redirect::Policy};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{
    utils::{config::BundleType, platform::bundle_type},
    AppHandle, Manager,
};
use tauri_plugin_updater::{Update, UpdaterExt};

const BASE: &str = "https://github.com/adrianweidig/eclipse-vllm/releases";
const INDEX: &str =
    "https://github.com/adrianweidig/eclipse-vllm/releases/latest/download/latest.json";
const MAX_BINARY: u64 = 192 * 1024 * 1024;
const MAX_MANIFEST: u64 = 32 * 1024;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Serialize, Default, PartialEq, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PolicyMode {
    #[default]
    Automatic,
    Notify,
    Manual,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Startup,
    Status,
    Policy,
    Background,
    Check,
    Download,
    Apply,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    manifest: String,
    signature: String,
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or("update_store")?;
    fs::create_dir_all(dir).map_err(|_| "update_store")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "update_store")?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| "update_store")?;
    temp.persist(path).map_err(|_| "update_store")?;
    Ok(())
}

pub(crate) fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let info = fs::symlink_metadata(path).map_err(|_| "update_store")?;
    if !info.is_file() || info.len() > limit {
        return Err("update_store".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|_| "update_store")?;
    if bytes.len() as u64 > limit {
        return Err("update_store".into());
    }
    Ok(bytes)
}

fn load_policy(path: &Path) -> PolicyMode {
    match path.try_exists() {
        Ok(false) => PolicyMode::Automatic,
        _ => read_file(path, 64)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(PolicyMode::Manual),
    }
}

fn decode(text: &str) -> Result<String> {
    String::from_utf8(
        STANDARD
            .decode(text.trim())
            .map_err(|_| "update_signature")?,
    )
    .map_err(|_| "update_signature".into())
}

fn verify(bytes: &[u8], sig: &str, version: &str) -> Result<()> {
    let conf: Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).map_err(|_| "update_signature")?;
    let public = conf["plugins"]["updater"]["pubkey"]
        .as_str()
        .ok_or("update_signature")?;
    let key = PublicKey::decode(&decode(public)?).map_err(|_| "update_signature")?;
    let signature = Signature::decode(&decode(sig)?).map_err(|_| "update_signature")?;
    key.verify(bytes, &signature, true)
        .map_err(|_| "update_signature")?;
    let expected = format!("version:{version}");
    if !signature
        .trusted_comment()
        .split('\t')
        .any(|v| v == expected)
    {
        return Err("update_signature".into());
    }
    Ok(())
}

fn stable(raw: &str) -> Result<Version> {
    let v = Version::parse(raw).map_err(|_| "update_manifest")?;
    if !v.pre.is_empty() || !v.build.is_empty() || v.to_string() != raw {
        return Err("update_manifest".into());
    }
    Ok(v)
}

fn target() -> Result<String> {
    let name = tauri_plugin_updater::target().ok_or("update_platform")?;
    match bundle_type() {
        Some(BundleType::Nsis | BundleType::App) => Ok(name),
        Some(BundleType::Deb) => Ok(format!("{name}-deb")),
        Some(BundleType::AppImage) => Ok(format!("{name}-appimage")),
        _ => Err("update_platform".into()),
    }
}

fn suffix(key: &str) -> Result<&'static str> {
    match key {
        "windows-aarch64" => Ok("windows-arm64-setup.exe"),
        "windows-x86_64" => Ok("windows-x64-setup.exe"),
        "darwin-x86_64" | "darwin-aarch64" => Ok("macos-universal.app.tar.gz"),
        "linux-x86_64-deb" => Ok("linux-amd64.deb"),
        "linux-x86_64-appimage" => Ok("linux-amd64.AppImage"),
        _ => Err("update_platform".into()),
    }
}

fn exact_url(v: &Version, key: &str) -> Result<String> {
    Ok(format!(
        "{BASE}/download/v{v}/Eclipse-vLLM-{v}-{}",
        suffix(key)?
    ))
}

impl Pending {
    fn signed(&self) -> Result<(Version, Value)> {
        if self.manifest.len() > MAX_MANIFEST as usize || self.signature.len() > 4096 {
            return Err("update_manifest".into());
        }
        let data: Value = serde_json::from_str(&self.manifest).map_err(|_| "update_manifest")?;
        let version = data["version"].as_str().ok_or("update_manifest")?;
        let v = stable(version)?;
        verify(self.manifest.as_bytes(), &self.signature, version)?;
        Ok((v, data))
    }
    fn resolve(&self, app: &AppHandle) -> Result<Option<Update>> {
        let (v, data) = self.signed()?;
        if v <= stable(CURRENT)? {
            return Ok(None);
        }
        let key = target()?;
        let expected = exact_url(&v, &key)?;
        if data["platforms"][&key]["url"] != expected {
            return Err("update_manifest".into());
        }
        let update = app
            .updater_builder()
            .target(key)
            .build()
            .map_err(|_| "update_platform")?
            .restore_update(data)
            .map_err(|_| "update_manifest")?
            .ok_or("update_manifest")?;
        if update.download_url.as_str() != expected || update.version != v.to_string() {
            return Err("update_manifest".into());
        }
        Ok(Some(update))
    }
}

fn client() -> Result<Client> {
    Client::builder()
        .user_agent("Eclipse-vLLM-updater")
        .https_only(true)
        .no_proxy()
        .connect_timeout(Duration::from_secs(8))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5
                && attempt.url().scheme() == "https"
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| "update_network".into())
}

fn fetch(client: &Client, url: &str, max: u64) -> Result<Vec<u8>> {
    let seconds = if max == MAX_BINARY { 180 } else { 20 };
    let res = client
        .get(url)
        .timeout(Duration::from_secs(seconds))
        .send()
        .map_err(|_| "update_network")?;
    if res.status().as_u16() != 200 || res.content_length().is_some_and(|s| s > max) {
        return Err("update_network".into());
    }
    let mut data = Vec::new();
    res.take(max + 1)
        .read_to_end(&mut data)
        .map_err(|_| "update_network")?;
    if data.is_empty() || data.len() as u64 > max {
        return Err("update_manifest".into());
    }
    Ok(data)
}

fn latest(client: &Client) -> Result<Pending> {
    let manifest =
        String::from_utf8(fetch(client, INDEX, MAX_MANIFEST)?).map_err(|_| "update_manifest")?;
    let signature = String::from_utf8(fetch(client, &format!("{INDEX}.sig"), 4096)?)
        .map_err(|_| "update_signature")?;
    Ok(Pending {
        manifest,
        signature,
    })
}

struct Paths {
    mode: PathBuf,
    index: PathBuf,
    package: PathBuf,
    attempt: PathBuf,
}
impl Paths {
    fn new(app: &AppHandle) -> Result<Self> {
        let root = app
            .path()
            .app_cache_dir()
            .map_err(|_| "update_store")?
            .join("updates");
        Ok(Self {
            mode: crate::data_dir(app)?.join("updates.json"),
            index: root.join("pending.json"),
            package: root.join("pending.bin"),
            attempt: root.join("attempt"),
        })
    }
    fn discard(&self) {
        // Only files created by this updater in the application cache.
        for p in [&self.index, &self.package, &self.attempt] {
            let _ = fs::remove_file(p);
        }
    }
    fn cache(&self, app: &AppHandle) -> Result<Option<Update>> {
        if !self.index.try_exists().map_err(|_| "update_store")? {
            return Ok(None);
        }
        let saved: Pending = serde_json::from_slice(&read_file(&self.index, MAX_MANIFEST * 2)?)
            .map_err(|_| "update_manifest")?;
        let update = saved.resolve(app)?;
        if update.is_none() {
            self.discard();
        }
        Ok(update)
    }
    fn attempted(&self, update: &Update) -> bool {
        read_file(&self.attempt, 128).is_ok_and(|v| v == update.version.as_bytes())
    }
    fn install(&self, app: &AppHandle, u: Update) -> Result<()> {
        let bytes = read_file(&self.package, MAX_BINARY)?;
        u.verify(&bytes).map_err(|_| "update_signature")?;
        // Never loop on a blocked installer, user cancellation or lack of rights.
        write_file(&self.attempt, u.version.as_bytes())?;
        u.install(&bytes).map_err(|_| "update_install")?;
        #[cfg(not(windows))]
        app.request_restart();
        #[cfg(windows)]
        let _ = app;
        Ok(())
    }
}

fn auto_apply(mode: PolicyMode, action: Operation, debian: bool, attempted: bool) -> bool {
    mode == PolicyMode::Automatic && action == Operation::Startup && !debian && !attempted
}

fn perform(app: AppHandle, op: Operation, mode: Option<PolicyMode>) -> Result<Value> {
    let _guard = BUSY.try_lock().map_err(|_| "update_busy")?;
    let paths = Paths::new(&app)?;
    if op == Operation::Policy {
        let selection = mode.ok_or("update_store")?;
        write_file(
            &paths.mode,
            &serde_json::to_vec(&selection).map_err(|_| "update_store")?,
        )?;
        if selection != PolicyMode::Automatic {
            paths.discard();
        }
    }
    let mode = load_policy(&paths.mode);
    let debian = matches!(bundle_type(), Some(BundleType::Deb));
    let supported = !cfg!(debug_assertions) && target().is_ok_and(|key| suffix(&key).is_ok());
    let mut result = json!({"mode":mode,"supported":supported,"approval":debian,"current":CURRENT});
    if !supported {
        return Ok(result);
    }
    let cached = match paths.cache(&app) {
        Ok(v) => v,
        Err(e) => {
            paths.discard();
            return Err(e);
        }
    };
    if let Some(update) = &cached {
        result["staged"] = json!(update.version);
        result["attempted"] = json!(paths.attempted(update));
    }
    if op == Operation::Apply
        || cached
            .as_ref()
            .is_some_and(|update| auto_apply(mode, op, debian, paths.attempted(update)))
    {
        let update = cached.ok_or("update_missing")?;
        let _idle = match crate::companion::before_restart() {
            Ok(guard) => guard,
            Err(_) => {
                result["deferred"] = json!(true);
                return Ok(result);
            }
        };
        if let Err(e) = paths.install(&app, update) {
            if e == "update_signature" || e == "update_store" {
                paths.discard();
            }
            return Err(e);
        }
        result["installing"] = json!(true);
        return Ok(result);
    }
    if matches!(
        op,
        Operation::Startup | Operation::Policy | Operation::Status
    ) || (op == Operation::Background && mode == PolicyMode::Manual)
    {
        return Ok(result);
    }
    let client = client()?;
    let pending = latest(&client)?;
    let Some(update) = pending.resolve(&app)? else {
        return Ok(result);
    };
    if let Some(prior) = cached {
        if stable(&prior.version)? >= stable(&update.version)? {
            return Ok(result);
        }
    }
    result["available"] = json!(update.version);
    if mode == PolicyMode::Automatic || op == Operation::Download {
        let bytes = fetch(&client, update.download_url.as_str(), MAX_BINARY)?;
        update.verify(&bytes).map_err(|_| "update_signature")?;
        let serialized = serde_json::to_vec(&pending).map_err(|_| "update_store")?;
        write_file(&paths.package, &bytes)?;
        write_file(&paths.index, &serialized)?;
        result["staged"] = json!(update.version);
        result["attempted"] = json!(false);
    }
    Ok(result)
}

#[tauri::command]
pub async fn app_update(
    app: AppHandle,
    operation: Operation,
    mode: Option<PolicyMode>,
) -> Result<Value> {
    crate::worker(move || perform(app, operation, mode)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_platform_are_constrained() {
        assert_eq!(stable("0.3.0").unwrap(), Version::new(0, 3, 0));
        for v in ["0.3.1-rc.1", "1.0.0+build", "0.2", "latest", "2.0.0/../"] {
            assert!(stable(v).is_err());
        }
        assert!(suffix("windows-x86").is_err());
        assert_ne!(suffix("windows-aarch64"), suffix("windows-x86_64"));
        assert_eq!(suffix("darwin-x86_64"), suffix("darwin-aarch64"));
        let bad = Pending {
            manifest: r#"{"version":"9.9.9","platforms":{}}"#.into(),
            signature: "bad".into(),
        };
        assert!(bad.signed().is_err());
    }
    #[test]
    fn never_interrupt_a_session_or_retry_a_failed_boot() {
        assert!(auto_apply(
            PolicyMode::Automatic,
            Operation::Startup,
            false,
            false
        ));
        for action in [
            Operation::Background,
            Operation::Status,
            Operation::Check,
            Operation::Download,
            Operation::Policy,
        ] {
            assert!(!auto_apply(PolicyMode::Automatic, action, false, false));
        }
        for policy in [PolicyMode::Manual, PolicyMode::Notify] {
            assert!(!auto_apply(policy, Operation::Startup, false, false));
        }
        assert!(!auto_apply(
            PolicyMode::Automatic,
            Operation::Startup,
            true,
            false
        ));
        assert!(!auto_apply(
            PolicyMode::Automatic,
            Operation::Startup,
            false,
            true
        ));
    }
    #[test]
    fn settings_are_separate_and_invalid_preferences_fail_closed() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("profiles.json");
        let prefs = folder.path().join("updates.json");
        fs::write(&data, b"personal").unwrap();
        assert_eq!(load_policy(&prefs), PolicyMode::Automatic);
        for mode in [
            PolicyMode::Notify,
            PolicyMode::Manual,
            PolicyMode::Automatic,
        ] {
            write_file(&prefs, &serde_json::to_vec(&mode).unwrap()).unwrap();
            assert_eq!(load_policy(&prefs), mode);
        }
        write_file(&prefs, b"not-json").unwrap();
        assert_eq!(load_policy(&prefs), PolicyMode::Manual);
        assert_eq!(fs::read(data).unwrap(), b"personal");
    }
    #[test]
    #[ignore = "requires final signed release artifacts"]
    fn signed_packages() {
        let dir = PathBuf::from(std::env::var_os("ECLIPSE_RELEASE_DIR").unwrap());
        let signed = if std::env::var_os("ECLIPSE_CHECK_PUBLIC").is_some() {
            latest(&client().unwrap()).unwrap()
        } else {
            Pending {
                manifest: fs::read_to_string(dir.join("latest.json")).unwrap(),
                signature: fs::read_to_string(dir.join("latest.json.sig")).unwrap(),
            }
        };
        let (v, data) = signed.signed().unwrap();
        assert_eq!(v.to_string(), CURRENT);
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".to_string(), conf["plugins"]["updater"].clone());
        context.package_info_mut().version = Version::new(0, 4, 0);
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
        let release: tauri_plugin_updater::RemoteRelease =
            serde_json::from_value(data.clone()).unwrap();
        for key in [
            "windows-aarch64",
            "windows-x86_64",
            "darwin-aarch64",
            "darwin-x86_64",
            "linux-x86_64-deb",
            "linux-x86_64-appimage",
        ] {
            let url = exact_url(&v, key).unwrap();
            assert_eq!(release.download_url(key).unwrap().as_str(), url);
            let name = url.rsplit('/').next().unwrap();
            let bytes = fs::read(dir.join(name)).unwrap();
            let sig = release.signature(key).unwrap();
            let updater = app.updater_builder().target(key).build().unwrap();
            let restored = updater.restore_update(data.clone()).unwrap().unwrap();
            assert_eq!(restored.download_url.as_str(), url);
            assert_eq!(restored.version, CURRENT);
            restored.verify(&bytes).unwrap();
            let mut older = data.clone();
            older["version"] = json!("0.1.0");
            assert!(updater.restore_update(older).unwrap().is_none());
            let mut inflated = data.clone();
            inflated["version"] = json!("99.0.0");
            assert!(updater
                .restore_update(inflated)
                .unwrap()
                .unwrap()
                .verify(&bytes)
                .is_err());
            verify(&bytes, sig, CURRENT).unwrap();
            assert!(verify(&bytes, sig, "99.0.0").is_err());
            assert!(verify(&bytes[..bytes.len() - 1], sig, CURRENT).is_err());
        }
        let mut tampered = signed;
        tampered.manifest.push(' ');
        assert!(tampered.signed().is_err());
    }
}
