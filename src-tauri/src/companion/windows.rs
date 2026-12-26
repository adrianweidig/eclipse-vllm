//! Windows SkyUse adapter. Never accept a command, package URL, version or path
//! from the WebView. Keep the existing SkyUse preference as the single source.
use super::{Operation, INSTALL};
use crate::{profile::Result, supervisor::plain, updates::read_file};
use semver::Version;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::os::windows::{io::FromRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const RUNNER: &str = r"pipeline-venv\Scripts\python.exe";
const UPDATE: &str = r"scripts\skyuse_managed_update.py";
const INIT: &str = r"scripts\skydive_pipeline\__init__.py";
const FILES: &[&str] = &[
    UPDATE,
    INIT,
    r"scripts\skyuse_update.py",
    r"scripts\skydive_pipeline\session_access.py",
    r"scripts\skydive_pipeline\ownership.py",
];
const INTERVAL: u64 = 900;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Opening these objects is read-only. Existence indicates a live lease,
// regardless of the event signal. Any access error other than missing is busy.
fn event(name: &str) -> bool {
    use std::{ffi::c_void, os::windows::io::OwnedHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    }
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated buffer. Request only SYNCHRONIZE, no modification.
    let handle = unsafe { OpenEventW(0x0010_0000, 0, name.as_ptr()) };
    if handle.is_null() {
        return std::io::Error::last_os_error().raw_os_error() != Some(2);
    }
    // SAFETY: OpenEventW returned a distinct owned kernel handle.
    drop(unsafe { OwnedHandle::from_raw_handle(handle) });
    true
}

pub(super) fn busy() -> bool {
    [
        r"Local\SkyDiveLocal.Stop.v1",
        r"Local\SkyUse.Readers.Stop.v1",
        r"Local\SkyUse.Microphone.v1",
        r"Local\SkyUse.Installing.v1",
    ]
    .into_iter()
    .any(event)
}

fn home() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("SkyUse");
    (path.is_absolute() && plain(&path, true)).then_some(path)
}

fn file(base: &Path, name: &str, limit: u64) -> Option<Vec<u8>> {
    let path = base.join(name);
    if !plain(&path, false) {
        return None;
    }
    read_file(&path, limit).ok()
}

fn metadata(base: &Path, name: &str) -> Value {
    file(base, name, 2048)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn version(raw: &str) -> Option<Version> {
    let v = Version::parse(raw).ok()?;
    (v.pre.is_empty() && v.build.is_empty() && raw.len() <= 48).then_some(v)
}

fn installed(base: &Path) -> Option<Version> {
    if !plain(&base.join("scripts"), true) || !plain(&base.join(r"scripts\skydive_pipeline"), true)
    {
        return None;
    }
    let bytes = file(base, INIT, 8192)?;
    std::str::from_utf8(&bytes).ok()?.lines().find_map(|line| {
        let v = line
            .strip_prefix("__version__")?
            .trim()
            .strip_prefix('=')?
            .trim();
        version(v.strip_prefix('"')?.strip_suffix('"')?)
    })
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut out, "{byte:02x}").expect("writing to a String");
    }
    out
}

// Sanity-check the managed installer inventory before executing the client
// updater. Release authenticity is checked by SkyUse, not by the local hashes.
fn managed(base: &Path) -> bool {
    if !plain(base, true)
        || base.join("install.json").try_exists().unwrap_or(true)
        || ![
            r"pipeline-venv",
            r"pipeline-venv\Scripts",
            "scripts",
            r"scripts\skydive_pipeline",
        ]
        .iter()
        .all(|d| plain(&base.join(d), true))
        || !plain(&base.join(RUNNER), false)
        || !plain(&base.join(r"pipeline-venv\pyvenv.cfg"), false)
    {
        return false;
    }
    let Some(inventory) = file(base, "managed-install.json", 4 * 1024 * 1024)
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return false;
    };
    FILES.iter().all(|name| {
        let path = base.join(name);
        let Some(expected) = path
            .to_str()
            .and_then(|key| inventory.get(key))
            .and_then(Value::as_str)
        else {
            return false;
        };
        let Some(bytes) = file(base, name, 512 * 1024) else {
            return false;
        };
        digest(&bytes).eq_ignore_ascii_case(expected)
    })
}

