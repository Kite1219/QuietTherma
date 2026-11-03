//! Read-only ASUS firmware telemetry using the already-installed WMI provider.
//! The CPU DSTS IDs and 0xffff result mask were traced in CPUControlLibrary.dll.
//! No DEVS setter, driver installation, fan control, or firmware write is used.

use crate::wmi::{Client, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const CPU_TEMPERATURE: u32 = 0x0012_0094;
const CPU_VOLTAGE: u32 = 0x0012_0079;

#[derive(Clone, Copy, Debug)]
enum Field { CpuTemperature, CpuVoltage, CpuFrequency, MemoryFrequency, GpuTemperature, GpuVoltage }

struct Sensor {
    id: u32,
    name: String,
    sensor_type: Option<f64>,
    field: Option<Field>,
    last_raw: Option<f64>,
}

pub struct AsusSensors {
    client: Client,
    atk_path: Option<String>,
    monitor_path: Option<String>,
    sensors: Vec<Sensor>,
    last_error: Option<String>,
    cpu_temperature_raw: Option<u32>,
    cpu_voltage_raw: Option<u32>,
    active_cpu: bool,
    read_requests: u8,
    voltage_supported: bool,
    voltage_retry: Option<Instant>,
    voltage_failure: Option<String>,
}

impl AsusSensors {
    pub fn new() -> Result<Self, String> {
        let client = Client::connect("ROOT\\WMI").map_err(sensor_error)?;
        let mut errors = Vec::new();
        let atk_path = match client.query("SELECT * FROM AsusAtkWmi_WMNB") {
            Ok(objects) => objects.first().map(|object| object.path()).filter(|path| !path.is_empty()),
            Err(error) => { errors.push(error); None }
        };
        let monitor_path = match client.query("SELECT * FROM AsusHWMonitorWMI") {
            Ok(objects) => objects.first().map(|object| object.path()).filter(|path| !path.is_empty()),
            Err(error) => { errors.push(error); None }
        };
        if atk_path.is_none() && monitor_path.is_none() {
            return Err(sensor_error(if errors.is_empty() {
                "No ASUS sensor provider instances found".to_owned()
            } else { errors.join("; ") }));
        }

        let mut sensors = Vec::new();
        if let Some(path) = &monitor_path {
            if let Ok(output) = client.method(path, "getTotalSensorID") {
                if let Value::Array(ids) = output.get("SensorIDArray") {
                    for raw_id in ids.into_iter().take(64) {
                        let Some(id) = id_number(&raw_id) else { continue };
                        let Ok(metadata) = client.method_u32(path, "getSensorLimitByID", "ID", id) else { continue };
                        if metadata.get("IsExist").number() == Some(0.0) { continue; }
                        let name = byte_text(metadata.get("SensorName"));
                        let field = identify(&name);
                        sensors.push(Sensor {
                            id,
                            name,
                            sensor_type: metadata.get("SensorTypeID").number(),
                            field,
                            last_raw: metadata.get("Value").number(),
                        });
                    }
                }
            }
        }
        Ok(Self {
            client, atk_path, monitor_path, sensors,
            last_error: None,
            cpu_temperature_raw: None,
            cpu_voltage_raw: None,
            active_cpu: false,
            read_requests: 0,
            voltage_supported: true,
            voltage_retry: None,
            voltage_failure: None,
        })
    }

    pub fn read(&mut self, sample: &mut crate::Sample) {
        // Native readers run first. WMI fills only missing values and never
        // repeats a firmware query for a field they already supplied.
        let needed_cpu = sample.cpu_temp.is_none();
        self.last_error = None;
        self.cpu_temperature_raw = None;
        self.cpu_voltage_raw = None;
        self.read_requests = 0;
        if let Some(path) = self.atk_path.as_deref() {
            if needed_cpu {
              self.read_requests |= 1;
              match dsts(&self.client, path, CPU_TEMPERATURE) {
                Ok(raw) => {
                    self.cpu_temperature_raw = Some(raw);
                    sample.cpu_temp = bounded((raw & 0xffff) as f64, 5.0, 125.0);
                }
                Err(error) => self.last_error = Some(error.text),
              }
            }
            if sample.cpu_voltage.is_none() && self.voltage_supported
                && self.voltage_retry.is_none_or(|retry| Instant::now() >= retry) {
              self.read_requests |= 2;
              match dsts(&self.client, path, CPU_VOLTAGE) {
                Ok(raw) => {
                    self.cpu_voltage_raw = Some(raw);
                    sample.cpu_voltage = bounded((raw & 0xffff) as f64, 200.0, 2000.0);
                    self.voltage_failure = if sample.cpu_voltage.is_none() {
                        Some("ASUS CPU voltage is outside the valid range".to_owned())
                    } else { None };
                    self.voltage_retry = self.voltage_failure.as_ref()
                        .map(|_| Instant::now() + Duration::from_secs(5));
                }
                Err(error) => {
                    // A firmware presence/sentinel response confirms this
                    // device lacks the sensor. Other failures may recover.
                    self.voltage_supported = !error.unavailable;
                    self.voltage_retry = Some(Instant::now() + Duration::from_secs(5));
                    self.voltage_failure = Some(error.text.clone());
                    self.last_error = Some(error.text);
                }
              }
            }
        }

        if self.sensors.iter().any(|sensor| sensor.field
            .is_some_and(|field| missing(field, &sensor.name, sample))) {
          if let Some(path) = &self.monitor_path {
            self.read_requests |= 4;
            match self.client.method(path, "getTotalSensorValues") {
                Ok(output) => {
                    let mut values = BTreeMap::new();
                    if let Value::Array(array) = output.get("SensorValuesArray") {
                        // Firmware schema explicitly defines [sensor ID, value] pairs.
                        for pair in array.chunks_exact(2).take(64) {
                            if let (Some(id), Some(value)) = (id_number(&pair[0]), pair[1].number()) {
                                if value.is_finite() { values.insert(id, value); }
                            }
                        }
                    }
                    for sensor in &mut self.sensors {
                        sensor.last_raw = values.get(&sensor.id).copied();
                        if let (Some(field), Some(raw)) = (sensor.field, sensor.last_raw) {
                            apply(field, &sensor.name, raw, sample);
                        }
                    }
                }
                Err(error) => {
                    for sensor in &mut self.sensors { sensor.last_raw = None; }
                    self.last_error = Some(error);
                }
            }
          }
        }
        self.active_cpu = needed_cpu && sample.cpu_temp.is_some();
    }

    pub fn status(&self) -> String {
        if self.active_cpu { return "ASUS CPU temperature sensor active".to_owned(); }
        if let Some(error) = &self.last_error { return sensor_error(error.clone()); }
        if self.read_requests == 0 { return "ASUS WMI fallback idle".to_owned(); }
        "ASUS provider present; CPU temperature not reported".to_owned()
    }

    pub fn diagnostics(&self) -> String {
        let mut lines = vec![self.status(), format!(
            "WMI requests this sample: CPU temperature={}, CPU voltage={}, mapped monitor values={}; voltage retry enabled={}, last voltage error={}",
            self.read_requests & 1 != 0, self.read_requests & 2 != 0, self.read_requests & 4 != 0,
            self.voltage_supported, self.voltage_failure.as_deref().unwrap_or("none")
        ), format!(
            "DSTS CPU temperature 0x{CPU_TEMPERATURE:08X}: {:?}; CPU voltage 0x{CPU_VOLTAGE:08X}: {:?}",
            self.cpu_temperature_raw, self.cpu_voltage_raw
        )];
        for sensor in &self.sensors {
            lines.push(format!("HWMonitor 0x{:08X}, name={:?}, type={:?}, last raw={:?}, mapped={:?}",
                sensor.id, sensor.name, sensor.sensor_type, sensor.last_raw, sensor.field));
        }
        lines.join("\n")
    }
}

#[derive(Debug)]
struct DstsError { text: String, unavailable: bool }
impl DstsError {
    fn transient(text: String) -> Self { Self { text, unavailable: false } }
}

fn dsts(client: &Client, path: &str, device: u32) -> Result<u32, DstsError> {
    let output = client.method_u32(path, "DSTS", "Device_ID", device).map_err(DstsError::transient)?;
    validate_dsts(output.get("device_status").number())
}

fn validate_dsts(value: Option<f64>) -> Result<u32, DstsError> {
    let value = value.ok_or_else(|| DstsError::transient("ASUS DSTS returned no value".to_owned()))?;
    if !value.is_finite() || value < 0.0 || value >= u32::MAX as f64 || value.fract() != 0.0 {
        return Err(DstsError::transient("ASUS DSTS returned an unsupported sensor value".to_owned()));
    }
    let raw = value as u32;
    // CPUControlLibrary's native Do_IOC_GetValue rejects 0xfffffffe and
    // requires firmware's DSTS presence bit before applying its 0xffff mask.
    if raw == 0xffff_fffe || raw & 0x0001_0000 == 0 || raw & 0xffff == 0xffff {
        return Err(DstsError { text: "ASUS sensor is not available on this device".to_owned(), unavailable: true });
    }
    Ok(raw)
}

fn id_number(value: &Value) -> Option<u32> {
    value.number().filter(|n| n.is_finite() && *n > 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0).map(|n| n as u32)
}

fn byte_text(value: Value) -> String {
    if let Value::Text(text) = value { return text.trim_end_matches('\0').trim().to_owned(); }
    let Value::Array(values) = value else { return String::new() };
    let bytes: Vec<u8> = values.iter().filter_map(|value| value.number())
        .filter(|n| *n >= 0.0 && *n <= 255.0 && n.fract() == 0.0).map(|n| n as u8).collect();
    // ACPI usually returns ASCII bytes; accept UTF-16LE only when evidenced by
    // repeated zero high bytes, without assuming an unverified name encoding.
    if bytes.len() >= 6 && bytes[1] == 0 && bytes[3] == 0 && bytes[5] == 0 {
        let utf16: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|n| *n != 0).collect();
        return String::from_utf16_lossy(&utf16).trim().to_owned();
    }
    let bytes = bytes.split(|byte| *byte == 0).next().unwrap_or(&[]);
    String::from_utf8_lossy(bytes).trim().to_owned()
}

