//! Exact read-only CPU temperature transport traced in ASUS CPUControlLibrary.
//! Opens the existing ATKACPI device and sends only DSTS sensor read requests.
//! No DEVS setter, driver installation, fan change, or firmware write exists.

use std::ffi::c_void;
use std::ptr::null_mut;

type Handle = *mut c_void;
const DSTS: u32 = 0x5354_5344;
const READ_DSTS_IOCTL: u32 = 0x0022_240c;
const CPU_TEMPERATURE: u32 = 0x0012_0094;
const CPU_VOLTAGE: u32 = 0x0012_0079;
const PRESENT: u32 = 0x0001_0000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(path: *const u16, access: u32, share: u32, security: *mut c_void,
        creation: u32, flags: u32, template: Handle) -> Handle;
    fn DeviceIoControl(device: Handle, code: u32, input: *mut c_void, input_size: u32,
        output: *mut c_void, output_size: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
}

#[derive(Debug)]
struct ReadError { text: String, windows_code: Option<u32> }

pub struct Atk {
    handle: Handle,
    temperature_raw: Option<u32>,
    voltage_raw: Option<u32>,
    temperature_error: Option<String>,
    voltage_error: Option<String>,
    try_voltage: bool,
    valid_temperature: bool,
}

impl Atk {
    pub fn new() -> Result<Self, String> {
        let path: Vec<u16> = r"\\.\ATKACPI".encode_utf16().chain(Some(0)).collect();
        // ASUS opens this transport with READ|WRITE access. Every operation
        // below remains the single DSTS getter; no write/control method exists.
        let handle = unsafe { CreateFileW(path.as_ptr(), 0xc000_0000, 3, null_mut(), 3, 0, null_mut()) };
        if handle.is_null() || handle as isize == -1 {
            return Err(format!("ASUS ATKACPI device unavailable (Windows error {})", unsafe { GetLastError() }));
        }
        let mut result = Self {
            handle,
            temperature_raw: None,
            voltage_raw: None,
            temperature_error: None,
            voltage_error: None,
            try_voltage: true,
            valid_temperature: false,
        };
        let raw = result.query(CPU_TEMPERATURE).map_err(|error| error.text)?;
        if temperature(raw).is_none() { return Err("ASUS CPU temperature reading is unavailable".to_owned()); }
        result.temperature_raw = Some(raw);
        result.valid_temperature = true;
        Ok(result)
    }

    fn query(&self, device_id: u32) -> Result<u32, ReadError> {
        // Exact ASUS input: method selector, argument size, single device ID.
        let mut input = [DSTS, 4, device_id];
        let mut output = [0u32; 256];
        let mut returned = 0;
        let ok = unsafe { DeviceIoControl(self.handle, READ_DSTS_IOCTL,
            input.as_mut_ptr().cast(), 12, output.as_mut_ptr().cast(), 1024, &mut returned, null_mut()) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(ReadError { text: format!("ASUS DSTS 0x{device_id:08X} failed (Windows error {code})"), windows_code: Some(code) });
        }
        if returned < 4 || returned > 1024 {
            return Err(ReadError { text: format!("ASUS DSTS returned an invalid data length {returned}"), windows_code: None });
        }
        let raw = output[0];
        if raw == 0xffff_fffe || raw & PRESENT == 0 {
            return Err(ReadError { text: format!("ASUS DSTS sensor 0x{device_id:08X} is not present"), windows_code: None });
        }
        Ok(raw)
    }

    pub fn read(&mut self, sample: &mut crate::Sample) {
        // The sampling coordinator clears stale fields before provider reads.
        // Keep a fresh WMI fallback when this transport returns no valid value.
        self.temperature_raw = None;
        self.voltage_raw = None;
        self.valid_temperature = false;
        match self.query(CPU_TEMPERATURE) {
            Ok(raw) => {
                self.temperature_raw = Some(raw);
                let value = temperature(raw);
                self.valid_temperature = value.is_some();
                if value.is_some() { sample.cpu_temp = value; }
                self.temperature_error = if self.valid_temperature { None } else { Some("ASUS CPU temperature is outside the valid range".to_owned()) };
            }
            Err(error) => self.temperature_error = Some(error.text),
        }
        if self.try_voltage {
            match self.query(CPU_VOLTAGE) {
                Ok(raw) => {
                    self.voltage_raw = Some(raw);
                    let value = (raw & 0xffff) as f64;
                    let valid = (200.0..=2000.0).contains(&value);
                    if valid { sample.cpu_voltage = Some(value); }
                    self.voltage_error = if valid { None } else { Some("ASUS CPU voltage is outside the valid range".to_owned()) };
                }
                Err(error) => {
                    // Unsupported voltage is stable for this driver/device;
                    // avoid repeating an unsupported IOCTL every second.
                    if matches!(error.windows_code, Some(1 | 50)) { self.try_voltage = false; }
                    self.voltage_error = Some(error.text);
                }
            }
        }
    }

    pub fn has_temperature(&self) -> bool { self.valid_temperature }

    pub fn status(&self) -> String {
        if self.valid_temperature {
            if self.voltage_error.is_some() { "ASUS CPU temperature active · CPU voltage unavailable".to_owned() }
            else { "ASUS CPU temperature sensor active".to_owned() }
        }
        else { self.temperature_error.clone().unwrap_or_else(|| "ASUS CPU temperature unavailable".to_owned()) }
    }

    pub fn diagnostics(&self) -> String {
        format!("ASUS native ATKACPI DSTS reader; IOCTL 0x{READ_DSTS_IOCTL:08X}; no firmware write methods\nCPU temperature ID 0x{CPU_TEMPERATURE:08X}: raw={:?}, present={}, error={}\nCPU voltage ID 0x{CPU_VOLTAGE:08X}: raw={:?}, repeated query enabled={}, error={}",
            self.temperature_raw.map(|n| format!("0x{n:08X}")), self.valid_temperature,
            self.temperature_error.as_deref().unwrap_or("none"),
            self.voltage_raw.map(|n| format!("0x{n:08X}")), self.try_voltage,
            self.voltage_error.as_deref().unwrap_or("none"))
    }
}

fn temperature(raw: u32) -> Option<f64> {
    let value = (raw & 0xffff) as f64;
    (5.0..=125.0).contains(&value).then_some(value)
}

impl Drop for Atk {
    fn drop(&mut self) { unsafe { CloseHandle(self.handle); } }
}

