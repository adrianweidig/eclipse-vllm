//! Windows N1X control. Only a saved local profile can select a backend.
use crate::profile::{Kind, Library, Profile, Result, SparkMode};
use crate::{host, supervisor};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, WebviewWindow};

fn hex(value: &Value) -> String {
    let source = value.to_string();
    let mut out = String::with_capacity(source.len() * 2);
    for byte in source.as_bytes() {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn script(req: &Value) -> Vec<u8> {
    static CODE: OnceLock<String> = OnceLock::new();
    let code = CODE.get_or_init(|| {
        macro_rules! modules {
            ($($name:literal),+) => { json!({$($name:include_str!(concat!("../spark/", $name, ".py"))),+}) };
        }
        let modules = modules!("__init__","main","assets","recipes","engine","client","serve",
            "mistral_loader","codex_tools","decision_service","decision_vllm");
        format!("{}\neclipse('{}','{}',",include_str!("../bootstrap.py"), env!("CARGO_PKG_VERSION"), hex(&modules))
    });
    format!("{code}'{}')\n", hex(req)).into_bytes()
}

pub(super) fn standalone(p: &Profile, req: &Value) -> Result<Value> {
    let seconds = match req["action"].as_str() {
        Some("prepare") => 14400,
        Some("start" | "normal") => 1250,
        Some("stop" | "gaming") => 180,
        Some("trial") => 360,
        Some("open-web") => return Err("unsupported".into()),
        _ => 40,
    };
    let mut cmd = host::system("wsl.exe");
    cmd.args([
        "--distribution",
        &p.target,
        "--cd",
        "~",
        "--exec",
        "/usr/bin/python3",
        "-I",
        "-B",
        "-",
    ]);
    let (ok, data) = host::bounded(cmd, script(req), seconds)?;
    if !ok {
        return Err("wsl".into());
    }
    let value: Value = serde_json::from_slice(&data).map_err(|_| "protocol")?;
    if let Some(code) = value["error"].as_str() {
        return Err(match code {
            "invalid" | "busy" | "docker" | "not_owned" | "spark_path" | "spark_state"
            | "spark_hardware" | "spark_space" | "spark_download" | "spark_integrity"
            | "spark_image" | "spark_prepare" | "spark_port" | "spark_start" | "spark_stop"
            | "spark_timeout" | "spark_key" | "spark_offline" | "spark_trial"
            | "spark_cancelled" => code,
            _ => "protocol",
        }
        .into());
    }
    if !value.is_object() {
        return Err("protocol".into());
    }
    Ok(value)
}

#[tauri::command]
pub fn spark_preferences() -> Result<Value> {
    if cfg!(windows) && supervisor::installed() {
        Ok(supervisor::preferences())
    } else {
        Err("missing".into())
    }
}

fn request(
    p: &Profile,
    action: &str,
    variant: Option<&str>,
    settings: Option<Value>,
    trial: Option<Value>,
) -> Result<Value> {
    if p.kind != Kind::Spark
        || !matches!(
            action,
            "probe"
                | "info"
                | "start"
                | "stop"
                | "save"
                | "gaming"
                | "normal"
                | "toggle-display"
                | "copy-key"
                | "open-web"
                | "trial"
                | "prepare"
                | "cancel-prepare"
        )
    {
        return Err("invalid".into());
    }
    let mut req = json!({"id": p.id,"port":8000,"decisionPort":8002,"action":action});
    if matches!(action, "prepare" | "save" | "start" | "trial") {
        let v = variant.ok_or("invalid")?;
        if !matches!(
            v,
            "nvfp4" | "nvfp4-256k" | "mistral-5-nano" | "nemotron-decision"
        ) {
            return Err("invalid".into());
        }
        req["variant"] = json!(v);
    } else if variant.is_some() {
        return Err("invalid".into());
    }
    if let Some(opts) = settings {
        if !matches!(action, "start" | "save" | "prepare")
            || !opts.is_object()
            || opts.to_string().len() > 1024
        {
            return Err("invalid".into());
        }
        req["settings"] = opts;
    } else if action == "save" {
        return Err("invalid".into());
    }
    if let Some(data) = trial {
        if action != "trial" || !data.is_object() || data.to_string().len() > 131072 {
            return Err("invalid".into());
        }
        req["trial"] = data;
    } else if action == "trial" {
        return Err("invalid".into());
    }
    Ok(req)
}

#[tauri::command]
pub async fn spark_operation(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    action: String,
    variant: Option<String>,
    settings: Option<Value>,
    trial: Option<Value>,
) -> Result<Value> {
    if !cfg!(windows) {
        return Err("unsupported".into());
    }
    let file = crate::data_dir(&app)?.join("profiles.json");
    let manager = tauri::Manager::state::<crate::decision::Managed>(&app)
        .inner()
        .clone();
    crate::worker(move || {
        let data = Library::load(&file)?.ok_or("spark_profile")?;
        let p = data
            .profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or("spark_profile")?;
        let req = request(p, &action, variant.as_deref(), settings, trial)?;
        let _guard = if matches!(action.as_str(), "start" | "stop" | "gaming" | "normal") {
            let mut state = manager.lock()?;
            let paired = if action == "start" && req["settings"].is_null() {
                let info = request(p, "probe", None, None, None)?;
                let r = match p.spark_mode {
                    Some(SparkMode::Supervisor) => supervisor::execute(&info, &|_| {})?,
                    Some(SparkMode::Standalone) => standalone(p, &info)?,
                    None => return Err("spark_profile".into()),
                };
                let v = variant.as_deref().ok_or("invalid")?;
                r["model_options"][v]["with_decision"] == true
            } else {
                false
            };
            manager.before_spark(&mut state, p, &req, paired)?;
            Some(state)
        } else {
            None
        };
        let result = match p.spark_mode {
            Some(SparkMode::Supervisor) => supervisor::execute(&req, &|delta| {
                let _ = window.emit("eclipse-delta", delta);
            })?,
            Some(SparkMode::Standalone) => standalone(p, &req)?,
            None => return Err("spark_profile".into()),
        };
        if action == "copy-key" {
            copy(&window, result["key"].as_str().ok_or("spark_key")?)?;
            return Ok(json!({"copied": true}));
        }
        if result.get("key").is_some() {
            return Err("protocol".into());
        }
        Ok(result)
    })
    .await
}

#[cfg(not(windows))]
fn copy(_: &WebviewWindow, _: &str) -> Result<()> {
    Err("unsupported".into())
}

#[cfg(windows)]
fn copy(window: &WebviewWindow, text: &str) -> Result<()> {
    use std::ffi::c_void;
    type Handle = *mut c_void;
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, data: Handle) -> Handle;
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, size: usize) -> Handle;
        fn GlobalLock(mem: Handle) -> Handle;
        fn GlobalUnlock(mem: Handle) -> i32;
        fn GlobalFree(mem: Handle) -> Handle;
    }

    fn set(format: u32, words: &[u16]) -> bool {
        // On success the system takes ownership of this movable allocation.
        unsafe {
            let mem = GlobalAlloc(2, std::mem::size_of_val(words));
            if mem.is_null() {
                return false;
            }
            let ptr = GlobalLock(mem).cast::<u16>();
            if !ptr.is_null() {
                ptr.copy_from_nonoverlapping(words.as_ptr(), words.len());
                GlobalUnlock(mem);
                if !SetClipboardData(format, mem).is_null() {
                    return true;
                }
            }
            GlobalFree(mem);
            false
        }
    }

    if !(12..=4096).contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("spark_key".into());
    }
    let hwnd = window.hwnd().map_err(|_| "clipboard")?;
    let key: Vec<_> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(hwnd.0) == 0 {
            return Err("clipboard".into());
        }
        let ok = EmptyClipboard() != 0
            && ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"]
                .iter()
                .all(|name| {
                    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
                    let format = RegisterClipboardFormatW(name.as_ptr());
                    format != 0 && set(format, &[0, 0])
                })
            && set(13, &key);
        CloseClipboard();
        if !ok {
            return Err("clipboard".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spark_is_a_local_profile_with_a_single_owner() {
        let mut p:Profile=serde_json::from_value(json!({
            "id":uuid::Uuid::new_v4().to_string(),"name":"RTX Spark N1X","kind":"spark",
            "sparkMode":"standalone","target":"Linux","url":"","port":8000,"model":"",
            "image":"vllm/vllm-openai:v0.35.0","context":8192,"gpu":80,"parallel":4,"offload":0,"kv":"auto"
        })).unwrap();
        p.validate().unwrap();
        assert!(host::execute(&p, "probe").is_err());
        assert!(request(&p, "start", Some("unknown"), None, None).is_err());
        assert!(request(&p, "trial", Some("nvfp4"), None, None).is_err());
        assert!(request(&p, "stop", None, Some(json!({})), None).is_err());
        p.spark_mode = Some(SparkMode::Supervisor);
        assert!(p.validate().is_err());
        p.target.clear();
        p.validate().unwrap();
        assert!(request(&p, "probe", None, None, None).is_ok());
        p.controller = Some(Kind::Ssh);
        assert!(p.validate().is_err());
        p.controller = None;
        p.kind = Kind::Endpoint;
        p.url = "https://example.org".into();
        assert!(p.validate().is_err());
        p.spark_mode = None;
        p.controller = Some(Kind::Spark);
        p.service = "engine".into();
        p.service_type = "docker".into();
        assert!(p.validate().is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "Requires ECLIPSE_SMOKE_WSL and a local Docker host. Temporary home, no model start."]
    fn standalone_wsl_probe() {
        let distro = std::env::var("ECLIPSE_SMOKE_WSL").unwrap();
        assert!(crate::profile::atom(&distro, 96));
        let id = uuid::Uuid::new_v4().to_string();
        let mut code=String::from("import os,tempfile\nshield=tempfile.TemporaryDirectory()\nos.environ['HOME']=shield.name\n");
        let mut command = host::system("wsl.exe");
        command.args([
            "--distribution",
            &distro,
            "--cd",
            "~",
            "--exec",
            "/usr/bin/python3",
            "-I",
            "-B",
            "-",
        ]);
        code.push_str(
            &String::from_utf8(script(
                &json!({"action":"info","id":id,"port":8000,"decisionPort":8002}),
            ))
            .unwrap(),
        );
        code.push_str("\nshield.cleanup()\n");
        let (ok, out) = host::bounded(command, code.into_bytes(), 45).unwrap();
        assert!(ok);
        let result: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(result["error"], Value::Null);
        assert_eq!(result["docker"], true);
        assert_eq!(result["desired"], "off");
        assert_eq!(result["state"], "off");
        assert_eq!(result["prepared"]["nvfp4"], false);
        assert!(result.get("key").is_none());
    }

    #[test]
    fn embedded_payload_is_data() {
        let source = String::from_utf8(script(&json!({"trial":"pretend_command_here"}))).unwrap();
        assert!(!source.contains("pretend_command_here"));
        assert!(source.contains("from spark.main import run"));
    }
}
