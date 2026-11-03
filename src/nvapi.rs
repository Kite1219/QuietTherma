//! Optional, read-only live NVIDIA telemetry using ASUS's traced NVAPI paths.
//! The voltage selector is also present in ASUS's GPUControlLibrary.dll. The
//! private layout is version gated and tested against this installed driver.
//! Layout evidence: NvAPIWrapper/Native/GPU/Structures/PrivateVoltageStatusV1.cs
//! https://github.com/falahati/NvAPIWrapper
//! No clock, voltage, power-policy, or tuning setter is resolved or called.

use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

type Library = *mut c_void;
type Device = *mut c_void;
type QueryFn = unsafe extern "C" fn(u32) -> *mut c_void;
type InitFn = unsafe extern "C" fn() -> i32;
type UnloadFn = unsafe extern "C" fn() -> i32;
type EnumFn = unsafe extern "C" fn(*mut Device, *mut u32) -> i32;
type VoltageFn = unsafe extern "C" fn(Device, *mut VoltageStatus) -> i32;
type ClocksFn = unsafe extern "C" fn(Device, *mut Clocks) -> i32;
type ThermalFn = unsafe extern "C" fn(Device, u32, *mut Thermal) -> i32;
type UsageFn = unsafe extern "C" fn(Device, *mut Usage) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> Library;
    fn GetProcAddress(module: Library, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: Library) -> i32;
    fn GetLastError() -> u32;
}

const INITIALIZE: u32 = 0x0150_e828;
const ENUM_PHYSICAL_GPUS: u32 = 0xe5ac_921f;
const UNLOAD: u32 = 0xd22b_dd7e;
const GET_VOLTAGE: u32 = 0x465f_9bcf;
const VOLTAGE_VERSION: u32 = 0x0001_004c;
const GET_CLOCKS: u32 = 0xdcb6_16c3;
const GET_THERMAL: u32 = 0xe364_0a56;
const GET_USAGE: u32 = 0x60de_d2ed;
const CLOCKS_VERSION: u32 = 0x0002_0108;
const THERMAL_VERSION: u32 = 0x0001_0044;
const USAGE_VERSION: u32 = 0x0001_0048;

// These public layouts and units are defined in NVIDIA's original nvapi.h.
// https://raw.githubusercontent.com/NVIDIA/nvapi/main/nvapi.h
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ClockDomain { present: u32, frequency_khz: u32 }
#[repr(C)]
#[derive(Default)]
struct Clocks { version: u32, clock_type: u32, domain: [ClockDomain; 32] }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ThermalSensor { controller: i32, minimum: u32, maximum: u32, current: u32, target: i32 }
#[repr(C)]
#[derive(Default)]
struct Thermal { version: u32, count: u32, sensor: [ThermalSensor; 3] }
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct UsageDomain { present: u32, percentage: u32 }
#[repr(C)]
#[derive(Default)]
struct Usage { version: u32, flags: u32, domain: [UsageDomain; 8] }
const _: [(); 264] = [(); std::mem::size_of::<Clocks>()];
const _: [(); 68] = [(); std::mem::size_of::<Thermal>()];
const _: [(); 72] = [(); std::mem::size_of::<Usage>()];

#[repr(C)]
#[derive(Default)]
struct VoltageStatus {
    version: u32,
    unknown1: u32,
    unknown2: [u32; 8],
    voltage_uv: u32,
    unknown3: [u32; 8],
}
const _: [(); 76] = [(); std::mem::size_of::<VoltageStatus>()];

struct LoadedLibrary(Library);
impl Drop for LoadedLibrary {
    fn drop(&mut self) { unsafe { FreeLibrary(self.0); } }
}

pub struct Nvapi {
    _library: LoadedLibrary,
    device: Device,
    unload: UnloadFn,
    voltage: VoltageFn,
    clocks: Option<ClocksFn>,
    thermal: Option<ThermalFn>,
    usage: Option<UsageFn>,
    last_microvolts: Option<u32>,
    last_error: Option<String>,
    last_metric_errors: Vec<String>,
}

