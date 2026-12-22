use crate::profile::Result;
use serde_json::{json, Value};
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

fn key(m: &Monitor) -> String {
    m.name()
        .cloned()
        .unwrap_or_else(|| format!("{},{}", m.position().x, m.position().y))
}

#[tauri::command]
pub fn screens(window: WebviewWindow) -> Result<Value> {
    if let Ok(dir) = window.app_handle().path().app_config_dir() {
        if std::fs::remove_dir(dir.join("show.request")).is_ok() {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    let current = window.current_monitor().map_err(|_| "display")?;
    let mut monitors = window.available_monitors().map_err(|_| "display")?;
    monitors.sort_by_key(|m| (m.position().x, m.position().y));
    let list: Vec<_> = monitors
        .iter()
        .map(|m| {
            json!({
                "key":key(m),"width":m.size().width,"height":m.size().height,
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
    Ok(json!({"list":list,"monitor":current.as_ref().map(key),"position":fraction}))
}

#[tauri::command]
pub fn layout(
    window: WebviewWindow,
    bar: bool,
    monitor: String,
    position: f64,
    pinned: bool,
    width: u32,
) -> Result<()> {
    let target = window
        .available_monitors()
        .map_err(|_| "display")?
        .into_iter()
        .find(|m| key(m) == monitor)
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(m) = target else {
        return window.show().map_err(|_| "display".into());
    };
    let area = m.work_area();
    let scale = m.scale_factor();
    let (w, h) = if bar {
        (width.clamp(350, 1100), 64)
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
    window
        .set_always_on_top(bar && pinned)
        .map_err(|_| "display")?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|_| "display")?;
    window
        .set_size(PhysicalSize::new(width, height))
        .map_err(|_| "display")?;
    window.show().map_err(|_| "display".into())
}

pub fn tray(app: &mut tauri::App) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show", "Show Eclipse")
        .separator()
        .text("quit", "Quit Eclipse")
        .build()?;
    let show = |app: &tauri::AppHandle| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    };
    TrayIconBuilder::new()
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../icons/128x128.png"
        ))?)
        .tooltip("Eclipse · vLLM")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}
