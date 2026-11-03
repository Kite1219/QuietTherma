# Built-app verification

The delivered executable was compiled from the included Rust source and tested on this PC on October 13, 2026. No ASUS vendor DLL, Electron runtime, new driver, or background service is bundled.

Normal-user executable diagnostics verified CPU temperature (55 °C in the final sample), CPU frequency and usage, RAM (3200 MT/s), GPU temperature (44 °C), graphics/memory clocks (210/405 MHz), GPU voltage (620 mV), and maximum TGP (120 W). See runtime-normal.txt. Values vary with workload.

CPU temperature uses the exact ASUS native ATKACPI/DSTS path recovered by REA and Ghidra. It works without administrator access. CPU voltage sensor 0x00120079 returned ERROR_INVALID_FUNCTION (1), so its reading is unavailable. The optional ASUS WMI fallback was denied for the normal token and does not prevent the native temperature reading.

GPU current temperature, clocks, usage, and voltage use the same NVIDIA API selectors statically traced inside ASUS's GPU library. The maximum-TGP source is NVML's maximum power-management limit constraint; ASUS's opaque TGP callback was not fully resolved, so that calculation is documented as a validated alternative.

The final native GUI was rendered using its own GDI painting routine and real sensor samples; preview.png records the result. Window initialization and clean closure passed. In the final five-second runtime sample, the process used 44,851,200 bytes of working-set memory (42.8 MiB), 29,650,944 bytes of private memory (28.3 MiB), and approximately 0.0974% of total CPU across 16 logical processors. These short measurements are observations, not guarantees for every workload.

The executable is 962,560 bytes (940 KiB). The included source has no external Rust crate dependencies. Temporary Rust/compiler/linker downloads were used only for building; they are not runtime requirements.
