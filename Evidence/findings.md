# Local ASUS CPU/GPU telemetry evidence

Investigated on 2026-10-13 by static analysis only. No ASUS application, DLL entry point, driver control routine, or tuning command was executed. Installed REA 6.4.0, Ghidra 12.1.4, and ILSpy were reused.

## What the requested ArmouryDevice folder contains

`C:\Program Files (x86)\ASUS\ArmouryDevice\resources\app.asar` is an Electron backend/peripheral framework, with native `ac_node_addon.node` and `dll\ArmourySDK.dll`. Its shipped source map exposes the authored `AC_Backend_Framework` sources. It is not a complete copy of the screenshot's CPU/GPU System Usage page.

The actual CPU/GPU sensor libraries found locally are under `C:\Program Files\ASUS\Armoury Crate Service\SystemDevicePlugin`. The native system plugin imports `CPUControlLibrary.dll` and `GPUControlLibrary.dll`: ASCII file offsets `0x1860c` and `0x183aa`, respectively, in `ArmouryCrate.SystemDevicePlugin.dll`.

## Concrete CPU read paths

`CPUControlLibrary.dll` is a mixed C++/CLI PE. Its SHA-256 is `b09f74780daf81e8ccdff8184dd0e53e1fc683520003a24273957faa039758ba`. REA successfully parsed its metadata and CIL without loading it; curated REA member summary is `rea-cpu-methods.json`. ILSpy supplied readable reconstruction; selected exact excerpts with original generated line numbers are in `cpu-code-excerpts.txt`.

| Screenshot field | Observed ASUS implementation | Evidence |
| --- | --- | --- |
| CPU temperature | Device type 0 maps to read ID `1179796`, hexadecimal `0x00120094`; `GetTemperature` calls internal `armoury_crate::service::Do_IOC_GetValue(id, &value, 65535)`; callback copies value unchanged | Decompiled lines 1261ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“1270, 1376ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“1420, 2730ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“2733; REA token `0x06000018`, RVA `0x3934`, file offset `0x2d34`, 166 CIL bytes |
| CPU voltage | Device type 0 maps to read ID `1179769`, hexadecimal `0x00120079`; same getter and mask `0xffff`; callback copies value unchanged | Decompiled lines 1434ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“1443, 1531ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“1574, 2689ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“2692; REA token `0x0600001b`, RVA `0x3a34`, file offset `0x2e34`, 166 CIL bytes |
| CPU frequency | Windows PDH `\Processor Information(_Total)\% Processor Performance`; computes `round(baseClockSpeed * performance / 100)`; base comes from WMI `MaxClockSpeed` on `Win32_Processor` | Decompiled AMD refresh line 3683, Intel refresh line 6905; UTF-16 raw strings at `0x1a6f0` and `0x1a690` |
| CPU usage | PDH `\Processor Information(_Total)\% Processor Utility`, formatted as double then converted to integer; values above 100 are clamped to 100 | Decompiled lines 3665, 3690ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“3702 and 6886, 6912ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“6924; UTF-16 raw string at `0x1a760` |
| CPU memory frequency | WMI query `SELECT ConfiguredClockSpeed FROM Win32_PhysicalMemory` | UTF-16 raw string at file offset `0x1a460`; configured memory data rate can be presented as MT/s as in screenshot |

Both AMD and Intel refresh functions call the same temperature and voltage helpers (decompiled lines 3705/3716 and 6927/6938). Temperature and voltage failures become zero internally; a new monitoring app should show unavailable instead of presenting zero as a valid sensor measurement. The reconstructed callback itself does not rescale temperature or voltage. UI Ãƒâ€šÃ‚Â°C/mV units come from the supplied screenshot; a live read must still be validated against supported device data.

A fallback WMI `SELECT CurrentClockSpeed FROM Win32_Processor` exists as a UTF-16 string at `0x1a9b0`. The mixed assembly's `Do_IOC_GetValue` method is native/internal. It is not an exported stable C function, so this investigation does not establish an unprivileged public sensor API or authorize calling private tuning methods.

## Concrete GPU provider evidence

`GPUControlLibrary.dll` SHA-256: `98770675917bcbc9fc236db526f194ea38b40402736cd29c4f53122ef03b5078`.

