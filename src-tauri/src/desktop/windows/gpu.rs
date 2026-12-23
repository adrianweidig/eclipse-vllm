//! RTX Spark N1X telemetry. Keep adapter handles and device identifiers private
//! to this worker. In particular, DXGI process budgets cannot stand in for
//! whole-adapter WDDM use, and shared capacity overlaps system memory.
use super::{decoded, wide};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

mod nvml;

type Reply = SyncSender<Value>;

// Capacity is static on this integrated adapter. Never return stale load or
// memory usage if a slow driver cannot provide a reading in time.
static CAPACITY: OnceLock<Value> = OnceLock::new();

pub(super) fn sample() -> Option<Value> {
    static PROBE: OnceLock<Option<SyncSender<Reply>>> = OnceLock::new();
    let sender = PROBE
        .get_or_init(|| {
            let (sender, receiver) = sync_channel(1);
            std::thread::Builder::new()
                .name("eclipse-gpu".into())
                .spawn(move || probe(receiver))
                .ok()?;
            Some(sender)
        })
        .as_ref()?;
    let (reply, result) = sync_channel(1);
    if sender.try_send(reply).is_err() {
        return CAPACITY.get().cloned();
    }
    result
        .recv_timeout(Duration::from_secs(4))
        .ok()
        .or_else(|| CAPACITY.get().cloned())
}

fn probe(receiver: Receiver<Reply>) {
    while let Ok(mut reply) = receiver.recv() {
        let adapter = find_spark();
        let base = match &adapter {
            Some(desc) => CAPACITY
                .get_or_init(|| {
                    json!({
                        "n1x":true,
                        "gpu_segments":{
                            "dedicated_bytes":desc.dedicated.saturating_add(desc.system),
                            "shared_bytes":desc.shared,
                        },
                    })
                })
                .clone(),
            None => CAPACITY
                .get()
                .cloned()
                .unwrap_or_else(|| json!({"n1x":false})),
        };
        // Only initialize optional driver resources for the N1X adapter.
        let counters = adapter.as_ref().and_then(Counters::open);
        let nvml = adapter.as_ref().and_then(|_| nvml::Device::open());
        let started = Instant::now();
        let mut last = None::<Instant>;
        let mut sample = Value::Null;
        loop {
            if last.is_none_or(|stamp| stamp.elapsed() >= Duration::from_secs(1)) {
                sample.clone_from(&base);
                if let Some(counters) = &counters {
                    counters.read(&mut sample["gpu_segments"]);
                }
                if let Some(device) = &nvml {
                    sample["gpu_live"] = device.read();
                }
                last = Some(Instant::now());
            }
            let _ = reply.send(sample.clone());
            // Keep healthy driver handles across polls, retry failed counters
            // at most every five minutes and release all handles while idle.
            if CAPACITY.get().is_some()
                && started.elapsed() >= Duration::from_secs(300)
                && (sample["gpu_segments"]["dedicated_used_bytes"].is_null()
                    || sample["gpu_segments"]["shared_used_bytes"].is_null()
                    || sample["gpu_live"].as_object().is_none_or(|v| v.is_empty()))
            {
                break;
            }
            let Ok(next) = receiver.recv_timeout(Duration::from_secs(30)) else {
                break;
            };
            reply = next;
        }
    }
}

