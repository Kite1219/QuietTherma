# QuietTherma — personal backup

Private backup of my lightweight native Rust monitor for my ASUS laptop. CPU temperature support depends on the ASUS System Control Interface driver; GPU sensors use NVIDIA drivers. Compatibility with other laptops is not guaranteed.

## Restore after resetting Windows

1. Sign in to this GitHub account and download `QuietTherma-backup-2026-11-03.zip` from this repository.
2. Right-click the downloaded ZIP and choose **Extract All**. Keep the entire extracted `QuietTherma` folder together.
3. Install the ASUS System Control Interface and NVIDIA graphics drivers for the laptop, if needed.
4. Open `QuietTherma.exe` and accept the administrator prompt.
5. To restore automatic startup, open **General** and enable **Start with Windows**. The old Windows startup task is not part of the ZIP.

The ZIP contains the executable, Rust source, app assets, bundled PresentMon FPS helper, third-party licenses, implementation evidence, and saved preferences (`settings.ini`). No Rust toolchain is needed to run it.

Features include CPU/GPU readings, a short history graph, transparent configurable overlay with CPU/GPU/FPS/RAM options, a customizable overlay hotkey, and a Processes tab with collapsible groups and right-click End task. Settings save automatically.

To rebuild, the source includes `Cargo.toml` and `build.rs`; use a Windows Rust toolchain and `cargo build --release`. Preserve the `helpers` folder beside the rebuilt executable for FPS monitoring.

Backup date: November 3, 2026. See `SHA256SUMS.txt` for the archive checksum. Future local changes are not backed up automatically.