REA/Ghidra successfully imported an immutable copy and statically found 1,025 procedures and 798 strings. See `gpu-rea-inspect.json`. The library supports vendor-specific backends:

- NVIDIA: ASCII `nvapi_QueryInterface` at `0x33fd8`, `nvapi_Direct_GetMethod` at `0x33fc0`, UTF-16 `nvapi64.dll` at `0x34020`.
- AMD: ASCII `ADL2_OverdriveN_Temperature_Get` at `0x355b8`; UTF-16 `ADLX.GetSystemServices::GetGPUs: %d` at `0x35f20`.
- Intel: ASCII `ctlEnumTemperatureSensors` at `0x35310`, `ctlTemperatureGetState` at `0x35350`, `ctlFrequencyGetState` at `0x34f30`, and matching imported/exported identifiers elsewhere in the same DLL.
- NVIDIA maximum-information log: UTF-16 `NvidiaDisplayAdapterDevice::GetGPUMaximumInformation` at `0x37540`, then `%s, ProcessorFrequency: %d, MemoryFrequency: %d, Voltage: %d` at `0x375b0`.

Strings establish backend availability. The following focused native call-flow analysis establishes the NVIDIA current telemetry getter precisely. Maximum TGP must not be inferred from a static base P-state or current power draw.

## Concrete framework transport

The shipped `baseSDK.ts` source-map content is excerpted in `sdk-code-excerpts.txt`. Its original authored path is `D:/Workspace/ArmouryCrate/AC_Backend_Framework/src/base/baseSDK.ts`. Line 16 chooses `dll/ArmourySDK.dll`. Lines 38ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“42 decode the input's `content` and form a UTF-16LE buffer. Line 88 awaits `foreignLib.Post_EntrypointReturn(xmlContent)`. Line 127 binds the native library through `new addon.Library(foreignSDKPath)`. Line 145 calls the SDK's `startService(0)` when the vendor framework initializes.

The original native `ArmourySDK.dll` contains `Post_EntrypointReturn` at ASCII file offset `0x4a32e` and `Post_Entrypoint` at `0x4a31e`. Its configuration enumerates peripheral SDKs (keyboard/mouse/audio/sensor box/VGA/etc.). This is a concrete framework boundary, not proof of the CPU/GPU page's polling interval or message schema.

## Provenance and limitations

- The research workspace's `asar-index.json` records original ASAR paths, raw offsets, byte sizes, and SHA-256 values; this compact delivery retains the relevant source entry hashes in `provenance.json`. The root archive hash is `36cba23b4640831390f8d1548764d7af42267b03c1a829d0e17ffb84543ec444`.
- The SDK authored source-map bytes are embedded at ASAR offset `6650627` (`.webpack/main/sdk.js.map`); the main source map is at `1851748`.
- Byte offsets in this report were verified against the original files; `gpu-api-selectors.json` additionally authenticates the NVIDIA selector immediates.
- REA's initial full-ASAR analysis noticed that declared integrity for unpacked `ac_node_addon.node` differs from observed bytes. Declared `f1008e68d6ea506cafa2e0651e18579034afffcc84e27d51c20d809d93749950`; observed `87254c5b43d7658ef6af28360de12281c5683ce4e345c38259a1d6b70bdfafef`. This can happen when signing modifies an unpacked DLL after archive generation; it is a recorded contradiction, not proof of tampering. See `rea-initial-diagnostics.json`.
- REA's isolated JavaScript parser initially encountered sandbox temp-file EPERM. Static parsing of extracted copies succeeded outside that sandbox, with evidence ID `ev_e92d9e60fa4d4a993d596f11e757bd441cb660aa6efd8faa2ea70a834656d86e`. Six JavaScript files were parsed, 513,007 AST nodes visited, and no parse failures were reported. This output does not establish a complete UIÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢CPU sensor graph; the authored source-map excerpts establish the framework boundary more clearly.
- UI polling cadence, a complete System Usage UI transport schema, and exact maximum TGP backend callback remain unverified by this static inspection. No claim of identical complete implementation should be made for those parts.

## Additional shipped-bundle authentication