fn enabled(base: &Path) -> bool {
    metadata(base, "update-policy.json") == json!({"schema":1,"auto":true})
}

fn due(last: &Value, current: &Version, clock: u64) -> bool {
    let wait = if last["status"] == "deferred" {
        30
    } else {
        INTERVAL
    };
    last["current"] != current.to_string()
        || last["checked_at"]
            .as_u64()
            .is_none_or(|stamp| stamp > clock || clock - stamp >= wait)
}

fn safe_error(raw: &Value) -> &'static str {
    match raw.as_str().or_else(|| raw["code"].as_str()).unwrap_or("") {
        "tool" => "tool",
        "digest" | "source" | "attestation" | "provenance" | "verify" | "size" | "asset"
        | "archive" | "tls" => "verify",
        "network" | "timeout" | "http" | "restricted" | "rate_limit" | "request" | "download" => {
            "network"
        }
        "install" | "installation" => "install",
        _ => "failed",
    }
}

fn report(current: &Version, last: &Value, auto: bool) -> Value {
    let mut result = json!({"current":current.to_string(),"managed":true,"auto":auto});
    let status = last["status"].as_str().unwrap_or_default();
    if last["current"] != result["current"]
        && !(status == "installed" && last["version"] == result["current"])
    {
        return result;
    }
    if let Some(stamp) = last["checked_at"].as_u64().filter(|t| *t <= now()) {
        result["checkedAt"] = json!(stamp);
    }
    if last["ok"] == false || status == "error" {
        result["error"] = json!(safe_error(&last["error"]));
        return result;
    }
    if let Some(v) = last["version"].as_str().and_then(version) {
        result["latest"] = json!(v.to_string());
        result["available"] = json!(v > *current);
        if matches!(
            status,
            "current" | "ahead" | "available" | "deferred" | "installed" | "restart"
        ) {
            result["status"] = json!(status);
        }
    }
    result
}

fn arguments(op: Operation) -> Result<&'static [&'static str]> {
    Ok(match op {
        Operation::Status => return Err("unsupported".into()),
        Operation::Check => &["--check", "--json"],
        Operation::Enable => &["--auto", "on", "--json"],
        Operation::Disable => &["--auto", "off", "--json"],
        Operation::Apply => &["--apply", "--json"],
        // The on-use path checks the authoritative policy and interval again
        // inside SkyUse's cross-process lock, then guards the commit point.
        Operation::Background => &["--on-use"],
    })
}

fn execute(base: &Path, op: Operation) -> Result<Value> {
    let mut command = Command::new(base.join(RUNNER));
    command
        .current_dir(base)
        .creation_flags(0x0800_0000)
        .args(["-I", "-B", "-X", "utf8"])
        .arg(base.join(UPDATE))
        .args(arguments(op)?);
    let timeout = match op {
        Operation::Apply | Operation::Background => 2400,
        _ => 30,
    };
    let (ok, bytes) = crate::host::bounded(command, Vec::new(), timeout).map_err(|_| "failed")?;
    if op == Operation::Background && ok {
        return Ok(Value::Null);
    }
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| "failed")?;
    if !ok || raw["ok"] != true {
        return Err(safe_error(&raw["error"]).into());
    }
    Ok(raw)
}

fn snapshot(base: &Path, current: &Version) -> Value {
    report(
        current,
        &metadata(base, "update-result.json"),
        enabled(base),
    )
}

