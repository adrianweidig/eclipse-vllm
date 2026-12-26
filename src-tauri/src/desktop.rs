use crate::profile::Result;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

#[cfg(windows)]
mod windows;

const TRAY: &str = "eclipse";

#[tauri::command]
pub async fn device_info() -> Result<Value> {
    #[cfg(windows)]
    return crate::worker(|| Ok(windows::device_info())).await;
    #[cfg(not(windows))]
    Ok(json!({"n1x":false}))
}

/// A short, AC-only lease for activity observed on a standalone local server.
#[tauri::command]
pub async fn load_power(active: bool, display: bool) -> Result<bool> {
    #[cfg(windows)]
    return crate::worker(move || Ok(windows::load_power(active, display))).await;
    #[cfg(not(windows))]
    {
        let _ = (active, display);
        Ok(false)
    }
}

fn key(m: &Monitor) -> String {
    m.name()
        .cloned()
        .unwrap_or_else(|| format!("{},{}", m.position().x, m.position().y))
}

fn monitors(window: &WebviewWindow) -> Result<Vec<Monitor>> {
    let mut list = window.available_monitors().map_err(|_| "display")?;
    list.sort_by_key(|m| (m.position().x, m.position().y));
    Ok(list)
}

// Position order can differ from the Windows display numbers, and numbers
// need not be consecutive. Keep native keys private to the selection value.
fn display_numbers<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let numbers: Vec<usize> = keys
        .map(|key| {
            key.strip_prefix(r"\\.\DISPLAY")
                .and_then(|s| s.parse().ok())
                .unwrap_or_default()
        })
        .collect();
    if numbers
        .iter()
        .enumerate()
        .any(|(i, n)| *n == 0 || numbers[..i].contains(n))
    {
        return (1..=numbers.len()).collect();
    }
    numbers
}

fn reveal(window: &WebviewWindow) {
    let _ = window.unminimize();
    // The monitor that hosted the bar may have disappeared while it was hidden.
    if let (Ok(p), Ok(size), Ok(list)) = (
        window.outer_position(),
        window.outer_size(),
        monitors(window),
    ) {
        if !list.iter().any(|m| {
            let area = m.work_area();
            p.x + size.width as i32 >= area.position.x + 48
                && p.x + 48 <= area.position.x + area.size.width as i32
                && p.y + size.height as i32 >= area.position.y + 32
                && p.y + 32 <= area.position.y + area.size.height as i32
        }) {
            let _ = window.center();
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

fn toggle(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true) {
            let _ = window.hide();
        } else {
            reveal(&window);
        }
    }
}

pub fn window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    let tauri::WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    if window.label() != "main" {
        return;
    }
    // Keep the WebView, manager and renewal worker alive on a native close
    // (e.g. Alt+F4). The explicit Quit command uses app.exit directly.
    let tray = window.app_handle().tray_by_id(TRAY).is_some();
    if (tray && window.hide().is_ok()) || window.minimize().is_ok() {
        api.prevent_close();
    } else {
        // Never strand an instance lock behind an inaccessible window.
        window.app_handle().exit(0);
    }
}

#[tauri::command]
pub async fn screens(window: WebviewWindow) -> Result<Value> {
    // Display interface lookups may consult the graphics driver. Keep them
    // and the single-instance filesystem signals off the webview thread.
    crate::worker(move || read_screens(window)).await
}

fn read_screens(window: WebviewWindow) -> Result<Value> {
    if let Ok(dir) = window.app_handle().path().app_config_dir() {
        let profiles = std::fs::remove_dir(dir.join("profiles.request")).is_ok();
        let bar = std::fs::remove_dir(dir.join("bar.request")).is_ok();
        if std::fs::remove_dir(dir.join("show.request")).is_ok() || profiles || bar {
            reveal(&window);
            if profiles {
                let _ = window.emit("eclipse-tray", "profiles");
            } else if bar {
                let _ = window.emit("eclipse-tray", "bar");
            }
        }
    }
    let current = window.current_monitor().map_err(|_| "display")?;
    let screens = monitors(&window)?;
    let numbers = display_numbers(screens.iter().map(|m| m.name().map_or("", String::as_str)));
    let list: Vec<_> = screens
        .iter()
        .zip(numbers)
        .map(|(m, number)| {
            #[cfg(windows)]
            let legacy_key = m.name().and_then(|name| windows::legacy_key(name));
            #[cfg(not(windows))]
            let legacy_key: Option<String> = None;
            json!({
                "key":key(m),"number":number,"legacyKey":legacy_key,"width":m.size().width,"height":m.size().height,
                "scale":(100.0*m.scale_factor()).round(),"x":m.position().x,"y":m.position().y
            })
        })
        .collect();
    let mut fraction = 0.5;
    if let Some(m) = &current {
        let width = window.outer_size().map_err(|_| "display")?.width;
        let left = window.outer_position().map_err(|_| "display")?.x;
        let span = m.work_area().size.width.saturating_sub(width);
        if span > 0 {
            fraction = ((left - m.work_area().position.x) as f64 / span as f64).clamp(0.0, 1.0);
        }
    }
    Ok(
        json!({"list":list,"monitor":current.as_ref().map(key),"position":fraction,
        "visible":window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false)}),
    )
}