fn identify(name: &str) -> Option<Field> {
    let name = name.to_ascii_lowercase();
    if name.contains("cpu") {
        if name.contains("temp") { Some(Field::CpuTemperature) }
        else if name.contains("volt") || name.contains("vcore") { Some(Field::CpuVoltage) }
        else if name.contains("frequency") || name.contains("clock") { Some(Field::CpuFrequency) }
        else { None }
    } else if name.contains("gpu") {
        if name.contains("temp") { Some(Field::GpuTemperature) }
        else if name.contains("volt") || name.contains("vcore") { Some(Field::GpuVoltage) }
        else { None }
    } else if (name.contains("dram") || name.contains("memory") || name.contains("ddr"))
        && (name.contains("frequency") || name.contains("clock")) {
        Some(Field::MemoryFrequency)
    } else { None }
}

fn missing(field: Field, name: &str, sample: &crate::Sample) -> bool {
    match field {
        Field::CpuTemperature => sample.cpu_temp.is_none(),
        Field::CpuVoltage => sample.cpu_voltage.is_none(),
        Field::CpuFrequency => sample.cpu_freq.is_none(),
        Field::MemoryFrequency => {
            let lower = name.to_ascii_lowercase();
            sample.memory_freq.is_none() && (lower.contains("mt/s") || lower.contains("mts"))
        }
        Field::GpuTemperature => sample.gpu_temp.is_none(),
        Field::GpuVoltage => sample.gpu_voltage.is_none(),
    }
}