fn handle(
    base: &Path,
    current: &Version,
    op: Operation,
    occupied: bool,
    invoke: impl FnOnce(&Path, Operation) -> Result<Value>,
) -> Result<Value> {
    let auto = enabled(base);
    if op == Operation::Background
        && (!auto || occupied || !due(&metadata(base, "update-result.json"), current, now()))
    {
        return Ok(Value::Null);
    }
    if !managed(base) {
        return if op == Operation::Status {
            Ok(json!({"managed":false, "current":current.to_string()}))
        } else {
            Err("unmanaged".into())
        };
    }
    if op == Operation::Status {
        let mut state = snapshot(base, current);
        state["blocked"] = json!(occupied);
        state["busy"] = json!(INSTALL.try_lock().is_err());
        return Ok(state);
    }
    if op == Operation::Apply && occupied {
        return Err("deferred".into());
    }
    let _guard = INSTALL.try_lock().map_err(|_| "busy")?;
    let response = invoke(base, op)?;
    if response["status"] == "busy" {
        return Err("busy".into());
    }
    let actual = installed(base).ok_or("restart")?;
    if op == Operation::Check {
        if response["current"] != actual.to_string()
            || response["version"].as_str().and_then(version).is_none()
        {
            return Err("failed".into());
        }
        let mut view = report(&actual, &response, enabled(base));
        view["checkedAt"] = json!(now());
        view["blocked"] = json!(occupied);
        return Ok(view);
    }
    if op == Operation::Apply
        && response["status"] == "installed"
        && response["version"] != actual.to_string()
    {
        return Err("restart".into());
    }
    if matches!(op, Operation::Enable | Operation::Disable)
        && enabled(base) != (op == Operation::Enable)
    {
        return Err("failed".into());
    }
    let mut view = snapshot(base, &actual);
    view["blocked"] = json!(occupied);
    Ok(view)
}

