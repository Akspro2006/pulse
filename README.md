# Pulse

**Fans, power modes and keyboard lighting for Acer Nitro, Predator and ALG gaming laptops.**

Pulse replaces NitroSense, PredatorSense and AcerSense with one small, fast Windows app. It opens
with the laptop's NitroSense key, runs as administrator without a permission prompt every time,
and waits in the tray using about 6 MB of memory. On top of what Acer's apps do, it adds fan
curves, keyboard lighting that follows your screen, music or temperatures, game profiles with an
fps overlay, and a phone remote.

![Pulse on a Nitro 5](docs/pulse-cooling.png)

**[Download the latest release](https://github.com/Akspro2006/pulse/releases/latest)** ·
[Features](docs/features.md) ·
[Supported laptops](docs/models.md) ·
[Performance](docs/performance.md) ·
[Phone remote](docs/phone.md) ·
[Firmware reference](docs/firmware.md)

---

## Contents

- [Highlights](#highlights)
- [Install](#install)
- [Using Pulse](#using-pulse)
- [Features](#features)
- [Supported laptops](#supported-laptops)
- [Linux (untested)](#linux-untested)
- [Performance](#performance)
- [Phone remote and Android app](#phone-remote-and-android-app)
- [Troubleshooting](#troubleshooting)
- [FAQ](#faq)
- [Privacy and safety](#privacy-and-safety)
- [Roadmap](#roadmap)
- [Build from source](#build-from-source)
- [Contributing](#contributing)

---

## Highlights

| | |
|---|---|
| **Replaces Acer's app** | Fan modes, power modes, keyboard lighting, sensors, the NitroSense / PredatorSense key |
| **No UAC prompts** | One permission prompt at install, then never again, while still running as administrator |
| **Always answers the key** | Starts at sign-in, restarts itself if it ever stops, re-arms the key after sleep |
| **Reversible** | Acer's app is switched off, not removed; uninstalling Pulse puts it back exactly as it was |
| **Fan curves** | Draw a temperature-to-speed curve per fan, with a safety guard |
| **Lighting Acer doesn't have** | Screen glow, Audio, Thermal, Album art, notification flash, presets |
| **Games** | Per-game profiles, fps and 1 % low (DirectX, Vulkan, OpenGL), in-game overlay, game boost, session reports |
| **Phone remote** | Everything from your phone on the same Wi-Fi, plus an Android app with notifications |
| **Light** | 6 MB in the tray, 42 MB with the window open, a sensor read in 0.6 ms |
| **One file** | `Pulse-Setup.exe` is the installer and the app; no runtimes to install |

<table>
<tr>
<td><img src="docs/pulse-lighting.png" alt="Lighting"></td>
<td><img src="docs/pulse-power.png" alt="Power"></td>
</tr>
<tr>
<td><img src="docs/pulse-history.png" alt="History"></td>
<td><img src="docs/pulse-automate.png" alt="Game profiles"></td>
</tr>
</table>

---

## Install

**Requirements:** an Acer Nitro, Predator or ALG gaming laptop ([list](docs/models.md#model-list)),
Windows 10 or 11 (64-bit), an administrator account for the one-time install.

1. Download **`Pulse-Setup-<version>.exe`** from the [latest release](https://github.com/Akspro2006/pulse/releases/latest).
2. Run it. Windows asks for permission once (UAC). **This is the only time it asks.**
3. Choose what setup does, then click **Install**:
   - **Switch off NitroSense** (or PredatorSense / AcerSense, whichever your laptop has).
     Its settings are saved first, and uninstalling Pulse switches it back on exactly as it was.
   - **Start with Windows**: Pulse starts in the tray at sign-in, ready for the key.
4. Click **Open Pulse**, or press the **NitroSense key**.

<table>
<tr>
<td><img src="docs/setup-choose.png" alt="Setup: choose"></td>
<td><img src="docs/setup-installing.png" alt="Setup: installing"></td>
<td><img src="docs/setup-done.png" alt="Setup: done"></td>
</tr>
</table>

> **"Windows protected your PC"?** Windows SmartScreen shows this for apps that aren't signed
> with a paid code-signing certificate. Click **More info**, then **Run anyway**.

### What setup does

| Step | Detail |
|---|---|
| Closes Pulse | Any running copy, so it can be replaced |
| Copies Pulse | To `C:\Program Files\Pulse\pulse.exe` (a folder only administrators can change) and adds a Start menu entry |
| Switches off Acer's app | Saves how it was set up to `C:\ProgramData\Pulse\acer-app-backup.json`, then sets the Predator Service (`PSSvc`) and any other `Acer\*Sense*` service to Disabled, stops them, turns off the NitroSense / PredatorSense / AcerSense sign-in tasks and closes the app. **Nothing is deleted** |
| Start-up task | Creates the scheduled task **Pulse Control Center**: runs Pulse as administrator, at sign-in if you chose that, and whenever you open Pulse |
| Settings > Apps | Adds Pulse to the installed apps list, with an Uninstall button |
| Starts Pulse | In the tray |

### Why there's no UAC prompt after install

Fan control, power modes, the fps counter and the overlay need administrator rights. Acer's
apps get them from a Windows service that runs as SYSTEM. Pulse uses Windows' Task Scheduler
instead: during setup, with your one-time permission, it registers a task that runs Pulse
**with highest privileges** for your account. Windows starts that task without asking.

| You | What happens |
|---|---|
| Sign in | The task starts Pulse in the tray, as administrator |
| Open Pulse from the Start menu, search or taskbar | The Start menu entry starts as a normal user, sees Pulse already running (or starts the task) and opens the window. No prompt |
| Press the NitroSense key | The running Pulse opens its window |
| Pulse crashes | The task restarts it within a minute (up to 10 times) |

The task can only start `C:\Program Files\Pulse\pulse.exe`, which only administrators can
replace, so it can't be used to run anything else with your rights.

### Update

Download and run the newer `Pulse-Setup`. It shows **Update**, keeps your settings and your
earlier choices, and replaces the running copy.

### Uninstall

**Settings > Apps > Installed apps > Pulse > Uninstall** (Windows asks for permission once). This:

- closes Pulse and removes its task, firewall rule, Start menu entry, Settings > Apps entry and the `C:\Program Files\Pulse` folder
- switches NitroSense / PredatorSense / AcerSense back on **exactly as it was**, from the saved
  backup: each service's start type (including delayed start), whether it was running, and which sign-in tasks were on
- keeps your Pulse settings in `%APPDATA%\Pulse` in case you install again; delete that folder to remove them too

Acer's app runs again at your next sign-in, or when you press its key.

**Switching Acer's app back on without uninstalling:** Settings > **Replace NitroSense** off.

---

## Using Pulse

| To | Do |
|---|---|
| Open Pulse | Press the **NitroSense key** (Predator: PredatorSense key), or open it from the Start menu, or click the tray icon |
| Switch power mode | The switch at the top of the window, the tray menu, a game profile, or the phone |
| Show or hide the in-game overlay | `Ctrl` + `Alt` + `O` |
| Close the window | The ✕ button; Pulse keeps running in the tray and frees the window's memory |
| Quit completely | Tray icon > **Quit Pulse** |
| Use the phone | Phone button in the title bar > Phone remote on > scan the code |
| Open the laptop's audio app | Speaker button in the title bar |

The window shows a live cut-away of the laptop: fans spinning at their real speed, heat pipes
coloured by temperature, chips filling with load, and the keyboard showing its real lighting. The
tabs below it:

| Tab | What's there |
|---|---|
| **Cooling** | Fan mode (Auto, Max, Custom, Curve), fan speeds, curves, safety guard, live rpm and temperatures |
| **Power** | Power mode, Windows power mode sync, CPU and GPU clocks and loads, battery, memory |
| **Lighting** | Keyboard effects, zone colours, brightness, speed, direction, Screen glow / Audio / Thermal / Album art options, presets |
| **History** | 90-second temperature and load graphs, game session reports, weekly summary, cooling health |
| **Automate** | Game profiles, temperature alert, notification flash, overlay, game boost |
| **Settings** | NitroSense key, Replace NitroSense, °C / °F, Windows key lock, Sticky Keys, backlight timeout, Start with Windows |

---

## Features

Full details, with every option: **[docs/features.md](docs/features.md)**.

### Cooling
- **Auto**, **Max**, **Custom** (CPU and GPU fan 0 to 100 %) and **Curve**: five-point temperature-to-speed curves per fan, dragged with the mouse. Fans speed up at once and slow down gently.
- **Safety guard**: in Custom and Curve, if the CPU or GPU reaches 90°, both fans go to full until it's back below 75°.
- Live CPU and GPU fan rpm, CPU, GPU and case temperature; fan mode read back from the laptop at start and re-applied after sleep.

### Power
- **Quiet**, **Balanced**, **Performance**: the laptop's own power modes. The switch shows the mode actually running (on battery the firmware may hold Performance back).
- Windows' own power mode follows (can be switched off).
- CPU and GPU clocks and loads, battery, memory.

### Keyboard lighting

| Built into the keyboard | Driven by Pulse |
|---|---|
| Static (4 zones), Breathing, Neon, Wave, Shifting, Zoom | **Screen glow**: keys follow the colours on screen, zone by zone |
| Brightness, speed, direction, colour | **Audio**: spectrum or pulse with beat detection, or album colours |
| | **Thermal**: ice blue to magma with temperature, breathing with load |
| | **Album art**: colours from the cover of what's playing |

Plus nine recent colours, a colour mixer, named **presets**, **notification flash** (keys pulse on
chat and Windows notifications) and a **backlight timeout**. One-colour keyboards get the
effects they support, with brightness.

![Screen glow](docs/pulse-glow.png)

### Games
- **Game profiles**: when a game is in front, switch power mode, fans and lighting; switch back after.
- **Frame rate and 1 % low** for DirectX 9 to 12, **Vulkan and OpenGL**, from Windows' own graphics events.
- **In-game overlay** (`Ctrl+Alt+O`): click-through, never steals focus. Shows mode, fps, temperatures, loads and fans.
- **Game boost**: closes background apps you pick, the polite way, and reports the memory freed.
- **Session reports** and a **weekly summary**; **cooling health** warns when the fans need cleaning.

![Overlay](docs/pulse-overlay.png)

### The NitroSense key
Opens Pulse (PredatorSense key on Predators). With Acer's app switched off, the firmware stops
reporting the key until someone asks for it; Pulse does that at start and after sleep, the way
Acer's service did. **Teach the key** in Settings lets you pick another key instead.

### Also
- **Temperature alert**: the keyboard flashes red and the overlay shows why.
- **Windows and Menu keys off** while gaming; **Sticky Keys shortcut** off.
- **Tray icon** in the keyboard's live colours, with power, fan and lighting menus.
- **°C or °F** everywhere.

---

## Supported laptops

Pulse runs on Acer gaming laptops that use Acer's gaming firmware interface: the ones that came
with **NitroSense, PredatorSense or AcerSense**. At start it checks the keyboard type, fans and
power modes of the laptop it's on, and shows only what that laptop has.

| Family | Model numbers (examples) | Keyboard | Status |
|---|---|---|---|
| Nitro 5 (2018 to 2019) | AN515-42 / 43 / 44, AN517-51 | one colour (red) | Expected |
| Nitro 5 / Nitro 7 (2020 to 2023) | AN515-45 to **AN515-58**, AN517-52 to 55, AN715 | 4-zone RGB | **Tested (AN515-58)** |
| Nitro 14 / 16 / 17 / 18 | AN14-41, AN16-41 / 51 / 73, AN17-41 / 51 / 71 / 72, AN18-61 | 4-zone RGB | Expected |
| Nitro V, Nitro Lite | ANV14, ANV15, ANV16, ANV17, NL16 | one colour (some 4-zone) | Expected |
| Predator Helios 300 / 500 | PH315-51 to 55, PH317, PH517 | 4-zone RGB | Expected |
| Predator Helios Neo | PHN14-51, PHN16-71 / 72, PHN18-71 | 4-zone RGB | Expected |
| Predator Helios 16 / 18 | PH16-71 / 72 / 73, PH18-71 / 72 / 73 | per-key RGB (driven as 4 zones) | Expected |
| Predator Triton | PT314, PT315, PT515, PT516, PT14, PTX17 | 4-zone or per-key | Expected |
| Acer ALG | AL15G-53 | decided at start | Expected |

**Expected** means the same firmware interface, not yet run on that model. The full model list,
how detection works, and **a feature-by-feature table of what's supported and what isn't yet on
each family** are in **[docs/models.md](docs/models.md)**.

Running Pulse on another model? Please [open an issue](https://github.com/Akspro2006/pulse/issues)
with the `machine:` line from `%APPDATA%\Pulse\pulse.log` and what works.

---

## Linux (untested)

Pulse also builds for Linux and controls the same laptops through the kernel's `acer-wmi` driver.
**Nobody has run it on Linux hardware yet**: it is checked to compile, not tested on a laptop.
What works depends on the kernel:

| Feature | Needs |
|---|---|
| Temperatures and fan rpm | Linux 6.14+ |
| Quiet / Balanced / Performance | acer-wmi's platform profile (6.14+ on the AN515-58; `acer_wmi.predator_v4=1` on unlisted models) |
| Fan modes, curves, safety guard | Linux 6.19+ on a model with acer-wmi fan control (AN515-58, PH16-72, PHN16-72, PT14-51) |
| Keyboard colours and effects | The out-of-tree [acer-gkbbl module](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module) |

Screen glow, Audio and Album art lighting, the overlay and frame rate, game profiles, game boost,
the NitroSense key and the Windows-only settings are hidden on Linux.

```sh
cargo build --release
sudo packaging/linux/install.sh   # installs Pulse, a udev rule and the pulse-acer group: no root at run time
```

Then sign out and in once, and start **Pulse** from the app menu. Build dependencies, permissions,
autostart (XDG autostart or the `pulse-acer.service` systemd user unit) and what each kernel
version brings: **[docs/linux.md](docs/linux.md)**.

---

## Performance

![Pulse performance](docs/performance.svg)

| | Pulse 1.6 | Before |
|---|---|---|
| Memory in the tray | **6 MB** | 6 MB |
| Memory with the window open | **42 MB** working set, 13 MB private | 176 MB, 99 MB private (GPU renderer) |
| Extra memory for Screen glow | **+30 MB** | +49 MB |
| CPU in the tray with Screen glow at 30 fps | **0.18 %** average | |
| One keyboard colour update | **0.25 ms** | 30 ms (Python / WMI prototype) |
| Reading all five sensors | **0.6 ms** | |

Measured on the Nitro 5 AN515-58 (i5-12500H, 16 GB). Why it's this light (no GPU driver in the
process, direct firmware calls, GPU-side screen capture, filtered fps events) and how to check it
yourself: **[docs/performance.md](docs/performance.md)**.

---

## Phone remote and Android app

Turn on **Phone remote** (phone button in the title bar), scan the QR code, and your phone
controls everything the window does, on the same Wi-Fi: fans and curves, power modes, lighting,
profiles, settings, plus media controls, lock / sleep / shut down, a full-screen **Display** view
with live temperatures and fps, and alerts.

The **Android app** (`Pulse.apk` in the [release](https://github.com/Akspro2006/pulse/releases/latest))
adds a built-in QR scanner, real phone notifications, and keeps the screen on in Display view.
Any phone browser works too.

Setup, security and the API: **[docs/phone.md](docs/phone.md)**.

---

## Troubleshooting

| Problem | Try |
|---|---|
| The NitroSense key doesn't open Pulse | Check Pulse is running (tray icon). After installing, sign out and in once. Or Settings > **Teach the key** and press it |
| A UAC prompt appears when opening Pulse | Pulse isn't installed through setup (for example you ran an extracted `pulse.exe`). Run `Pulse-Setup` |
| "Access denied" at the bottom of Settings | Pulse is running without administrator rights. Quit it from the tray and open it from the Start menu |
| Fans or modes don't change | See "Access denied" above. If the log says the firmware refused, your model may need support: please open an issue |
| Performance mode falls back to Balanced | The firmware holds Performance back on battery; plug in the charger |
| No fps in the overlay | Only the app in front is measured. Some anti-cheat games block Windows' graphics events |
| Lighting does nothing | The Lighting tab says if this keyboard can't be controlled. Check the keyboard backlight isn't off (Fn keys) |
| Screen glow stops in a game | Some full-screen games take the screen exclusively; Pulse resumes when they let go. Borderless mode works best |
| Phone can't connect | Same Wi-Fi as the laptop; the network must be **Private** in Windows (Settings > Network & internet); Phone remote on |
| NitroSense came back | A Windows or Acer update re-enabled it. Settings > Replace NitroSense off and on again |
| Something else | Open an issue with `%APPDATA%\Pulse\pulse.log` |

---

## FAQ

**Does Pulse delete NitroSense?** No. It switches Acer's service and sign-in tasks off and saves
how they were. Uninstall Pulse (or switch "Replace NitroSense" off) and they're back.

**Can I run Pulse and NitroSense together?** Not recommended: both write fan and lighting
settings to the same firmware, and whichever wrote last wins.

**Is it safe for the hardware?** Pulse uses the same firmware calls as Acer's own apps; it
doesn't write to the embedded controller directly. The safety guard runs the fans at full if
the CPU or GPU reaches 90° in Custom or Curve mode, and the firmware's own thermal protection
always stays in charge.

**Why does it need administrator rights?** Acer's firmware interface only answers
administrators, and so do Windows' graphics events used for fps.

**Does it work on Windows 10?** It should (Windows 10 1809 or newer); it's developed on Windows 11.

**Does it use the internet?** No. See [Privacy and safety](#privacy-and-safety).

---

## Privacy and safety

- Pulse never connects to the internet. No accounts, no telemetry, no updates in the background.
- The phone remote answers only devices on your local network that know the 128-bit pairing key.
  Its firewall rule allows the local subnet on Private networks only, and is removed when you switch the remote off.
- Screen glow reads a tiny shrunk copy of the screen on the graphics card to pick colours. Nothing is saved or sent.
- The NitroSense key, the overlay shortcut and "Teach the key" compare key codes only. Typed keys are never recorded.
- Everything Pulse keeps is in `%APPDATA%\Pulse` (settings, history, log) and `C:\ProgramData\Pulse` (the backup of Acer's app).

---

## Roadmap

Planned or wanted, roughly in order. Details of each, with what's known about the firmware: [docs/models.md](docs/models.md#not-supported-yet-what-it-would-take).

- [ ] Reports from more models (see [Supported laptops](#supported-laptops))
- [ ] Predator **Turbo** and **Eco** power modes, and the Turbo button on older Helios 300s
- [ ] Predator **light bar and lid logo** lighting
- [ ] **Per-key RGB** on Helios 16 / 18 and Triton 17 X
- [ ] **Battery charge limit** (80 %)
- [ ] CPU / GPU overclocking profiles on Predators
- [ ] GPU mode (MUX switch)
- [ ] USB charging when off, boot sound
- [ ] Code-signed releases (no SmartScreen warning)

---

## Build from source

Requirements: Windows 10 or 11, [Rust](https://rustup.rs) (stable, MSVC toolchain, with the Visual Studio C++ build tools).

```powershell
git clone https://github.com/Akspro2006/pulse
cd pulse
cargo build --release
```

`target\release\pulse.exe` **is** the setup: run it to install. Release builds take about a minute.

| For development | |
|---|---|
| `$env:PULSE_NO_SETUP=1; .\pulse.exe` | Run the build where it is (asks for administrator once), taking over from the installed Pulse |
| `.\pulse.exe --snapshot demo` | Demo with made-up readings; no Acer laptop or admin needed |
| `.\pulse.exe --setup-preview` | The setup window, simulating the install |
| `$env:PULSE_RENDERER='femtovg'` | Draw with the GPU instead of the software renderer |
| `.\pulse.exe --mem out.txt` | Measure the memory each background part adds |

**Android app** (`android/`): needs the Android SDK (build-tools 36, platform 34) and JDK 17.
`sh android/build.sh` builds `android/pulse.apk` with the SDK tools directly, no Gradle. Release
APKs are signed with a debug key.

### Layout

| Path | What |
|---|---|
| `src/main.rs` | Start-up modes, window, tray, overlay, single instance |
| `src/hw.rs` | Sensors, fans, power modes, keyboard: `hw/win.rs` calls the Acer firmware interface ([docs/firmware.md](docs/firmware.md)), `hw/linux.rs` uses acer-wmi and the gkbbl device ([docs/linux.md](docs/linux.md)) |
| `src/model.rs` | Works out the laptop's keyboard, fans, power modes and Acer app |
| `src/core.rs` | Background loop: sensors, fan curves, safety guard, lighting, profiles |
| `src/glow.rs`, `audio.rs`, `fx.rs`, `media.rs` | Screen glow, Audio, Thermal and Album art lighting |
| `src/fps.rs` | Frame rate from Windows' DirectX and graphics-kernel events |
| `src/insights.rs` | Session reports, weekly summary, cooling health |
| `src/keys.rs` | Key hook (NitroSense key, Windows key lock, shortcuts) |
| `src/sys.rs` | Install, start-up task, uninstall, NitroSense switch-off and restore (`sys/win.rs`); autostart on Linux (`sys/linux.rs`) |
| `src/stats.rs` | CPU / GPU load, clocks, memory, battery (`stats/win.rs`, `stats/linux.rs`) |
| `src/setup.rs` | The setup window |
| `src/phone.rs`, `remote.rs`, `phone/index.html` | Phone remote: local web server and the phone page |
| `ui/app.slint` | The window, overlay and setup UI ([Slint](https://slint.dev)) |
| `packaging/linux/` | Linux install script, udev rule, desktop entry, systemd user unit |
| `android/` | Android app: a WebView around the phone page, with scanning and notifications |
| `docs/` | Documentation and screenshots |

---

## Contributing

Issues and pull requests are welcome, especially:

- **Model reports**: the `machine:` and `self-check:` lines from the log, and what works.
- Anything from the [Roadmap](#roadmap). [docs/firmware.md](docs/firmware.md) documents the firmware interface.

Please don't post logs from someone else's machine, and check a log for anything personal before sharing it.

---

Pulse is an independent project, not made or endorsed by Acer. NitroSense, PredatorSense,
AcerSense, Nitro and Predator are trademarks of Acer Inc. Pulse talks to the laptop's firmware
the same way Acer's own apps do; use it at your own risk.