#[repr(C)]
struct AdapterDesc {
    name: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    dedicated: usize,
    system: usize,
    shared: usize,
    luid_low: u32,
    luid_high: i32,
    flags: u32,
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[link(name = "dxgi")]
extern "system" {
    fn CreateDXGIFactory1(id: *const Guid, object: *mut *mut c_void) -> i32;
}

struct Com(*mut c_void);

impl Com {
    // All Com values are non-null, owned DXGI interfaces with a COM vtable.
    unsafe fn slot(&self, index: usize) -> *const c_void {
        let table = *self.0.cast::<*const *const c_void>();
        *table.add(index)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(*mut c_void) -> u32;
        // SAFETY: IUnknown::Release is slot 2 on every COM interface.
        unsafe {
            std::mem::transmute::<*const c_void, Release>(self.slot(2))(self.0);
        }
    }
}

fn is_spark(name: &str) -> bool {
    name.contains("RTX Spark N1X")
}

fn find_spark() -> Option<AdapterDesc> {
    const FACTORY_1: Guid = Guid(
        0x770aae78,
        0xf26f,
        0x4dba,
        [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    );
    type Enumerate = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type Describe = unsafe extern "system" fn(*mut c_void, *mut AdapterDesc) -> i32;
    // SAFETY: the IID requests IDXGIFactory1::EnumAdapters1 (slot 12), which
    // returns IDXGIAdapter1::GetDesc1 (slot 10). All calls check HRESULT and
    // initialize their output before use. Each acquired reference is dropped once.
    unsafe {
        let mut factory = null_mut();
        if CreateDXGIFactory1(&FACTORY_1, &mut factory) < 0 || factory.is_null() {
            return None;
        }
        let factory = Com(factory);
        let enumerate = std::mem::transmute::<*const c_void, Enumerate>(factory.slot(12));
        for index in 0..32 {
            let mut adapter = null_mut();
            if enumerate(factory.0, index, &mut adapter) < 0 || adapter.is_null() {
                break;
            }
            let adapter = Com(adapter);
            let describe = std::mem::transmute::<*const c_void, Describe>(adapter.slot(10));
            let mut desc = std::mem::MaybeUninit::<AdapterDesc>::zeroed();
            if describe(adapter.0, desc.as_mut_ptr()) < 0 {
                continue;
            }
            let desc = desc.assume_init();
            if desc.vendor == 0x10de && is_spark(&decoded(&desc.name)) {
                return Some(desc);
            }
        }
    }
    None
}

#[repr(C)]
#[derive(Default)]
struct CounterValue {
    status: u32,
    value: i64,
}

type Handle = *mut c_void;

#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, data: usize, query: *mut Handle) -> i32;
    fn PdhAddEnglishCounterW(
        query: Handle,
        path: *const u16,
        data: usize,
        counter: *mut Handle,
    ) -> i32;
    fn PdhCollectQueryData(query: Handle) -> i32;
    fn PdhGetFormattedCounterValue(
        counter: Handle,
        format: u32,
        kind: *mut u32,
        result: *mut CounterValue,
    ) -> i32;
    fn PdhCloseQuery(query: Handle) -> i32;
}

struct Counters {
    query: Handle,
    fields: Vec<(&'static str, Handle)>,
}

impl Counters {
    fn open(desc: &AdapterDesc) -> Option<Self> {
        let mut query = null_mut();
        // SAFETY: PDH owns counters for the lifetime of the query. A failed
        // counter is omitted rather than interpreted as zero GPU usage.
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 || query.is_null() {
                return None;
            }
            let mut counters = Self {
                query,
                fields: Vec::new(),
            };
            let luid = format!(
                "luid_0x{:08x}_0x{:08x}_phys_0",
                desc.luid_high as u32, desc.luid_low
            );
            for (name, field) in [
                ("Dedicated Usage", "dedicated_used_bytes"),
                ("Shared Usage", "shared_used_bytes"),
                ("Total Committed", "committed_bytes"),
            ] {
                let path = wide(&format!(r"\GPU Adapter Memory({luid})\{name}"));
                let mut handle = null_mut();
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut handle) == 0
                    && !handle.is_null()
                {
                    counters.fields.push((field, handle));
                }
            }
            (!counters.fields.is_empty()).then_some(counters)
        }
    }

    fn read(&self, segments: &mut Value) {
        const LARGE_NO_SCALE: u32 = 0x1400;
        // SAFETY: all handles belong to this live query. LARGE selects the
        // 64-bit member of PDH_FMT_COUNTERVALUE. Accept VALID_DATA / NEW_DATA.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return;
            }
            for &(field, handle) in &self.fields {
                let mut result = CounterValue::default();
                if PdhGetFormattedCounterValue(handle, LARGE_NO_SCALE, null_mut(), &mut result) == 0
                    && result.status <= 1
                    && result.value >= 0
                {
                    segments[field] = json!(result.value);
                }
            }
        }
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: this is the query returned by PdhOpenQueryW, closed once.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_n1x_matches() {
        assert!(is_spark("NVIDIA RTX Spark N1X (Blackwell RTX GPU)"));
        assert!(!is_spark("NVIDIA NPU"));
        assert!(!is_spark("NVIDIA RTX PRO"));
    }
}