fn apply(field: Field, name: &str, raw: f64, sample: &mut crate::Sample) {
    let lower = name.to_ascii_lowercase();
    match field {
        // Unspecified scaling is accepted only for a plausible direct reading.
        // Large raw values are never guessed to be millidegrees or microvolts.
        Field::CpuTemperature if sample.cpu_temp.is_none() => sample.cpu_temp = bounded(raw, 5.0, 125.0),
        Field::CpuVoltage if sample.cpu_voltage.is_none() => sample.cpu_voltage = bounded(raw, 200.0, 2000.0),
        Field::CpuFrequency if sample.cpu_freq.is_none() => sample.cpu_freq = bounded(raw, 100.0, 8000.0),
        // A DRAM clock in MHz is not relabeled as its transfer rate in MT/s.
        Field::MemoryFrequency if sample.memory_freq.is_none() && (lower.contains("mt/s") || lower.contains("mts")) =>
            sample.memory_freq = bounded(raw, 100.0, 15000.0),
        Field::GpuTemperature if sample.gpu_temp.is_none() => sample.gpu_temp = bounded(raw, 5.0, 125.0),
        Field::GpuVoltage if sample.gpu_voltage.is_none() => sample.gpu_voltage = bounded(raw, 200.0, 2000.0),
        _ => {},
    }
}

