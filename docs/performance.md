# Performance

Pulse runs all day next to games, so it's built to cost close to nothing in the background
and stay small when its window is open.

![Pulse performance](performance.svg)

## Numbers

All measured on the Nitro 5 AN515-58 (i5-12500H, 16 GB, Windows 11) during development.

| What | Result | How it was measured |
|---|---|---|
| In the tray | **6 MB** working set, about 22 MB private | Window closed, Task Manager / `GetProcessMemoryInfo` |
| In the tray with Screen glow running | **0.18 % CPU** average (0.58 % peak) | Screen glow capturing at 30 fps, tray only |
| Window open | **42 MB** working set, 13 MB private (was 176 MB / 99 MB) | Demo mode, window open, after it settles |
| Screen glow's capture | **+30 MB** private (was +49 MB) | Added memory when capture starts |
| Phone remote and media controls | +13 MB working set, under 1 MB private | Added memory when started |
| One keyboard colour update | **0.25 ms** (the Python / WMI prototype took 30 ms) | Timing the firmware call |
| Reading all five sensors | **0.6 ms** | CPU and GPU temperature, system temperature, both fan speeds |
| Window open, animating (v1.3, GPU renderer) | 0.7 to 1.7 % CPU | Real hardware, window in front |

Earlier versions used up to 400 to 500 MB in some sessions. Most of that was the graphics
driver, loaded just to draw the window, plus a second copy for the overlay.

## How Pulse stays light

**The window costs nothing when it's closed.** Closing the window destroys it completely
(renderer, textures, everything), and Pulse hands its unused memory back to Windows. The same goes for
the in-game overlay when it's hidden. The tray icon is all that's left.

**No graphics driver in Pulse.** The window is drawn by Slint's software renderer, so the GPU
driver (about 150 MB on Intel graphics) never loads into Pulse. The trade-off: drawing uses a
little more CPU while the window is open and animating. Pulse keeps that small. The animation drops
to 2 frames a second when another window is in front and stops when minimised, and Windows'
"Animation effects" setting turns it off entirely. Set `PULSE_RENDERER=femtovg` to draw with the
GPU instead.

**Talks to the firmware directly.** Pulse opens Acer's firmware interface through the WMI
driver's device handle instead of going through the WMI service. A call takes a fraction of a
millisecond instead of tens of milliseconds, so reading every sensor once a second costs nothing
measurable.

**Screen glow works on the graphics card.** The screen is captured with DXGI Desktop
Duplication, shrunk on the GPU (mipmaps) to a 120 × 67 grid, and only that grid is copied back
to the CPU. The capture device is created single-threaded, without the driver's worker threads,
and released after 5 seconds of pause (for example while a full-screen game has exclusive
access). Zone colours go to the keyboard only when they actually change.

**Frame-rate counting reads only what it needs.** The fps counter listens to Windows' own
graphics events (DirectX, plus the graphics kernel for Vulkan and OpenGL). A kernel-side event
filter passes only the five "present" events, so the rest of the graphics kernel's traffic never
reaches Pulse.

**One background loop.** Sensors, fan curves, the safety guard and lighting run on one loop at
one reading a second; effects that animate (Thermal, Audio, Album art, Screen glow) run their own
thread only while selected.

## Check it yourself

- **Task Manager > Details**: `pulse.exe`, "Memory (active private working set)".
- Pulse's log, `%APPDATA%\Pulse\pulse.log`, notes when screen capture starts and stops.
- Developers: `pulse.exe --mem out.txt` starts each background part in turn and writes the memory each adds.