The actual minified `.webpack/main/sdk.js` contains `y.Post_EntrypointReturn(s)` at byte offset `251024` within that file, absolute ASAR offset `6528290`. Its UTF-16LE input buffer construction occurs at ASAR offset `6527442`; the ArmourySDK path string is at `6527118`; `y.startService(0)` is at `6529389`. See `bundle-boundaries.json`. These observations directly corroborate the authored source-map reconstruction.

## Native CPU transport confirmation

`native-cpu-getter.txt` statically reconstructs native function address `0x180017180` (RVA `0x17180`) authenticated by REA metadata. Its argument recovery is incomplete in Ghidra's no-analysis mode, but the independent CIL signature gives `(uint deviceId, uint* result, uint mask)`. The native getter calls `0x180017660` with selector `0x53545344` (ASCII `DSTS`) and the device ID. It rejects raw value `0xfffffffe` and requires presence bit `0x10000` before returning `raw & mask`. The traced CPU calls use mask `0xffff`. The DLL also contains UTF-16 `\\.\ATKACPI` at raw file offset `0x1dab8`, and imports `DeviceIoControl` at `0x4f0a8`. These are native driver transport observations, not proof of current-user access rights.

## NVIDIA current telemetry function (exact call flow)

`native-gpu-current.txt` contains static Ghidra reconstruction tied to the original DLL SHA-256. Function `0x180022330` is a current-information getter: it clears its output, tests GPU presence, then calls the following wrappers.

| Current output | Caller / wrapper | NVIDIA query-interface selector | Format / conversion |
| --- | --- | --- | --- |
| Graphics and memory clocks | `0x180022330` / `0x1800028d0` | `0xdcb616c3` | Version `0x30108`; current-clock flags are cleared; frequencies divided by shared `1000.0` constant before rounding |
| Temperature | `0x180022330` / `0x180002300` | `0xe3640a56` | Version `0x20044`; thermal target GPU selected; temperature copied to output offset `0x18` |
| Usage | `0x180022330` / `0x180002230` | `0x60ded2ed` | Version `0x10048`; presence flag checked; graphics-domain percentage copied to output offset `0x14` |
| Current voltage | `0x180022330` / `0x180001fc0` | `0x465f9bcf` | Version `0x1004c` (76 bytes, version 1); unsigned field at structure offset `0x28` divided by `1000`, then stored at current-info output offset `0x10` |

The voltage division appears as multiplication by `0x10624dd3`, high 32-bit extraction, then shift-right 6, which is the compiler's unsigned integer division by 1000. The selector bytes are independently recorded at original file offsets `0x1407`, `0x143e`, `0x1463` (RVAs `0x2007`, `0x203e`, `0x2063`). On read failure, the ASUS getter tries another voltage API through wrapper `0x180001ef0`; this fallback was not separately reconstructed. The project's successful current-voltage read via the same selector is therefore directly supported by this static ASUS path.

Current-info output offset `0x20` calls an opaque callback associated with the device object at offset `0x50`, then divides its returned integer by `1000.0`. Its exact target and semantic mapping were not recovered here. The project uses NVIDIA NVML's maximum power-management constraint, independently validated as 120 W on this machine, to display Max TGP. That is a validated project implementation; identical ASUS callback semantics remain unproven.

## Exact CPU ATKACPI request layout

Additional focused native callees are preserved in `native-cpu-driver.txt`. At `0x180017460`, initialization opens `\\.\ATKACPI` with `CreateFileW(path, 0xc0000000, 3, NULL, 3, 0, NULL)` (GENERIC_READ|GENERIC_WRITE, shared read/write, OPEN_EXISTING). The symbolic string pointer `0x18001eeb8` maps to the UTF-16 source bytes at file offset `0x1dab8`.

At `0x180017660`, the library builds a native little-endian input buffer of DWORDs: `[0x53545344, 4, deviceId]`. It sends 12 input bytes via `DeviceIoControl(handle, 0x22240c, input, 12, output, 1024, &returnedBytes, NULL)`. The getter consumes the first output DWORD and applies the previously documented presence-bit validation and `0xffff` mask. This establishes the exact native CPU temperature/voltage read operation; it does not establish whether the installed driver's access-control policy permits this chat's current Windows token to open it. The app can reuse this read request with an existing installed driver and present unavailable when access is denied. No driver installation or tuning command is needed for this read path.