impl Nvapi {
    pub fn new() -> Result<Self, String> {
        let path: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let library = unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), 0x800) };
        if library.is_null() {
            return Err(format!("NVIDIA voltage library unavailable (Windows error {})", unsafe { GetLastError() }));
        }
        let library = LoadedLibrary(library);
        unsafe {
            let address = GetProcAddress(library.0, b"nvapi_QueryInterface\0".as_ptr().cast());
            if address.is_null() { return Err("NVIDIA driver has no NVAPI query interface".to_owned()); }
            let query: QueryFn = std::mem::transmute(address);
            let initialize: InitFn = interface(query, INITIALIZE)?;
            let unload: UnloadFn = interface(query, UNLOAD)?;
            let enumerate: EnumFn = interface(query, ENUM_PHYSICAL_GPUS)?;
            let voltage: VoltageFn = interface(query, GET_VOLTAGE)?;
            let clocks: Option<ClocksFn> = interface(query, GET_CLOCKS).ok();
            let thermal: Option<ThermalFn> = interface(query, GET_THERMAL).ok();
            let usage: Option<UsageFn> = interface(query, GET_USAGE).ok();
            let rc = initialize();
            if rc != 0 { return Err(format!("NVAPI initialization returned {rc}")); }
            let mut devices = [null_mut(); 64];
            let mut count = 0;
            let rc = enumerate(devices.as_mut_ptr(), &mut count);
            if rc != 0 || count == 0 || count > devices.len() as u32 || devices[0].is_null() {
                unload();
                return Err(format!("NVAPI GPU enumeration returned {rc}, count {count}"));
            }
            let mut result = Self {
                _library: library,
                device: devices[0],
                unload,
                voltage,
                clocks,
                thermal,
                usage,
                last_microvolts: None,
                last_error: None,
                last_metric_errors: Vec::new(),
            };
            // Reject a missing or incompatible private API at construction.
            // A temporarily zero voltage may recover on subsequent readings.
            result.query()?;
            Ok(result)
        }
    }

    fn query(&mut self) -> Result<Option<u32>, String> {
        let mut value = VoltageStatus { version: VOLTAGE_VERSION, ..Default::default() };
        let rc = unsafe { (self.voltage)(self.device, &mut value) };
        if rc != 0 { return Err(format!("NVAPI live voltage getter returned {rc}")); }
        if value.version != VOLTAGE_VERSION {
            return Err(format!("NVAPI voltage layout version mismatch: 0x{:08X}", value.version));
        }
        // Do not convert a default zero, sentinel, or implausible sensor value
        // into an apparently valid live GPU voltage.
        Ok((200_000..=2_000_000).contains(&value.voltage_uv).then_some(value.voltage_uv))
    }

    pub fn read(&mut self, sample: &mut crate::Sample) {
        sample.gpu_voltage = None;
        self.last_metric_errors.clear();
        match self.query() {
            Ok(value) => {
                self.last_microvolts = value;
                self.last_error = None;
                sample.gpu_voltage = value.map(|uv| uv as f64 / 1000.0);
            }
            Err(error) => {
                self.last_microvolts = None;
                self.last_error = Some(error);
            }
        }
        // Keep a fresh NVML reading when an optional NVAPI query is unsupported
        // or fails. Only successful, present, valid NVAPI fields override it.
        if let Some(function) = self.clocks {
            let mut data = Clocks { version: CLOCKS_VERSION, clock_type: 0, ..Default::default() };
            let rc = unsafe { function(self.device, &mut data) };
            if rc == 0 && data.version == CLOCKS_VERSION {
                for (index, destination) in [(0, &mut sample.gpu_freq), (4, &mut sample.gpu_memory_freq)] {
                    let domain = data.domain[index];
                    if domain.present & 1 != 0 && (1_000..=20_000_000).contains(&domain.frequency_khz) {
                        *destination = Some(domain.frequency_khz as f64 / 1000.0);
                    }
                }
            } else { self.last_metric_errors.push(format!("clocks status {rc}, version 0x{:08X}", data.version)); }
        }
        if let Some(function) = self.thermal {
            let mut data = Thermal { version: THERMAL_VERSION, ..Default::default() };
            let rc = unsafe { function(self.device, 15, &mut data) }; // NVAPI_THERMAL_TARGET_ALL
            if rc == 0 && data.version == THERMAL_VERSION && data.count <= 3 {
                // Select the GPU core sensor, not board ambient or memory.
                if let Some(sensor) = data.sensor.iter().take(data.count as usize)
                    .find(|sensor| sensor.target == 1 && sensor.controller != 0 && sensor.current <= 150) {
                    sample.gpu_temp = Some(sensor.current as f64);
                }
            } else { self.last_metric_errors.push(format!("thermal status {rc}, version 0x{:08X}, count {}", data.version, data.count)); }
        }
        if let Some(function) = self.usage {
            let mut data = Usage { version: USAGE_VERSION, ..Default::default() };
            let rc = unsafe { function(self.device, &mut data) };
            if rc == 0 && data.version == USAGE_VERSION {
                let gpu = data.domain[0];
                if gpu.present & 1 != 0 && gpu.percentage <= 100 { sample.gpu_usage = Some(gpu.percentage as f64); }
            } else { self.last_metric_errors.push(format!("utilization status {rc}, version 0x{:08X}", data.version)); }
        }
    }

    pub fn diagnostics(&self) -> String {
        let voltage = self.last_microvolts.map(|uv| format!("{} microvolts / {:.3} mV", uv, uv as f64 / 1000.0))
            .unwrap_or_else(|| "unavailable in the current GPU state".to_owned());
        format!("NVIDIA NVAPI live voltage getter 0x{GET_VOLTAGE:08X}, version 0x{VOLTAGE_VERSION:08X}: {}; error: {}\nNVAPI read APIs also found in ASUS GPU library: clocks 0x{GET_CLOCKS:08X} available={}, thermal 0x{GET_THERMAL:08X} available={}, utilization 0x{GET_USAGE:08X} available={}; read errors: {}",
            voltage, self.last_error.as_deref().unwrap_or("none"), self.clocks.is_some(), self.thermal.is_some(), self.usage.is_some(),
            if self.last_metric_errors.is_empty() { "none".to_owned() } else { self.last_metric_errors.join("; ") })
    }
}

unsafe fn interface<T: Copy>(query: QueryFn, id: u32) -> Result<T, String> {
    let address = unsafe { query(id) };
    if address.is_null() { return Err(format!("NVIDIA driver lacks optional NVAPI interface 0x{id:08X}")); }
    Ok(unsafe { std::mem::transmute_copy(&address) })
}

impl Drop for Nvapi {
    fn drop(&mut self) { unsafe { (self.unload)(); } }
}