#[allow(clippy::too_many_arguments)] // Preserve the original flat IPC contract.
#[tauri::command]
pub fn layout(
    window: WebviewWindow,
    bar: bool,
    monitor: String,
    position: f64,
    pinned: bool,
    width: u32,
    hidden: Option<bool>,
    compact: Option<bool>,
    passive: Option<bool>,
) -> Result<()> {
    // A companion appearing or disappearing may resize the strip. A stale
    // visibility sample must never hide, reveal or focus the user's window.
    let passive = passive.unwrap_or_default();
    let hide =
        !passive && hidden.unwrap_or_default() && window.app_handle().tray_by_id(TRAY).is_some();
    if hide {
        window.hide().map_err(|_| "display")?;
    }
    let target = window
        .available_monitors()
        .map_err(|_| "display")?
        .into_iter()
        .find(|m| key(m) == monitor)
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(m) = target else {
        return if hide || passive {
            Ok(())
        } else {
            window.show().map_err(|_| "display".into())
        };
    };
    let area = m.work_area();
    let scale = m.scale_factor();
    let (w, h) = if bar {
        (
            width.clamp(350, 1240),
            if compact == Some(true) { 56 } else { 64 },
        )
    } else {
        (950, 738)
    };
    let width = ((w as f64 * scale).round() as u32).min(area.size.width);
    let height = ((h as f64 * scale).round() as u32).min(area.size.height.saturating_sub(12));
    let x = area.position.x
        + ((area.size.width - width) as f64 * if bar { position.clamp(0., 1.) } else { 0.5 })
            .round() as i32;
    let y = area.position.y
        + if bar {
            (6. * scale) as i32
        } else {
            ((area.size.height - height) / 2) as i32
        };
    if !passive {
        window
            .set_always_on_top(bar && pinned)
            .map_err(|_| "display")?;
    }
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|_| "display")?;
    window
        .set_size(PhysicalSize::new(width, height))
        .map_err(|_| "display")?;
    if !hide && !passive {
        window.show().map_err(|_| "display")?;
    }
    Ok(())
}

#[derive(Default, PartialEq, Eq)]
struct TrayOptions {
    spark: bool,
    german: bool,
    keep_display: bool,
    gaming: bool,
    monitor: String,
    screens: Vec<(String, u32, u32)>,
}

