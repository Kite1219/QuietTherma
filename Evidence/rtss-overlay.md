# RivaTuner desktop overlay: inspection and implementation

Inspected locally on 2026-10-13. No RivaTuner file was modified or bundled.

**Installed binary:** `D:\RivaTuner Statistics Server\DesktopOverlayHost64.exe`.
SHA-256: `0ba9dc1c4a71e9f779060aeb5e27b2d6ebd19cfb6a8978ca807094be9661d5e3`.
The PE import table and executable instructions were inspected directly. At VA
`0x1400047c2`, `ff 15 a0 8a 00 00` calls the imported
`USER32!SetLayeredWindowAttributes` at IAT VA `0x14000d268`.
The preceding instructions load the alpha byte from object offset `0x140`,
the background/color key from `0x13c`, and the HWND from `0x40`.
They test `0x138` and set the flags to `2` or `3`: `LWA_ALPHA`, optionally
combined with `LWA_COLORKEY`. Exact instruction bytes are in
[rtss-binary.json](rtss-binary.json). This is targeted binary inspection, not
an exhaustive decompilation of RTSS or its graphics hooks.

**Source shipped with this installation:**
`SDK\Tools\DesktopOverlayHost\DesktopOverlayHostWnd.cpp`,
`UpdateAttributes`, lines 675-695, calls that API and toggles
`WS_EX_TRANSPARENT`, `WS_EX_TOPMOST`, and `WS_EX_TOOLWINDOW`.
`LoadSettings`, lines 573-586, loads transparency, position lock, background,
alpha and renderer settings. `InitRenderer` supports Direct3D, OpenGL and
Vulkan; its default renderer is D3D11. DesktopOverlayHost is a desktop host
for RTSS's rendering, separate from hooking an actual game's graphics calls.

**Data and text:** the shipped
`SDK\Samples\SharedMemory\RTSSSharedMemorySample\RTSSSharedMemorySampleDlg.cpp`,
`UpdateOSD`, lines 377-436, opens `RTSSSharedMemoryV2`, claims an owner slot,
writes `szOSD` / `szOSDEx`, and increments `dwOSDFrame`. This API accepts text
from clients other than MSI Afterburner. Installed `Profiles\Global` stores
OSD colors, X/Y, zoom ratio, refresh interval, font face and font height.
The attached image alone does not establish which RTSS dialog it depicts.

**QuietTherma implementation:** independently written native Rust and Windows
GDI. One unowned, topmost layered tool window uses `WS_EX_NOACTIVATE` and
`WS_EX_TRANSPARENT`; it continues receiving the main dashboard's `Sample`
values while that dashboard is minimized or in the tray. It reads no RTSS/MSI
shared memory and requires neither process. Settings persist alongside the
existing options. Only new samples or ordinary repaint requests redraw it;
there is no continuous graphics render loop.

Microsoft documents layered-window click-through behavior in
[Window Features](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features)
and nonactivating/tool-window styles in
[Extended Window Styles](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles).
Desktop composition is the intended path: desktop and windowed/borderless
games. Exclusive-fullscreen or protected surfaces may cover it. No game
injection, anti-cheat bypass, or secure-desktop drawing is implemented.
