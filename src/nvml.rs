//! Read-only NVIDIA telemetry from the GPU driver's existing System32 NVML DLL.
//! No CLI processes, third-party sensor driver, or additional package is required.

use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;

type Device = *mut c_void;
type Library = *mut c_void;
type InitFn = unsafe extern "C" fn() -> u32;
type ShutdownFn = unsafe extern "C" fn() -> u32;
type HandleFn = unsafe extern "C" fn(u32, *mut Device) -> u32;
type NameFn = unsafe extern "C" fn(Device, *mut c_char, u32) -> u32;
type TemperatureFn = unsafe extern "C" fn(Device, u32, *mut u32) -> u32;
type ClockFn = unsafe extern "C" fn(Device, u32, *mut u32) -> u32;
type UtilizationFn = unsafe extern "C" fn(Device, *mut Utilization) -> u32;
type LimitsFn = unsafe extern "C" fn(Device, *mut u32, *mut u32) -> u32;
type ErrorFn = unsafe extern "C" fn(u32) -> *const c_char;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: *mut c_void, flags: u32) -> Library;
    fn GetProcAddress(module: Library, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: Library) -> i32;
    fn GetLastError() -> u32;
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

struct LoadedLibrary(Library);

impl Drop for LoadedLibrary {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}

impl LoadedLibrary {
    unsafe fn symbol<T: Copy>(&self, name: &[u8]) -> Result<T, String> {
        let address = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) };
        if address.is_null() {
            return Err(format!(
                "NVIDIA driver does not export {}",
                String::from_utf8_lossy(&name[..name.len().saturating_sub(1)])
            ));
        }
        // Each caller supplies the exact public NVML ABI for its named symbol.
        Ok(unsafe { std::mem::transmute_copy(&address) })
    }
}

pub struct Nvml {
    _library: LoadedLibrary,
    device: Device,
    shutdown: ShutdownFn,
    temperature: TemperatureFn,
    clocks: ClockFn,
    utilization: UtilizationFn,
    error_string: ErrorFn,
    name: String,
    max_tgp: Option<f64>,
    max_tgp_error: Option<u32>,
    last_error: Option<u32>,
}

// NVML documents that its API is thread-safe. Ownership of the initialized
// library and device may therefore be moved to the monitor's sampling thread.
unsafe impl Send for Nvml {}

impl Nvml {
    pub fn new() -> Result<Self, String> {
        let path: Vec<u16> = "nvml.dll\0".encode_utf16().collect();
        // LOAD_LIBRARY_SEARCH_SYSTEM32 excludes the app directory and PATH.
        let library = unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), 0x800) };
        if library.is_null() {
            return Err(format!(
                "NVIDIA NVML driver library unavailable (Windows error {})",
                unsafe { GetLastError() }
            ));
        }
        let library = LoadedLibrary(library);
        unsafe {
            let init: InitFn = library.symbol(b"nvmlInit_v2\0")?;
            let shutdown: ShutdownFn = library.symbol(b"nvmlShutdown\0")?;
            let handle: HandleFn = library.symbol(b"nvmlDeviceGetHandleByIndex_v2\0")?;
            let name_fn: NameFn = library.symbol(b"nvmlDeviceGetName\0")?;
            let temperature: TemperatureFn = library.symbol(b"nvmlDeviceGetTemperature\0")?;
            let clocks: ClockFn = library.symbol(b"nvmlDeviceGetClockInfo\0")?;
            let utilization: UtilizationFn = library.symbol(b"nvmlDeviceGetUtilizationRates\0")?;
            let limits: LimitsFn = library.symbol(b"nvmlDeviceGetPowerManagementLimitConstraints\0")?;
            let error_string: ErrorFn = library.symbol(b"nvmlErrorString\0")?;
            let rc = init();
            if rc != 0 {
                return Err(format!("NVML initialization: {}", describe(error_string, rc)));
            }
            let mut device = null_mut();
            let rc = handle(0, &mut device);
            if rc != 0 {
                shutdown();
                return Err(format!("NVIDIA GPU unavailable: {}", describe(error_string, rc)));
            }
            let mut buffer = [0 as c_char; 128];
            let name_rc = name_fn(device, buffer.as_mut_ptr(), buffer.len() as u32);
            let name = if name_rc == 0 {
                CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned()
            } else {
                "NVIDIA GPU".to_owned()
            };
            let mut minimum = 0;
            let mut maximum = 0;
            let limit_rc = limits(device, &mut minimum, &mut maximum);
            // NVML uses milliwatts; the maximum supported constraint is the
            // screenshot's Max TGP, distinct from an enforced dynamic limit.
            let max_tgp = (limit_rc == 0).then_some(maximum as f64 / 1000.0);
            Ok(Self {
                _library: library,
                device,
                shutdown,
                temperature,
                clocks,
                utilization,
                error_string,
                name,
                max_tgp,
                max_tgp_error: (limit_rc != 0).then_some(limit_rc),
                last_error: None,
            })
        }
    }

    pub fn metadata(&self)->(String,Option<f64>){(self.name.clone(),self.max_tgp)}

    pub fn read(&mut self, sample: &mut crate::Sample) {
        sample.gpu_name.clone_from(&self.name);
        sample.gpu_max_tgp = self.max_tgp;
        // Failed queries remain unavailable instead of showing cached readings.
        sample.gpu_temp = None;
        sample.gpu_freq = None;
        sample.gpu_memory_freq = None;
        sample.gpu_usage = None;
        self.last_error = None;
        unsafe {
            let mut value = 0;
            let rc = (self.temperature)(self.device, 0, &mut value); // NVML_TEMPERATURE_GPU
            if rc == 0 { sample.gpu_temp = Some(value as f64); }
            else { self.last_error = Some(rc); }
            let rc = (self.clocks)(self.device, 0, &mut value); // NVML_CLOCK_GRAPHICS
            if rc == 0 { sample.gpu_freq = Some(value as f64); }
            else { self.last_error = Some(rc); }
            let rc = (self.clocks)(self.device, 2, &mut value); // NVML_CLOCK_MEM
            if rc == 0 { sample.gpu_memory_freq = Some(value as f64); }
            else { self.last_error = Some(rc); }
            let mut utilization = Utilization::default();
            let rc = (self.utilization)(self.device, &mut utilization);
            if rc == 0 { sample.gpu_usage = Some(utilization.gpu as f64); }
            else { self.last_error = Some(rc); }
        }
    }

    pub fn diagnostics(&self) -> String {
        let maximum = self.max_tgp.map(|n| format!("{n:.0} W")).unwrap_or_else(|| {
            self.max_tgp_error.map(|rc| unsafe { describe(self.error_string, rc) })
                .unwrap_or_else(|| "unavailable".to_owned())
        });
        let error = self.last_error.map(|rc| unsafe { describe(self.error_string, rc) })
            .unwrap_or_else(|| "none".to_owned());
        format!("NVIDIA NVML: {}; maximum supported TGP: {}; last read error: {}", self.name, maximum, error)
    }
}

unsafe fn describe(function: ErrorFn, code: u32) -> String {
    let pointer = unsafe { function(code) };
    if pointer.is_null() { return format!("error {code}"); }
    format!("{} ({code})", unsafe { CStr::from_ptr(pointer) }.to_string_lossy())
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe { (self.shutdown)() };
        // LoadedLibrary unloads only after all function-pointer use has ended.
    }
}