fn bounded(value: f64, minimum: f64, maximum: f64) -> Option<f64> {
    (value.is_finite() && value >= minimum && value <= maximum).then_some(value)
}

fn sensor_error(error: String) -> String {
    if error.contains("80041003") || error.contains("80070005") || error.to_ascii_lowercase().contains("access denied") {
        "ASUS CPU sensors require Run as administrator (WMI access denied)".to_owned()
    } else { format!("ASUS CPU sensors unavailable: {error}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_requests_only_missing_usable_fields() {
        let sample = crate::Sample {
            cpu_temp: Some(60.0), cpu_voltage: Some(1100.0), cpu_freq: Some(2400.0),
            gpu_temp: Some(50.0), gpu_voltage: Some(620.0), ..Default::default()
        };
        for field in [Field::CpuTemperature, Field::CpuVoltage, Field::CpuFrequency,
            Field::GpuTemperature, Field::GpuVoltage] {
            assert!(!missing(field, "", &sample));
        }
        // A raw memory clock in MHz cannot supply the MT/s display field.
        assert!(!missing(Field::MemoryFrequency, "Memory clock MHz", &sample));
        assert!(missing(Field::MemoryFrequency, "Memory frequency MT/s", &sample));
        assert!(missing(Field::CpuTemperature, "CPU temperature", &crate::Sample::default()));
        assert!(identify("CPU fan").is_none());
        assert!(identify("Battery").is_none());
    }

    #[test]
    fn fallback_keeps_native_readings_and_fills_gaps() {
        let mut sample = crate::Sample {
            cpu_temp: Some(60.0), gpu_temp: Some(50.0), gpu_voltage: Some(620.0),
            ..Default::default()
        };
        apply(Field::CpuTemperature, "CPU temperature", 90.0, &mut sample);
        apply(Field::GpuTemperature, "GPU temperature", 80.0, &mut sample);
        apply(Field::GpuVoltage, "GPU voltage", 900.0, &mut sample);
        apply(Field::CpuVoltage, "CPU voltage", 1100.0, &mut sample);
        apply(Field::MemoryFrequency, "Memory clock MHz", 1600.0, &mut sample);
        assert_eq!(sample.cpu_temp, Some(60.0));
        assert_eq!(sample.gpu_temp, Some(50.0));
        assert_eq!(sample.gpu_voltage, Some(620.0));
        assert_eq!(sample.cpu_voltage, Some(1100.0));
        assert!(sample.memory_freq.is_none());
        apply(Field::MemoryFrequency, "Memory frequency MT/s", 3200.0, &mut sample);
        assert_eq!(sample.memory_freq, Some(3200.0));
    }

    #[test]
    fn only_explicit_firmware_absence_disables_voltage_retry() {
        assert_eq!(validate_dsts(Some(0x0001_003cu32 as f64)).unwrap(), 0x0001_003c);
        for raw in [0u32, 0xffff_fffe, 0x0001_ffff] {
            assert!(validate_dsts(Some(raw as f64)).unwrap_err().unavailable);
        }
        for value in [None, Some(f64::NAN), Some(-1.0), Some(123.5)] {
            assert!(!validate_dsts(value).unwrap_err().unavailable);
        }
        assert!(!DstsError::transient("WMI 0x80041001".to_owned()).unavailable);
    }
}

