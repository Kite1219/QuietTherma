# QuietTherma

Private source repository and restore backup for my lightweight native Rust monitor, developed for my ASUS laptop with NVIDIA graphics. Hardware sensor compatibility with other laptops is not guaranteed.

## Download and restore

Download [QuietTherma-backup-2026-12-23.zip](QuietTherma-backup-2026-12-23.zip), choose **Extract All**, and open `QuietTherma.exe` inside the extracted folder. Keep the whole folder together: FPS monitoring uses the included `helpers/PresentMon.exe`.

The ZIP includes the ready-to-run executable, source, licenses, and saved settings. After resetting Windows, install the ASUS System Control Interface and NVIDIA drivers for the laptop, accept the app's administrator prompt, and re-enable **General → Start with Windows** if wanted. The Windows startup task is not restored by extracting the ZIP.

## Source layout

- `src/`: Rust source, directly tracked so future updates show code differences.
- `Cargo.toml` and `build.rs`: build configuration and embedded icon/administrator manifest.
- `assets/`: app icon and manifest.
- `helpers/`: bundled PresentMon FPS collector.
- `ThirdPartyLicenses/` and `LICENSE.txt`: license notices.
- `Evidence/`: implementation findings and original verification records.

Features include CPU/GPU readings, temperature history with hover readings, a transparent configurable CPU/GPU/FPS/RAM overlay, a customizable overlay hotkey, and a Processes tab with app groups and immediate right-click End task. Settings apply and save automatically. Process collection pauses when hidden.

## Build

With a Windows Rust toolchain and the matching linker installed, run:

```powershell
cargo build --release
```

Copy the `helpers` folder beside `target/release/quiettherma.exe` for FPS monitoring. No external Rust crates are required. Existing ASUS and NVIDIA drivers supply hardware readings; no ASUS proprietary executable or sensor driver is bundled.

Local preferences are stored in `settings.ini` beside the executable and ignored by Git. The dated restore ZIP preserves the preferences from that backup. See `SHA256SUMS.txt` for its checksum.

Future updates should commit changes to these source files and provide an updated ready-to-run ZIP. This repository does not automatically sync changes made on the laptop. The current restore snapshot is dated December 23, 2026.