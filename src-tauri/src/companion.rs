//! Optional companion updates are independent from Eclipse's release feed.
//! The client owns its policy, transaction lock, verification and installer.
use crate::profile::Result;
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};

#[cfg(windows)]
mod windows;

static INSTALL: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Status,
    Check,
    Enable,
    Disable,
    Apply,
    #[cfg(windows)]
    #[serde(skip)]
    Background,
}

/// A signed Eclipse package may be downloaded while the desktop is busy.
/// Defer the restart without marking it as a failed installation.
pub fn before_restart() -> Result<MutexGuard<'static, ()>> {
    let guard = INSTALL.try_lock().map_err(|_| "update_session")?;
    #[cfg(windows)]
    if windows::busy() {
        return Err("update_session".into());
    }
    Ok(guard)
}

#[tauri::command]
pub async fn companion_update(operation: Operation) -> Result<Value> {
    #[cfg(windows)]
    return crate::worker(move || windows::run(operation)).await;
    #[cfg(not(windows))]
    {
        let _ = operation;
        Ok(Value::Null)
    }
}

pub fn watch() {
    #[cfg(windows)]
    if !cfg!(debug_assertions) {
        // Only the primary instance owns this worker. WebView timers can
        // pause indefinitely while the window is hidden in the tray.
        std::thread::spawn(|| {
            use std::time::Duration;
            std::thread::sleep(Duration::from_secs(30));
            loop {
                let _ = windows::run(Operation::Background);
                std::thread::sleep(Duration::from_secs(60));
            }
        });
    }
}