#[derive(Default)]
struct TrayState {
    options: Option<TrayOptions>,
    tooltip: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BarMenu {
    german: bool,
    spark: bool,
    transparency: u8,
    compact: bool,
    pinned: bool,
    monitor: String,
    items: Vec<(String, String, bool)>,
    keep_display: bool,
    gaming: bool,
}

fn display_key(id: &str) -> bool {
    matches!(
        id,
        "qwen4"
            | "mistral-5-nano"
            | "decisions"
            | "vram"
            | "ram"
            | "shared"
            | "showLoad"
            | "showGpu"
    ) || (id.len() == 36 && uuid::Uuid::parse_str(id).is_ok())
}

#[tauri::command]
pub async fn bar_menu(window: WebviewWindow, options: BarMenu) -> Result<()> {
    if options.transparency > 75
        || options.items.len() > 42
        || options.items.iter().any(|(key, name, _)| {
            !display_key(key)
                || name.is_empty()
                || name.chars().count() > 96
                || name.chars().any(char::is_control)
        })
    {
        return Err("display".into());
    }
    let settings = TrayOptions {
        german: options.german,
        spark: options.spark,
        keep_display: options.keep_display,
        gaming: options.gaming,
        monitor: options.monitor.clone(),
        screens: monitors(&window)
            .unwrap_or_default()
            .iter()
            .map(|m| (key(m), m.size().width, m.size().height))
            .collect(),
    };
    let popup = menu(window.app_handle(), &settings, Some(&options)).map_err(|_| "display")?;
    window.popup_menu(&popup).map_err(|_| "display".into())
}

fn menu(
    app: &AppHandle,
    options: &TrayOptions,
    bar: Option<&BarMenu>,
) -> tauri::Result<Menu<tauri::Wry>> {
    let tr = |de: &'static str, en: &'static str| if options.german { de } else { en };
    let mut builder = MenuBuilder::new(app)
        .text(
            "show",
            tr("Eclipse ein- / ausblenden", "Show / hide Eclipse"),
        )
        .separator();
    if let Some(b) = bar {
        let check = |id: &str, name: &str, checked: bool| {
            CheckMenuItem::with_id(app, id, name, true, checked, None::<&str>)
        };
        let mut fade = SubmenuBuilder::new(app, tr("Transparenz", "Transparency"));
        let mut levels = vec![0, 10, 25, 40, 55, 75, b.transparency];
        levels.sort_unstable();
        levels.dedup();
        for value in levels {
            fade = fade.item(&check(
                &format!("fade:{value}"),
                &format!("{value} %"),
                value == b.transparency,
            )?);
        }
        fade = fade
            .separator()
            .text("appearance", tr("Genau einstellen …", "Adjust precisely…"));
        builder = builder
            .text("catalog", tr("Modelle verwalten", "Manage models"))
            .text("add", tr("Modell anbinden …", "Connect model…"))
            .separator()
            .item(&fade.build()?);
        if !b.items.is_empty() {
            let mut items = SubmenuBuilder::new(app, tr("Sichtbare Elemente", "Visible items"));
            for (id, name, checked) in &b.items {
                items = items.item(&check(
                    &format!("visible:{id}"),
                    &name.replace('&', "&&"),
                    *checked,
                )?);
            }
            builder = builder.item(&items.build()?);
        }
        builder = builder
            .item(&check("compact", tr("Kompakt", "Compact"), b.compact)?)
            .item(&check(
                "pinned",
                tr("Immer im Vordergrund", "Always on top"),
                b.pinned,
            )?)
            .text("center", tr("Leiste zentrieren", "Center bar"))
            .separator();
    }
    if options.spark {
        builder = builder
            .text("play:qwen4", tr("Qwen 4 starten", "Start Qwen 4"))
            .text(
                "play:mistral-5-nano",
                tr("Mistral 5 Nano starten", "Start Mistral 5 Nano"),
            )
            .text("decisions", tr("Entscheidungsmodelle", "Decision models"))
            .text("stop", tr("Aktives Modell stoppen", "Stop active model"))
            .separator()
            .text("profiles", tr("Modellprofile", "Model profiles"))
            .text("trial", tr("Kurztest", "Quick test"))
            .item(&CheckMenuItem::with_id(
                app,
                "gaming",
                tr("Spielmodus", "Gaming mode"),
                true,
                options.gaming,
                None::<&str>,
            )?)
            .item(&CheckMenuItem::with_id(
                app,
                "display",
                tr(
                    "Bildschirm bei Modelllast am Netz anlassen",
                    "Keep display awake under load on AC",
                ),
                true,
                options.keep_display,
                None::<&str>,
            )?);
    }
    if !options.screens.is_empty() {
        let mut submenu = SubmenuBuilder::new(app, tr("Bildschirm", "Screen"));
        let numbers = display_numbers(options.screens.iter().map(|s| s.0.as_str()));
        for ((id, w, h), number) in options.screens.iter().zip(numbers) {
            submenu = submenu.item(&CheckMenuItem::with_id(
                app,
                format!("screen:{id}"),
                format!("{number} · {w} × {h}"),
                true,
                id == &options.monitor,
                None::<&str>,
            )?);
        }
        builder = builder.item(&submenu.build()?);
    }
    if bar.is_some() || options.spark {
        builder = builder
            .text("appearance", tr("Leiste anpassen", "Customize bar"))
            .separator();
    }
    builder
        .text("quit", tr("Eclipse beenden", "Quit Eclipse"))
        .build()
}

fn tooltip_text(input: &str) -> String {
    // NOTIFYICONDATAW.szTip holds 128 UTF-16 code units including its terminator.
    let mut units = 0;
    input
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take_while(|c| {
            units += c.len_utf16();
            units <= 127
        })
        .collect()
}

#[tauri::command]
pub fn tray_update(
    window: WebviewWindow,
    spark: bool,
    language: String,
    tooltip: String,
    keep_display: bool,
    gaming: bool,
    monitor: String,
) -> bool {
    let app = window.app_handle();
    let Some(icon) = app.tray_by_id(TRAY) else {
        return false;
    };
    let state = app.state::<Mutex<TrayState>>();
    let Ok(mut cache) = state.try_lock() else {
        return true;
    };
    let tooltip = tooltip_text(&tooltip);
    if tooltip != cache.tooltip && icon.set_tooltip(Some(&tooltip)).is_ok() {
        cache.tooltip = tooltip;
    }
    // Linux AppIndicator cannot replace the menu after creation.
    if cfg!(target_os = "linux") {
        return true;
    }
    let options = TrayOptions {
        spark,
        german: language == "de",
        keep_display,
        gaming,
        monitor,
        screens: monitors(&window)
            .unwrap_or_default()
            .iter()
            .map(|m| (key(m), m.size().width, m.size().height))
            .collect(),
    };
    if cache.options.as_ref() != Some(&options)
        && menu(app, &options, None)
            .and_then(|next| icon.set_menu(Some(next)))
            .is_ok()
    {
        cache.options = Some(options);
    }
    true
}

pub fn handle_menu(app: &AppHandle, action: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match action {
        "show" => return toggle(app),
        "quit" => return app.exit(0),
        "play:qwen4"
        | "play:mistral-5-nano"
        | "decisions"
        | "stop"
        | "profiles"
        | "trial"
        | "display"
        | "gaming"
        | "catalog"
        | "add"
        | "compact"
        | "pinned"
        | "center"
        | "appearance" => {}
        _ if action
            .strip_prefix("fade:")
            .and_then(|s| s.parse::<u8>().ok())
            .is_some_and(|v| v <= 75) => {}
        _ if action.strip_prefix("visible:").is_some_and(display_key) => {}
        _ => {
            let Some(id) = action.strip_prefix("screen:") else {
                return;
            };
            if !monitors(&window).is_ok_and(|list| list.iter().any(|m| key(m) == id)) {
                return;
            }
        }
    }
    // Check items toggle themselves. Reconcile with the actual UI state even
    // when an operation was cancelled or the selected screen is already active.
    if let Ok(mut cache) = app.state::<Mutex<TrayState>>().try_lock() {
        cache.options = None;
    }
    reveal(&window);
    let _ = window.emit("eclipse-tray", action);
}

pub fn tray(app: &mut tauri::App) -> tauri::Result<()> {
    app.manage(Mutex::new(TrayState::default()));
    let initial = menu(app.handle(), &TrayOptions::default(), None)?;
    TrayIconBuilder::with_id(TRAY)
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../icons/128x128.png"
        ))?)
        .tooltip("Eclipse · vLLM")
        .menu(&initial)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_numbers_agree_across_menus_without_exposing_device_paths() {
        let rearranged = [r"\\.\DISPLAY4", r"\\.\DISPLAY2", r"\\.\DISPLAY1"];
        assert_eq!(display_numbers(rearranged.into_iter()), [4, 2, 1]);
        for keys in [
            ["Built-in", "External"],
            [r"\\.\DISPLAY2", "External"],
            [r"\\.\DISPLAY2", r"\\.\DISPLAY2"],
        ] {
            assert_eq!(display_numbers(keys.into_iter()), [1, 2]);
        }
    }

    #[test]
    fn tooltip_preserves_whole_utf16_characters() {
        let full = format!("{}🌘", "A".repeat(125));
        assert_eq!(tooltip_text(&format!("{full}x")), full);
        assert_eq!(
            tooltip_text(&format!("{}🌘", "A".repeat(126))),
            "A".repeat(126)
        );
        assert_eq!(tooltip_text("Qwen\0\nVRAM"), "Qwen\nVRAM");
    }
}