pub(super) fn run(op: Operation) -> Result<Value> {
    let Some(base) = home() else {
        return Ok(Value::Null);
    };
    if op == Operation::Background && !enabled(&base) {
        return Ok(Value::Null);
    }
    let Some(current) = installed(&base) else {
        return if op == Operation::Status || op == Operation::Background {
            Ok(Value::Null)
        } else {
            Err("unmanaged".into())
        };
    };
    handle(&base, &current, op, busy(), execute)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        fs::create_dir_all(base.join(r"scripts\skydive_pipeline")).unwrap();
        fs::create_dir_all(base.join(r"pipeline-venv\Scripts")).unwrap();
        for path in [RUNNER, r"pipeline-venv\pyvenv.cfg"] {
            fs::write(base.join(path), []).unwrap();
        }
        let mut inventory = json!({});
        for name in FILES {
            let path = base.join(name);
            let input = if *name == INIT {
                r#"__version__ = "4.4.0""#
            } else {
                "# test"
            };
            fs::write(&path, input).unwrap();
            inventory[path.to_str().unwrap()] = json!(digest(input.as_bytes()));
        }
        fs::write(base.join("managed-install.json"), inventory.to_string()).unwrap();
        dir
    }

    fn never(_: &Path, _: Operation) -> Result<Value> {
        panic!("this case must not launch an updater")
    }

    #[test]
    fn interval_tracks_the_installed_version_and_never_uses_webview_commands() {
        let current = version("4.4.0").unwrap();
        let mut last = json!({"checked_at":100,"current":"4.4.0","status":"current"});
        assert!(!due(&last, &current, 999));
        assert!(due(&last, &current, 1000));
        assert!(due(&last, &current, 99));
        assert!(due(&last, &version("4.5.0").unwrap(), 105));
        last["status"] = json!("deferred");
        assert!(!due(&last, &current, 129));
        assert!(due(&last, &current, 130));
        for raw in [r#""background""#, r#""--apply""#, r#"{"apply":"file"}"#] {
            assert!(serde_json::from_str::<Operation>(raw).is_err());
        }
        assert!(version("4.4.0-beta.1").is_none());
        assert_eq!(arguments(Operation::Background).unwrap(), ["--on-use"]);
    }

    #[test]
    fn reporting_omits_local_details_and_unrelated_versions() {
        assert_eq!(safe_error(&json!("provenance")), "verify");
        assert_eq!(safe_error(&json!("download")), "network");
        assert_eq!(safe_error(&json!("restricted")), "network");
        let current = version("4.4.0").unwrap();
        let private = json!({"current":"4.4.0","ok":false,"error":{"code":"attestation","message":"secret"},"path":"local"});
        assert_eq!(
            report(&current, &private, true),
            json!({"current":"4.4.0","auto":true,"managed":true,"error":"verify"})
        );
        let bad = json!({"current":"4.4.0","version":"file://example","status":"available"});
        assert!(report(&current, &bad, false).get("latest").is_none());
        let stale = json!({"current":"4.3.0","version":"5.0.0","status":"available"});
        assert!(report(&current, &stale, true).get("available").is_none());
    }

    #[test]
    fn unmanaged_or_modified_installations_cannot_execute() {
        let dir = fixture();
        let base = dir.path();
        let current = installed(base).unwrap();
        assert!(managed(base));
        fs::write(base.join(UPDATE), "changed").unwrap();
        assert_eq!(
            handle(base, &current, Operation::Status, false, never).unwrap()["managed"],
            false
        );
        for op in [Operation::Check, Operation::Enable, Operation::Apply] {
            assert_eq!(
                handle(base, &current, op, false, never).unwrap_err(),
                "unmanaged"
            );
        }
        fs::write(base.join(UPDATE), "# test").unwrap();
        fs::write(base.join("install.json"), "{}").unwrap();
        assert!(!managed(base));
    }

    #[test]
    fn companion_policy_and_idle_gate_are_independent_of_eclipse_updates() {
        let dir = fixture();
        let base = dir.path();
        let current = installed(base).unwrap();
        let policy = base.join("update-policy.json");
        let receipt = base.join("update-result.json");
        for raw in [
            "{}",
            r#"{"schema":1,"auto":false}"#,
            r#"{"schema":1,"auto":true,"unexpected":true}"#,
        ] {
            fs::write(&policy, raw).unwrap();
            assert!(handle(base, &current, Operation::Background, false, never)
                .unwrap()
                .is_null());
        }
        fs::write(&policy, r#"{"schema":1,"auto":true}"#).unwrap();
        assert!(handle(base, &current, Operation::Background, true, never)
            .unwrap()
            .is_null());
        assert_eq!(
            handle(base, &current, Operation::Apply, true, never).unwrap_err(),
            "deferred"
        );
        fs::write(
            &receipt,
            json!({"current":"4.4.0","checked_at":now()}).to_string(),
        )
        .unwrap();
        assert!(handle(base, &current, Operation::Background, false, never)
            .unwrap()
            .is_null());
        fs::write(&receipt, "{}").unwrap();
        let checked = handle(base, &current, Operation::Check, false, |_, _| {
            Ok(json!({
                "current":"4.4.0","version":"4.5.0","status":"available","release_url":"private"
            }))
        })
        .unwrap();
        assert_eq!(checked["available"], true);
        assert!(checked.get("release_url").is_none());
        assert_eq!(installed(base), Some(current.clone()));
        let view = handle(base, &current, Operation::Background, false, |dir, op| {
            assert!(op == Operation::Background);
            assert!(super::super::before_restart().is_err());
            fs::write(dir.join(INIT), r#"__version__ = "4.5.0""#).unwrap();
            fs::write(
                &receipt,
                json!({"current":"4.4.0","status":"installed","version":"4.5.0","ok":true})
                    .to_string(),
            )
            .unwrap();
            Ok(Value::Null)
        })
        .unwrap();
        assert_eq!(view["current"], "4.5.0");
        assert_eq!(view["status"], "installed");
        assert_eq!(view["available"], false);
        assert!(enabled(base));
    }

    #[test]
    #[ignore = "read-only check of the installed managed Windows client against its own public release feed"]
    fn installed_skyuse_check() {
        let before = run(Operation::Status).unwrap();
        assert_eq!(before["managed"], true);
        let checked = run(Operation::Check).unwrap();
        assert_eq!(checked["current"], before["current"]);
        assert_eq!(checked["auto"], before["auto"]);
        assert!(checked["latest"].is_string());
        eprintln!(
            "SkyUse {} · latest {} · auto {} · active lease {}",
            checked["current"], checked["latest"], checked["auto"], checked["blocked"]
        );
    }
}
