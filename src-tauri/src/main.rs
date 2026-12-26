#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod assistant;
mod companion;
mod decision;
mod desktop;
mod discovery;
mod host;
mod profile;
mod spark;
mod supervisor;
mod updates;

use assistant::{Action, Assistant};
use profile::{Kind, Library, Profile, Result};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

fn data_dir(app: &AppHandle) -> Result<std::path::PathBuf> {
    app.path().app_config_dir().map_err(|_| "folder".into())
}

async fn worker<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "worker")?
}

#[tauri::command]
fn read_library(app: AppHandle) -> Result<Value> {
    let data = Library::load(&data_dir(&app)?.join("profiles.json"))?;
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .filter_map(|s| s.into_string().ok())
        .collect();
    let flag = |name: &str, values: &[&str]| {
        args.iter()
            .find_map(|s| s.strip_prefix(name).filter(|x| values.contains(x)))
    };
    Ok(
        json!({"library":data,"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"version":env!("CARGO_PKG_VERSION"),
              "target":flag("--target=",&["ssh","wsl","endpoint","spark","assisted"]),
              "sparkInstalled":supervisor::installed(),
              "profilesRequested":args.iter().any(|a| a=="--profiles"),
              "barRequested":args.iter().any(|a| a=="--bar" || a=="--tray"),
              "trayRequested":args.iter().any(|a| a=="--tray"),
              "startup":args.iter().any(|a| a=="--startup"),
              "assistant":flag("--assistant=",&["claude","codex"]),
              "language":flag("--language=",&["1031","1033"])}),
    )
}

#[tauri::command]
fn save_library(app: AppHandle, library: Library) -> Result<()> {
    library.validate()?;
    let manager = app.state::<decision::Managed>();
    let mut state = manager.lock()?;
    manager.before_save(&mut state, &library)?;
    library.save(&data_dir(&app)?.join("profiles.json"))
}

#[tauri::command]
async fn targets() -> Result<Value> {
    worker(|| Ok(host::targets())).await
}

#[tauri::command]
async fn operate(app: AppHandle, profile: Profile, action: String, token: String) -> Result<Value> {
    profile.validate()?;
    if matches!(action.as_str(), "stop" | "restart" | "start") {
        let manager = app.state::<decision::Managed>();
        let mut state = manager.lock()?;
        manager.before_change(&mut state, &profile.id, action != "stop")?;
    }
    worker(move || match profile.kind {
        Kind::Endpoint if matches!(action.as_str(), "discover" | "probe") => {
            let result = api::probe(&profile.url, &token);
            if profile.controller.is_none() {
                return result;
            }
            let mut status =
                result.unwrap_or_else(|e| json!({"state":"offline","apiError":e,"models":[]}));
            match host::execute(&profile, &action) {
                Ok(remote) => {
                    status["container"] = remote["container"].clone();
                    status["gpu"] = remote["gpu"].clone();
                }
                Err(e) => status["serviceError"] = json!(e),
            }
            Ok(status)
        }
        Kind::Endpoint if profile.controller.is_none() => Err("read_only".into()),
        _ => host::execute(&profile, &action),
    })
    .await
}

#[tauri::command]
fn setup_brief(profile: Profile) -> Result<String> {
    assistant::brief(&profile)
}

#[tauri::command]
async fn assistant_status(app: AppHandle, agent: Assistant) -> Result<Value> {
    let root = data_dir(&app)?.join("assistant");
    worker(move || assistant::status(agent, &root)).await
}

#[tauri::command]
async fn assistant_open(
    app: AppHandle,
    agent: Assistant,
    action: Action,
    profile: Option<Profile>,
) -> Result<()> {
    if let Some(p) = profile.as_ref() {
        p.validate()?;
    }
    let root = data_dir(&app)?.join("assistant");
    worker(move || assistant::launch(agent, action, &root, profile.as_ref())).await
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0)
}

fn main() {
    let context = tauri::generate_context!();
    // Tao's Windows class owns a DC. A layered HWND is incompatible with that
    // style. Let WebView2 composite just the bar, keeping dialogs fully opaque.
    #[cfg(windows)]
    let context = {
        let mut context = context;
        for window in &mut context.config_mut().app.windows {
            if window.label == "main" {
                window.transparent = true;
                window.background_color = None;
            }
        }
        context
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_menu_event(|app, event| desktop::handle_menu(app, event.id().as_ref()))
        .on_window_event(desktop::window_event)
        .setup(|app| {
            let root = app.path().app_config_dir()?;
            std::fs::create_dir_all(&root)?;
            let lock = std::fs::File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(root.join("instance.lock"))?;
            match lock.try_lock() {
                Ok(()) => {
                    app.manage(lock);
                }
                Err(std::fs::TryLockError::WouldBlock) => {
                    // A fixed, empty signal carries no arguments or commands.
                    let args: Vec<_> = std::env::args_os().skip(1).collect();
                    let has = |flag: &str| args.iter().any(|arg| arg == flag);
                    if has("--profiles") {
                        let _ = std::fs::create_dir(root.join("profiles.request"));
                    } else if !has("--tray") && !has("--startup") {
                        let signal = if has("--bar") {
                            "bar.request"
                        } else {
                            "show.request"
                        };
                        let _ = std::fs::create_dir(root.join(signal));
                    }
                    app.handle().exit(0);
                    return Ok(());
                }
                Err(std::fs::TryLockError::Error(err)) => return Err(err.into()),
            }
            decision::install(app)?;
            companion::watch();
            if desktop::tray(app).is_err() {
                eprintln!("Tray unavailable. Use the main window.");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            read_library,
            save_library,
            targets,
            operate,
            setup_brief,
            assistant_status,
            assistant_open,
            discovery::begin_discovery,
            discovery::read_discovery,
            discovery::end_discovery,
            desktop::layout,
            desktop::screens,
            desktop::device_info,
            decision::decision_operation,
            updates::app_update,
            companion::companion_update,
            desktop::tray_update,
            desktop::bar_menu,
            desktop::load_power,
            spark::spark_preferences,
            spark::spark_operation,
            quit
        ])
        .build(context)
        .expect("desktop runtime")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                decision::close(app);
            }
        });
}
