# Performance

Pulse runs all day next to games, so it's built to cost close to nothing in the background
and stay small when its window is open.

## Pulse and NitroSense

Measured on the same laptop, a Nitro 5 AN515-58 (i5-12500H, 16 GB, Windows 11), on 10 December
2026, with NitroSense 3.1 and Pulse 1.6.

![Memory and CPU: NitroSense, Pulse 1.5 and Pulse 1.6](performance.svg)

![Time to open: NitroSense and Pulse](open-time.svg)

| | NitroSense 3.1 | Pulse 1.5 | Pulse 1.6 |
|---|---|---|---|
| Time to open the window, first time | 11.7 s | | **0.084 s** |
| Time to open the window, again | 6.5 s (3 tries: 6.50, 6.52, 6.52) | | **0.08 to 0.10 s** (3 tries: 77, 96, 90 ms) |
| Memory with the window open, working set | 184 MB (app 159 + service 25) | 176 MB | **76 MB** |
| Memory with the window open, private | 160 MB | 99 MB | **49 MB** |
| CPU with the window open | 4.4 % | | **0.41 %** |
| Memory with the window closed, private | 13 MB (service only) | | 41 MB (with Screen glow running) |
| CPU with the window closed | 0 % | | 0.04 % |

**How:** a script (run as administrator) switched NitroSense's service on, opened NitroSense
from the Start menu four times and timed each until its window was on screen, waited 20 seconds,
read memory and averaged CPU over 10 seconds, then switched the service off again. For Pulse it
sent the same signal the NitroSense key sends, timed the window the same way, and read memory
and CPU the same way. CPU is a share of the whole processor (16 threads).

**Reading it fairly:**
- NitroSense quits when its window is closed and only its service keeps running. That's why it
  uses less memory than Pulse with the window closed. Pulse keeps running to answer the key at
  once and to run fan curves, the safety guard, game profiles and lighting effects. On this
  laptop Screen glow was on, and its screen capture is about 30 MB of Pulse's 41 MB.
- NitroSense's open time includes starting its app each time; Pulse is already running in the tray.
  That is the point: pressing the key shows Pulse at once.
- Pulse 1.5's window figure was measured in demo mode, where Pulse 1.6 uses 42 MB (13 MB private).
  The 76 MB for Pulse 1.6 above is on the real laptop with Screen glow running.

## More numbers

| What | Result | How it was measured |
|---|---|---|
| In the tray, without Screen glow | **6 MB** working set once Windows trims it, about 22 MB private | Window closed, Task Manager / `GetProcessMemoryInfo` |
| In the tray with Screen glow running | **0.18 % CPU** average (0.58 % peak) | Screen glow capturing at 30 fps, tray only |
| Window open, demo mode | **42 MB** working set, 13 MB private (Pulse 1.5: 176 MB / 99 MB) | Demo mode, window open, after it settles |
| Window open and in front, everything moving | **1.6 to 2.2 % CPU** (Pulse 1.12.2: about 5 %) | Demo mode, four pages, 8 seconds each |
| Reading the CPU and GPU load | **+4 MB** private (Pulse 1.12.2: +24 MB) | `pulse.exe --mem`: added memory after 20 readings |
| Screen glow's capture | **+18 MB** private (Pulse 1.12.2: +30 MB, Pulse 1.5: +49 MB) | Added memory when capture starts |
| Phone remote and media controls | +13 MB working set, under 1 MB private | Added memory when started |
| One keyboard colour update | **0.25 ms** (the Python / WMI prototype took 30 ms) | Timing the firmware call |
| Reading all five sensors | **0.6 ms** | CPU and GPU temperature, system temperature, both fan speeds |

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
Duplication, averaged on the GPU by a small shader straight into a 120 × 67 grid, and only that grid is
copied back to the CPU. No full-size copy is made, which alone saves 11 MB. The capture device is created single-threaded, without the driver's worker threads,
and released after 5 seconds of pause (for example while a full-screen game has exclusive
access). Zone colours go to the keyboard only when they actually change.

When nothing on the screen changes, Pulse waits for the next change instead of looking 30 times a second.

**Draws only what changed.** The laptop in the window has three small areas that move in every
frame, and only those are drawn again. The fans' blades, the heat pipes and the fans' housings are
painted once and kept. The quick wheel repaints only the slices and the hub that change, and
nothing at all while it stands still.

**The loads come from Windows itself.** The graphics card's load and clock are read from Windows'
graphics kernel. NVIDIA's monitoring library, which takes about 20 MB, isn't loaded for them.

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
- The graphs are drawn from these numbers by `docs/charts.py`.
