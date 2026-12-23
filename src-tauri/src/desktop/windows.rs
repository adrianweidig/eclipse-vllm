//! Windows-only desktop integration. No shell, WMI or external executables.
use serde_json::{json, Value};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

mod gpu;

#[repr(C)]
struct DisplayDevice {
    size: u32,
    name: [u16; 32],
    label: [u16; 128],
    flags: u32,
    path: [u16; 128],
    key: [u16; 128],
}

#[link(name = "user32")]
extern "system" {
    fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
    fn SetWindowLongW(window: *mut c_void, index: i32, value: i32) -> i32;
    fn SetLayeredWindowAttributes(window: *mut c_void, key: u32, alpha: u8, flags: u32) -> i32;
    fn EnumDisplayDevicesW(
        name: *const u16,
        index: u32,
        out: *mut DisplayDevice,
        flags: u32,
    ) -> i32;
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptHash(
        algorithm: usize,
        secret: *const u8,
        secret_size: u32,
        input: *const u8,
        input_size: u32,
        output: *mut u8,
        output_size: u32,
    ) -> i32;
}

/// Apply the opacity to the entire native webview, including the window chrome.
pub fn opacity(window: &tauri::WebviewWindow, transparency: u8) {
    const EX_STYLE: i32 = -20;
    const LAYERED: i32 = 0x80000;
    const ALPHA: u32 = 2;
    // Eclipse owns a single window. Never remove a style set by the OS or WebView2.
    static ADDED: AtomicBool = AtomicBool::new(false);
    let Ok(handle) = window.hwnd() else {
        return;
    };
    let alpha = ((u16::from(100 - transparency.min(75)) * 255 + 50) / 100) as u8;
    // SAFETY: this is the current webview's HWND. GWL_EXSTYLE is always a 32-bit LONG.
    unsafe {
        let style = GetWindowLongW(handle.0, EX_STYLE);
        if style & LAYERED == 0 {
            if alpha == 255 {
                return;
            }
            SetWindowLongW(handle.0, EX_STYLE, style | LAYERED);
            ADDED.store(true, Ordering::Relaxed);
        }
        SetLayeredWindowAttributes(handle.0, 0, alpha, ALPHA);
        if alpha == 255 && ADDED.swap(false, Ordering::Relaxed) {
            SetWindowLongW(handle.0, EX_STYLE, style & !LAYERED);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn decoded(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
}

/// Match the old bar's SHA-256 display key, without exposing interface paths.
pub fn legacy_key(name: &str) -> Option<String> {
    const SHA256: usize = 0x41; // BCRYPT_SHA256_ALG_HANDLE on Windows 10+
    let mut device = std::mem::MaybeUninit::<DisplayDevice>::zeroed();
    // SAFETY: DISPLAY_DEVICEW has only integer and fixed array fields.
    let path = unsafe {
        (*device.as_mut_ptr()).size = size_of::<DisplayDevice>() as u32;
        if EnumDisplayDevicesW(wide(name).as_ptr(), 0, device.as_mut_ptr(), 1) != 0 {
            decoded(&device.assume_init().path)
        } else {
            String::new()
        }
    };
    let value = if path.is_empty() { name } else { &path }.to_lowercase();
    let mut digest = [0; 32];
    // SAFETY: the string and output are live for the call, with byte lengths as declared.
    let status = unsafe {
        BCryptHash(
            SHA256,
            null(),
            0,
            value.as_ptr(),
            value.len() as u32,
            digest.as_mut_ptr(),
            digest.len() as u32,
        )
    };
    if status < 0 {
        return None;
    }
    use std::fmt::Write;
    let mut key = String::with_capacity(20);
    for b in &digest[..10] {
        write!(key, "{b:02x}").ok()?;
    }
    Some(key)
}

#[repr(C)]
#[derive(Default)]
struct PowerStatus {
    ac: u8,
    battery: u8,
    charge: u8,
    saver: u8,
    remaining: u32,
    full: u32,
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    size: u32,
    load: u32,
    total: u64,
    available: u64,
    other: [u64; 5],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
    fn SetThreadExecutionState(flags: u32) -> u32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn GetPhysicallyInstalledSystemMemory(kib: *mut u64) -> i32;
}

fn ac_power() -> Option<bool> {
    let mut status = PowerStatus::default();
    // SAFETY: SYSTEM_POWER_STATUS is a fixed-size output structure.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    match status.ac {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn device_info() -> Value {
    // All driver operations are serialized on a bounded worker. Even a stalled
    // display driver cannot hold the UI thread or block the separate power lease.
    let mut report = gpu::sample().unwrap_or_else(|| json!({"n1x":false}));
    if let Some(ac) = ac_power() {
        report["ac_power"] = json!(ac);
    }
    let mut memory = MemoryStatus {
        size: size_of::<MemoryStatus>() as u32,
        ..Default::default()
    };
    // SAFETY: writable output pointers with the Win32-specified sizes.
    if unsafe { GlobalMemoryStatusEx(&mut memory) } != 0 {
        report["ram_bytes"] = json!(memory.total);
        report["ram_used_bytes"] = json!(memory.total.saturating_sub(memory.available));
    }
    static INSTALLED: OnceLock<Option<u64>> = OnceLock::new();
    if let Some(bytes) = INSTALLED.get_or_init(|| {
        let mut kib = 0;
        // SAFETY: the SMBIOS function writes an unsigned 64-bit KiB count.
        (unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0)
            .then(|| kib.saturating_mul(1024))
    }) {
        report["installed_bytes"] = json!(bytes);
    }
    report
}

struct Lease {
    active: bool,
    display: bool,
    expires: Instant,
    reply: SyncSender<bool>,
}

pub fn load_power(active: bool, display: bool) -> bool {
    static POWER: OnceLock<Option<SyncSender<Lease>>> = OnceLock::new();
    if !active && POWER.get().is_none() {
        return false;
    }
    let Some(sender) = POWER.get_or_init(|| {
        let (sender, receiver) = sync_channel(2);
        std::thread::Builder::new()
            .name("eclipse-power".into())
            .spawn(move || power_loop(receiver))
            .ok()?;
        Some(sender)
    }) else {
        return false;
    };
    let (reply, result) = sync_channel(1);
    let lease = Lease {
        active,
        display,
        expires: Instant::now() + Duration::from_secs(15),
        reply,
    };
    sender.try_send(lease).is_ok() && result.recv_timeout(Duration::from_secs(1)).unwrap_or(false)
}

fn power_loop(receiver: Receiver<Lease>) {
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM: u32 = 1;
    const DISPLAY: u32 = 2;
    // Execution state is thread-scoped. Renew and clear it on this same thread.
    let mut expiry: Option<Instant> = None;
    loop {
        let lease = if let Some(deadline) = expiry {
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(1));
            match receiver.recv_timeout(wait) {
                Ok(lease) => lease,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline || ac_power() != Some(true) {
                        // SAFETY: reset only this worker's execution flags.
                        if unsafe { SetThreadExecutionState(CONTINUOUS) } == 0 {
                            return; // Thread exit clears even a failed release.
                        }
                        expiry = None;
                    }
                    continue;
                }
            }
        } else if let Ok(lease) = receiver.recv() {
            lease
        } else {
            return;
        };
        let active = lease.active && Instant::now() < lease.expires && ac_power() == Some(true);
        let mut flags = CONTINUOUS;
        if active {
            flags |= SYSTEM;
            if lease.display {
                flags |= DISPLAY;
            }
        }
        // SAFETY: only documented execution flags, never modifies the power plan.
        let success = unsafe { SetThreadExecutionState(flags) } != 0;
        if !success {
            let _ = lease.reply.send(false);
            return; // Windows clears thread requests even if the API itself failed.
        }
        expiry = active.then_some(lease.expires);
        let _ = lease.reply.send(active);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires Windows on an RTX Spark N1X with WDDM counters"]
    fn n1x_device_smoke() {
        let info = device_info();
        assert_eq!(info["n1x"], true);
        let segments = &info["gpu_segments"];
        for field in ["dedicated_bytes", "shared_bytes"] {
            assert!(segments[field].as_u64().is_some_and(|v| v > 0), "{field}");
        }
        for field in ["dedicated_used_bytes", "shared_used_bytes"] {
            assert!(segments[field].is_u64(), "{field}");
        }
        let total = info["ram_bytes"].as_u64().expect("Windows RAM");
        assert!(total > 0 && info["ram_used_bytes"].as_u64().is_some_and(|v| v <= total));
        // NVML and SMBIOS are optional. Report only public resource counters.
        println!(
            "N1X · AC {} · RAM {} / {} · installed {} · WDDM {} · NVML {}",
            info["ac_power"],
            info["ram_used_bytes"],
            total,
            info["installed_bytes"],
            segments,
            info["gpu_live"]
        );
    }
}
