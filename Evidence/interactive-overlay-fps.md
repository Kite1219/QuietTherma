# Interactive overlay and FPS inspection

The installed MSI Afterburner binary (SHA-256
`8b010fa27d654c672ba3fce685211cb5c27cb78dcb9cfbf152961ac56741e2f8`)
contains `RTSSSharedMemoryV2` at file offset `0x7c288` / VA `0x47d088`.
Executable references, including VA `0x410664`, push that string and call
`KERNEL32!OpenFileMappingA` through IAT `0x477140`, followed by
`MapViewOfFile` through `0x477164`. Exact instruction bytes and import names
are recorded in [msi-framerate-binary.json](msi-framerate-binary.json).
This directly establishes MSI's connection to RTSS's shared data; it is
targeted inspection, not exhaustive decompilation.

RTSS's installed `SDK\Include\RTSSSharedMemory.h` documents per-application
`dwFrames`, `dwTime0`, `dwTime1`, and `dwFrameTime`, with formulas
`1000 * frames / elapsed_ms` and `1000000 / frame_time_us`.
The installed DesktopOverlayHost source implements dragging using
`SetCapture`, mouse offsets, `ClientToScreen`, `SetWindowPos`, and
`ReleaseCapture`. QuietTherma uses the same Windows input mechanism for its
preview and saves normalized coordinates so the overlay moves on the chosen
display. Sliders and checkboxes are native Rust/Win32 controls; the custom
palette uses Windows' `ChooseColorW` dialog.

The independent FPS implementation uses the installed RTSS distribution's
MIT-licensed PresentMon 1.10.0 console, copied as `helpers\PresentMon.exe`
(388096 bytes). QuietTherma itself remains Rust and requires no RTSS/MSI
process, service, injected graphics hook, or newly installed driver.
PresentMon observes Windows ETW frame events. QuietTherma targets the
foreground application, selects its busiest swap chain, and computes FPS
from average `msBetweenPresents` over the latest second. Readings expire
after two seconds without new frames. CSV parsing respects quoted fields.
The helper is hidden and starts only when overlay + FPS are enabled; only
QuietTherma's named trace session is stopped on target changes and exit.

Windows denied trace creation during the normal-user probe on this PC.
Independent FPS therefore requires running QuietTherma as administrator
here, as chosen by the user. CPU/GPU monitoring and the desktop overlay
continue to work normally without elevation. See the
[PresentMon access requirements](https://github.com/GameTechDev/PresentMon/blob/v1.10.0/README.md#user-access-denied).
The helper's full license is included in `ThirdPartyLicenses\PresentMon.txt`.

Validation: mouse-driven size changes, palette selection/custom picker,
CPU/GPU/FPS visibility, dragging the preview to move the actual overlay,
automatic saving, restoring positions, and collector exit passed. An
administrator diagnostic captured 172 real frame intervals over three
seconds with exit code 0 and no collector errors; see
[fps-runtime.json](fps-runtime.json). This diagnostic validates frame-event
collection on this PC; it is not a benchmark of a particular game.
