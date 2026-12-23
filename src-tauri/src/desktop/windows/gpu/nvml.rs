//! Optional NVML telemetry. Resolve only fixed driver functions from System32.
use super::{is_spark, wide, Handle};
use serde_json::{json, Value};
use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *const c_void;
}

type Init = unsafe extern "C" fn() -> i32;
type ByIndex = unsafe extern "C" fn(u32, *mut Handle) -> i32;
type Name = unsafe extern "C" fn(Handle, *mut c_char, u32) -> i32;
type Get = unsafe extern "C" fn(Handle, *mut u32) -> i32;
type GetKind = unsafe extern "C" fn(Handle, u32, *mut u32) -> i32;
type Utilization = unsafe extern "C" fn(Handle, *mut [u32; 2]) -> i32;

pub(super) struct Device {
    module: Handle,
    device: Handle,
    shutdown: Option<Init>,
    utilization: Option<Utilization>,
    temperature: Option<GetKind>,
    clock: Option<GetKind>,
    state: Option<Get>,
}

impl Device {
    pub(super) fn open() -> Option<Self> {
        const SYSTEM32: u32 = 0x800;
        // SAFETY: the DLL stays loaded for the lifetime of Device. Each symbol
        // is paired with its NVML signature and checked before invocation.
        unsafe {
            let module = LoadLibraryExW(wide("nvml.dll").as_ptr(), null_mut(), SYSTEM32);
            if module.is_null() {
                return None;
            }
            macro_rules! function {
                ($name:literal, $signature:ty) => {{
                    let symbol = GetProcAddress(module, $name.as_ptr());
                    if symbol.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<*const c_void, $signature>(symbol))
                    }
                }};
            }
            let mut probe = Self {
                module,
                device: null_mut(),
                shutdown: None,
                utilization: function!(c"nvmlDeviceGetUtilizationRates", Utilization),
                temperature: function!(c"nvmlDeviceGetTemperature", GetKind),
                clock: function!(c"nvmlDeviceGetClockInfo", GetKind),
                state: function!(c"nvmlDeviceGetPerformanceState", Get),
            };
            let init = function!(c"nvmlInit_v2", Init)?;
            let shutdown = function!(c"nvmlShutdown", Init)?;
            let by_index = function!(c"nvmlDeviceGetHandleByIndex_v2", ByIndex)?;
            let get_name = function!(c"nvmlDeviceGetName", Name)?;
            if init() != 0 {
                return None;
            }
            probe.shutdown = Some(shutdown);
            for index in 0..32 {
                if by_index(index, &mut probe.device) != 0 || probe.device.is_null() {
                    break;
                }
                let mut name = [0u8; 128];
                if get_name(probe.device, name.as_mut_ptr().cast(), name.len() as u32) == 0
                    && is_spark(&String::from_utf8_lossy(&name))
                {
                    return Some(probe);
                }
            }
        }
        None
    }

    pub(super) fn read(&self) -> Value {
        let mut live = json!({});
        let mut use_rates = [0; 2];
        let mut value = 0;
        // SAFETY: initialized driver and live device. nvmlUtilization_t contains
        // exactly two unsigned integers, and each other getter writes one.
        unsafe {
            if self
                .utilization
                .is_some_and(|f| f(self.device, &mut use_rates) == 0)
                && use_rates[0] <= 100
            {
                live["load"] = json!(use_rates[0]);
            }
            if self
                .temperature
                .is_some_and(|f| f(self.device, 0, &mut value) == 0)
            {
                live["temperature"] = json!(value);
            }
            if self
                .clock
                .is_some_and(|f| f(self.device, 1, &mut value) == 0)
            {
                live["sm_mhz"] = json!(value);
            }
            if self.state.is_some_and(|f| f(self.device, &mut value) == 0) && value <= 15 {
                live["pstate"] = json!(value);
            }
        }
        live
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: shutdown balances only a successful init. Release the DLL last.
        unsafe {
            if let Some(shutdown) = self.shutdown {
                shutdown();
            }
            FreeLibrary(self.module);
        }
    }
}
