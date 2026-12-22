# Pulse

**Fans, power modes and keyboard lighting for Acer Nitro, Predator and ALG gaming laptops.**

Pulse replaces NitroSense, PredatorSense and AcerSense with one small, fast app for Windows and Linux. It opens
with the laptop's NitroSense key, never shows a permission prompt after the install,
and opens in under a tenth of a second (NitroSense takes 6 to 12). On top of what Acer's apps do,
it adds fan curves, keyboard lighting that follows your screen, music or temperatures, game
profiles with an fps overlay, and a phone remote.

![Pulse on a Nitro 5](docs/pulse-cooling.png)

**[Download the latest release](https://github.com/Akspro2006/pulse/releases/latest)** ·
[Features](docs/features.md) ·
[Supported laptops](docs/models.md) ·
[Performance](docs/performance.md) ·
[Phone remote](docs/phone.md) ·
[Firmware reference](docs/firmware.md)

> [!TIP]
> **▶ Watch: [I Used Claude to Beat a Billion-Dollar Company in 31 Hours](https://www.youtube.com/watch?v=gifYVy4jaHE)**
>
> The 11-minute story of how Pulse was built: from a seven-minute keyboard script to a full
> NitroSense replacement, six favourite bugs, and a code-signing rejection.

---

## Contents

- [Highlights](#highlights)
- [Pulse and NitroSense compared](#pulse-and-nitrosense-compared)
- [Install](#install)
- [Using Pulse](#using-pulse)
- [Features](#features)
- [Supported laptops](#supported-laptops)
- [Linux](#linux)
- [Performance](#performance)
- [Phone remote and Android app](#phone-remote-and-android-app)
- [Troubleshooting](#troubleshooting)
- [FAQ](#faq)
- [Privacy and safety](#privacy-and-safety)
- [Roadmap](#roadmap)
- [Build from source](#build-from-source)
- [Contributing](#contributing)
- [License](#license)

---

## Highlights

| | |
|---|---|
| **Replaces Acer's app** | Fan modes, power modes, keyboard lighting, sensors, the NitroSense / PredatorSense key |
| **No UAC prompts** | One permission prompt at install, then never again, while still running as administrator |
| **Always answers the key** | Starts at sign-in, restarts itself if it ever stops, re-arms the key after sleep |
| **Reversible** | Acer's app is switched off, not removed; uninstalling Pulse puts it back exactly as it was |
| **Fan curves** | Draw a temperature-to-speed curve per fan, with a safety guard |
| **Lighting Acer doesn't have** | 13 effects drawn by Pulse (Screen glow, Audio, Thermal, Typing, Aurora, Fire and more), effects you make and share yourself, a different effect on each quarter, night lighting, a game's keys lit up, layers, notification flash, presets |
| **Games** | A quick wheel on the NitroSense key, per-game profiles, fps and 1 % low (DirectX, Vulkan, OpenGL), in-game overlay, game boost, session reports, throttle detector |
| **Phone remote** | Everything from your phone on the same Wi-Fi, plus an Android app with notifications, a widget and a quick-settings tile |
| **Fast** | Window on screen in 0.08 s (NitroSense: 6.5 s, 11.7 s the first time) |
| **Light** | 76 MB with the window open (NitroSense: 184 MB), 0.4 % CPU (NitroSense: 4.4 %) |
| **One file** | `Pulse-Setup.exe` is the installer and the app; no runtimes to install |
| **Windows and Linux** | The same features on both; Linux installs with [one command](#linux) and updates itself |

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

## Pulse and NitroSense compared

Everything NitroSense does, and what Pulse does. PredatorSense and AcerSense cover the same
ground on their laptops.

| Feature | NitroSense | Pulse |
|---|---|---|
| **Cooling** | | |
| Fan modes Auto, Max, Custom | ✅ | ✅ |
| CPU and GPU fan speed sliders | ✅ | ✅ |
| Fan curves (speed follows temperature) | ❌ | ✅ |
| Safety guard (full fans at 90°) | ❌ | ✅ |
| Live fan rpm | ✅ | ✅ |
| **Power** | | |
| Quiet, Balanced, Performance | ✅ | ✅ |
| Shows the mode actually running (Performance held back on battery) | ✅ | ✅ |
| Windows power mode follows | ❌ | ✅ |
| CPU and GPU clocks | ✅ | ✅ |
| Turbo and Eco modes, Turbo button | ✅ (PredatorSense) | ✅ (not yet tried on a Predator) |
| GPU mode (MUX switch) | ✅ (some models) | ✅ (not yet tried) |
| GPU overclocking | ✅ (PredatorSense) | ✅ (NVIDIA; not yet tried) |
| CPU overclocking | ✅ (some Predators) | ❌ ([why](docs/models.md#not-supported-yet-what-it-would-take)) |
| **Monitoring** | | |
| CPU and GPU temperature and load | ✅ | ✅ |
| History graphs with lowest and highest | ✅ | ✅ |
| Battery, memory, case temperature | ❌ | ✅ |
| Live cut-away of the laptop (fans, heat pipes, chips, keyboard) | ❌ | ✅ |
| **Keyboard lighting** | | |
| Static 4 zones, on / off per zone | ✅ | ✅ |
| Breathing, Neon, Wave, Shifting, Zoom | ✅ | ✅ |
| Speed, direction, brightness | ✅ | ✅ |
| Basic colours, recent colours, colour mixer | ✅ | ✅ |
| One-colour keyboards (brightness, Static, Breathing) | ✅ | ✅ |
| Per-key keyboards, light bar, lid logo | ✅ (PredatorSense) | ✅ (not yet tried on a Predator) |
| Screen glow, Audio, Thermal, Album art | ❌ | ✅ |
| Typing, Aurora, Fire, App colours and five more | ❌ | ✅ |
| Layers: microphone muted, Caps Lock, battery low | ❌ | ✅ |
| Lighting presets, notification flash | ❌ | ✅ |
| Backlight off after 30 s idle | ✅ | ✅ |
| **Settings** | | |
| Windows and Menu keys off | ✅ | ✅ |
| Sticky Keys shortcut off | ✅ | ✅ |
| °C or °F | ✅ | ✅ |
| Shortcut to the audio app | ✅ | ✅ |
| USB charging while off, start-up sound | ✅ | ✅ (not yet tried) |
| **The app** | | |
| Opens with the NitroSense key | ✅ | ✅ (or a key you teach it) |
| Time to open | 6.5 to 11.7 s | 0.08 s |
| Memory with the window open | 184 MB | 76 MB |
| CPU with the window open | 4.4 % | 0.41 % |
| Memory with the window closed | 13 MB (service only) | 41 MB with Screen glow running |
| Runs as administrator with no prompt | ✅ (service) | ✅ (scheduled task) |

Measured on a Nitro 5 AN515-58; see [Performance](#performance).

### Only in Pulse

| Feature | What it does |
|---|---|
| **Fan curves** | Five points of temperature against speed per fan, dragged with the mouse or a finger |
| **Safety guard** | In Custom and Curve, full fans at 90° until back below 75° |
| **Screen glow** | Keys follow the colours on screen, zone by zone |
| **Audio lighting** | Spectrum or pulse with beat detection, or album colours |
| **Thermal lighting** | Ice blue to magma with temperature, breathing faster under load |
| **Album art lighting** | Colours from the cover of what's playing |
| **Typing and eight more effects** | Key presses that ripple across the keys, App colours, Load meter, Battery, Aurora, Fire, Airflow, Power mode, Daylight |
| **Layers** | Microphone muted, Caps Lock and low battery shown on top of the lighting |
| **Lighting presets** | Save and apply lighting by name; game profiles can use them |
| **Notification flash** | Keys pulse on chat and Windows notifications |
| **Game profiles** | Power, fans and lighting switch while a game is in front, shown with the game's own name and icon |
| **fps and 1 % low** | DirectX 9 to 12, Vulkan and OpenGL |
| **In-game overlay** | Click-through, never steals focus: mode, fps, temperatures, loads, fans |
| **Game boost** | Closes background apps you pick, the polite way, and reports the memory freed |
| **Session reports and weekly summary** | Length, peak and average temperatures, fps, time above 85° |
| **Throttle detector** | Session reports say when the CPU or GPU slowed itself down from heat, for how long and by how much |
| **Cooling health** | Notices when the fans need cleaning |
| **Temperature alert** | Keyboard flashes red, the overlay shows why |
| **Windows power mode sync** | Windows' own power mode follows the Acer mode |
| **Phone remote and Android app** | Everything from the phone, plus media keys, lock, sleep, shut down, a second-screen view and alerts |
| **Quick panel and shortcuts** | Temperatures, mode, fans and lighting in one click on the tray icon, or from the keyboard |
| **Teach the key** | Use another key to open Pulse |
| **Reversible install** | Acer's app switched off, and restored exactly on uninstall |

---

## Install

This is the Windows install. On Linux it's [one command](#linux).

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
> with a code-signing certificate. Click **More info**, then **Run anyway**.

**Code signing:** Pulse isn't code-signed yet. It applied to the [SignPath Foundation](https://signpath.org/),
which signs open-source projects for free, but the application was turned down for now because the
project isn't well known enough yet. Since 1.8.0, GitHub Actions builds every release from this
repository, and `SHA256SUMS.txt` in each release lets you check the download. See the
[code signing policy](CODE_SIGNING_POLICY.md).

If Pulse is useful to you, a ⭐ on the repository genuinely helps: signing programs look at how well
known a project is.

### What setup does

| Step | Detail |
|---|---|
| Closes Pulse | Any running copy, so it can be replaced |
| Copies Pulse | To `C:\Program Files\Pulse\pulse.exe` (a folder only administrators can change) and adds a Start menu entry |
| Switches off Acer's app | Saves how it was set up to `C:\ProgramData\Pulse\acer-app-backup.json`, then sets the Predator Service (`PSSvc`) and any other `Acer\*Sense*` service to Disabled, stops them, turns off the NitroSense / PredatorSense / AcerSense sign-in tasks and closes the app. **Nothing is deleted** |
| Start-up task | Creates the scheduled task **Pulse Control Center**: runs Pulse as administrator, at sign-in if you chose that, and whenever you open Pulse |
| Settings > Apps | Adds Pulse to the installed apps list, with an Uninstall button |
| Firewall | Allows the phone remote's port from your home network (Private networks only) and blocks Pulse on Public networks, so Windows never asks "Allow access?" |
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

**Settings > Apps > Installed apps > Pulse > Uninstall** (Windows asks for permission once).
The uninstaller looks like the setup: choose whether to **keep your Pulse settings** and whether to
**restart when done**, then watch each step.

<table>
<tr>
<td><img src="docs/uninstall-confirm.png" alt="Uninstall: confirm"></td>
<td><img src="docs/uninstall-removing.png" alt="Uninstall: removing"></td>
<td><img src="docs/uninstall-done.png" alt="Uninstall: done"></td>
</tr>
</table>

It:

- closes Pulse and removes its task, firewall rules, Start menu entry, Settings > Apps entry and the `C:\Program Files\Pulse` folder
- switches NitroSense / PredatorSense / AcerSense back on **exactly as it was**, from the saved
  backup: each service's start type (including delayed start), whether it was running, and which sign-in tasks were on
- keeps your Pulse settings in `%APPDATA%\Pulse` in case you install again, unless you switch **Keep my Pulse settings** off
- restarts the laptop 15 seconds after it's done, so Acer's app and its key work again. **Not now**
  stops the countdown; Acer's app then starts at your next sign-in.

**Switching Acer's app back on without uninstalling:** Settings > **Replace NitroSense** off.

---

## Using Pulse

| To | Do |
|---|---|
| Open Pulse | Press the **NitroSense key** (Predator: PredatorSense key), or open it from the Start menu, or double-click the tray icon |
| Switch power mode | The switch at the top of the window, the tray menu, a game profile, or the phone |
| See temperatures and switch modes quickly | Click the tray icon for the **quick panel**; double-click opens the window |
| Show or hide the in-game overlay | `Ctrl` + `Alt` + `O` |
| Change modes, sound, microphone or lights in a game | Press the **NitroSense key** in the game, or `Ctrl` + `Alt` + `W`, for the **quick wheel** |
| Next power mode, next effect, lights off / on | `Ctrl` + `Alt` + `P`, `E` or `K` |
| Change the keyboard brightness | The slider on the Lighting tab, or the keyboard's own Fn keys (Fn+F9 / F10 on the AN515-58) |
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
- **Battery health**: how worn it is, its charge cycles, and which apps drain it most.

### Keyboard lighting

| Built into the keyboard | Drawn by Pulse |
|---|---|
| Static (4 zones), Breathing, Neon, Wave, Shifting, Zoom | **Screen glow**: keys follow the colours on screen, zone by zone |
| Brightness, speed, direction, colour | **Audio**: spectrum or pulse with beat detection, or album colours |
| | **Thermal**: ice blue to magma with temperature, breathing with load |
| | **Album art**: colours from the cover of what's playing |
| | **App colours**: the colours of the icon of the app in front |
| | **Load meter**, **Battery**: the keys fill with the load or the charge |
| | **Aurora** (4 palettes), **Fire**, **Daylight** (follows the clock) |
| | **Airflow**: light runs at the fans' speed; **Power mode**: the mode's colour |
| | **Mix**: a different effect on each quarter of the keyboard |
| | **Typing**: key presses ripple across the keyboard in new colours, like a chain reaction |

**Layers** go over the lighting: red on the right while the microphone is muted, white on the
left with Caps Lock, amber pulses when the battery runs low.

**The keyboard's own brightness keys** (Fn+F9 / F10 on the AN515-58) move the brightness in Pulse
too, in steps of 20 %, so the app always matches the keyboard.

Plus nine recent colours, a colour mixer, named **presets**, **notification flash** (keys pulse on
chat and Windows notifications) and a **backlight timeout**. One-colour keyboards get the
effects they support, with brightness.

![Screen glow](docs/pulse-glow.png)

### Games
- **Game profiles**: when a game is in front, switch power mode, fans and lighting; switch back after.
- **Frame rate and 1 % low** for DirectX 9 to 12, **Vulkan and OpenGL**, from Windows' own graphics events.
- **In-game overlay** (`Ctrl+Alt+O`): click-through, never steals focus. Shows mode, fps, temperatures, loads and fans; corner, size, opacity and rows are yours to pick.
- **Game boost**: closes background apps you pick, the polite way, and reports the memory freed.
- **Session reports** and a **weekly summary**; **cooling health** warns when the fans need cleaning.
- **Throttle detector**: session reports say when the CPU or GPU slowed itself down from heat, for how long and by how much.
- **Quick wheel** (NitroSense key in a game, or `Ctrl+Alt+W`): power mode, fans, sound, music, microphone, lights and overlay in a ring over the game, without leaving it.
- **Shortcuts**: `Ctrl+Alt+P` next power mode, `Ctrl+Alt+E` next effect, `Ctrl+Alt+K` lights off / on.
- **Quick panel** from the tray icon: temperatures, power mode, fans, effect and brightness in one click.

![Overlay](docs/pulse-overlay.png)

### The NitroSense key
Opens Pulse (PredatorSense key on Predators). With Acer's app switched off, the firmware stops
reporting the key until someone asks for it; Pulse does that at start and after sleep, the way
Acer's service did. **Teach the key** in Settings lets you pick another key instead. In a game it opens the
quick wheel, and pressed again Pulse (Settings > Shortcuts changes that).

### Also
- **Temperature alert**: the keyboard flashes red and the overlay shows why.
- **Windows and Menu keys off** while gaming; **Sticky Keys shortcut** off.
- **Tray icon** in the keyboard's live colours, with power, fan and lighting menus.
- **Lock key pop-up**: shows for a moment when Caps, Num or Scroll Lock changes.
- **Charging sounds**: six sets for plugging in and unplugging, in place of the system's.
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
| Predator Helios 16 / 18 | PH16-71 / 72 / 73, PH18-71 / 72 / 73 | per-key RGB | Expected |
| Predator Triton | PT314, PT315, PT515, PT516, PT14, PTX17 | 4-zone or per-key | Expected |
| Acer ALG | AL15G-53 | decided at start | Expected |

**Keyboards.** Pulse adapts to each kind:

| Keyboard | What Pulse does |
|---|---|
| **4-zone RGB** | Every effect, zone colours, Screen glow, Audio, Thermal, Album art |
| **Per-key RGB** | The same, smoothly across the keys, and each key can have its own colour |
| **One colour** (white, red or blue) | Static and Breathing with brightness; the drawn keyboard lights in that one colour; colour and zone controls are hidden |
| **No light Pulse can control** | The Lighting tab says so; the Fn backlight keys still work |

**Expected** means the same firmware interface, not yet run on that model. The full model list,
how detection works, and **a feature-by-feature table of what's supported and what isn't yet on
each family** are in **[docs/models.md](docs/models.md)**.

Running Pulse on another model? Please [open an issue](https://github.com/Akspro2006/pulse/issues)
with the `machine:` and `features:` lines from `%APPDATA%\Pulse\pulse.log` and what works.

---

## Linux

```sh
curl -fsSL https://raw.githubusercontent.com/Akspro2006/pulse/main/install.sh | sh
```

One command installs Pulse on Ubuntu, Debian, Fedora, Arch, openSUSE and their relatives (64-bit
Intel and AMD). Sign out and back in once, then open **Pulse** from the app menu.

- **Every feature of the Windows version**: fans and curves, power modes, all lighting effects,
  game profiles, overlay and fps, game boost, shortcuts, the NitroSense key, the phone remote.
- **Updates itself**: once a day it installs a newer release, after checking its checksum.
  Switch it off under Settings, "Auto-update".
- **Never runs as root**: a small kernel driver makes the same firmware calls as on Windows, and
  a separate locked-down service watches for the shortcuts, so Pulse never sees what you type.
- **X11 and Wayland**: GNOME, KDE Plasma, Sway and Hyprland, and most others.

> [!IMPORTANT]
> **Nobody has run it on an Acer laptop with Linux yet.** Everything that doesn't need the laptop is
> tested automatically; the fans, power modes, keyboard lighting and the NitroSense key are
> not. If you try it, please [say how it went](https://github.com/Akspro2006/pulse/issues).

A few things differ from Windows, such as fps in games that draw straight to Wayland. Those, the
uninstall command, Secure Boot and troubleshooting: **[docs/linux.md](docs/linux.md)**.

---

## Performance

NitroSense, the earlier Pulse 1.5, and Pulse 1.6, on the same laptop:

![Memory and CPU: NitroSense, Pulse 1.5 and Pulse 1.6](docs/performance.svg)

How long it takes from asking for the app to its window being on screen:

![Time to open: NitroSense and Pulse](docs/open-time.svg)

| | NitroSense | Pulse 1.5 | Pulse 1.6 |
|---|---|---|---|
| Time to open the window | 11.7 s first, 6.5 s after | | **0.08 s** |
| Memory with the window open (working set) | 184 MB | 176 MB | **76 MB** |
| Memory with the window closed (private) | 13 MB (only its service runs) | | 41 MB with Screen glow running |
| CPU with the window open | 4.4 % | | **0.41 %** |
| CPU with the window closed | 0 % (app not running) | | 0.04 % |
| One keyboard colour update | | 0.25 ms | **0.25 ms** (first prototype: 30 ms) |
| Reading all five sensors | | 0.6 ms | **0.6 ms** |

Measured on the Nitro 5 AN515-58 (i5-12500H, 16 GB). NitroSense 3.1 was opened from the Start
menu; Pulse by the same signal its key sends. Pulse 1.5's window figure is from demo mode. With
the window closed NitroSense quits and leaves only its service, so it uses less memory than
Pulse there; Pulse stays running to answer the key, run fan curves and lighting effects, and most
of its 41 MB is Screen glow's screen capture. How it was measured, why Pulse is light, and how to
check it yourself: **[docs/performance.md](docs/performance.md)**.

---

## Phone remote and Android app

Turn on **Phone remote** (phone button in the title bar), scan the QR code, and your phone
controls everything the window does, on the same Wi-Fi: fans and curves, power modes, lighting,
profiles, settings, plus media controls, lock / sleep / shut down, a full-screen **Display** view
with live temperatures and fps, and alerts.

The **Android app** (`Pulse.apk` in the [release](https://github.com/Akspro2006/pulse/releases/latest))
adds a built-in QR scanner, real phone notifications, keeps the screen on in Display view, and
brings a **home-screen widget** (temperatures, fans, power mode) and a **quick-settings tile** that
switches the laptop's power mode from the notification shade.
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
doesn't write to the embedded controller directly. The NVIDIA overclock is off until you switch it on, goes
through NVIDIA's own driver and leaves voltages and limits alone. The safety guard runs the fans at full if
the CPU or GPU reaches 90° in Custom or Curve mode, and the firmware's own thermal protection
always stays in charge.

**Why does it need administrator rights?** Acer's firmware interface only answers
administrators, and so do Windows' graphics events used for fps.

**Does it work on Windows 10?** It should (Windows 10 1809 or newer); it's developed on Windows 11.

**Does it use the internet?** Not on Windows. On Linux only its updater does, once a day, and you can switch it off. See [Privacy and safety](#privacy-and-safety).

---

## Privacy and safety

- No accounts and no telemetry. On Windows, Pulse never connects to the internet, not even to check for updates.
- On Linux, a separate updater asks GitHub for a newer release once a day. Settings > "Auto-update" switches it off, and installing with `--no-updates` leaves it out.
- The phone remote answers only devices on your local network that know the 128-bit pairing key.
  The setup adds its firewall rules, so Windows never asks: the local subnet is allowed on Private networks only, Public networks are blocked, and uninstalling removes both.
- Screen glow reads a tiny shrunk copy of the screen on the graphics card to pick colours. Nothing is saved or sent.
- The NitroSense key, the shortcuts and "Teach the key" compare key codes only. Typed keys are never recorded.
  The lock key pop-up looks at Caps, Num and Scroll Lock only, and the quick wheel at its own keys while it is open.
  The Typing effect only counts which quarter of the keyboard a press was in, in memory, to light it; which key is never kept, logged or sent.
- On Windows, everything Pulse keeps is in `%APPDATA%\Pulse` (settings, history, which apps drained the battery, log) and `C:\ProgramData\Pulse` (the backup of Acer's app).

---

## Roadmap

Planned or wanted, roughly in order. Details of each, with what's known about the firmware: [docs/models.md](docs/models.md#not-supported-yet-what-it-would-take).

- [ ] Reports from more models (see [Supported laptops](#supported-laptops))
- [ ] First reports of what was written without the laptop at hand: **Turbo, Eco and the Turbo button**, **light bar and lid logo**, **per-key RGB**, **GPU mode**, **NVIDIA overclock**, **USB charging while off** and the **start-up sound**, and the brightness keys on other models
- [ ] **Linux** version: first reports from real laptops (it has every feature, see [Linux](#linux))
- [ ] CPU overclocking on Predators, if someone records what PredatorSense sends
- [ ] Code-signed releases, so there's no "Unknown publisher" (SignPath turned down the first application; Pulse will apply again once it's better known. See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md))

---

## Build from source

These steps are for Windows; for Linux see [docs/linux.md](docs/linux.md).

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
| `src/hw.rs` | Sensors, fans, power modes, keyboard: `hw/win.rs` calls the Acer firmware interface ([docs/firmware.md](docs/firmware.md)), `hw/linux.rs` makes the same calls through Pulse's own driver, or uses acer-wmi ([docs/linux.md](docs/linux.md)) |
| `src/model.rs` | Works out the laptop's keyboard, fans, power modes and Acer app |
| `src/core.rs` | Background loop: sensors, fan curves, safety guard, lighting, profiles |
| `src/glow.rs`, `audio.rs`, `fx.rs`, `media.rs` | Screen glow, Audio, Thermal and Album art lighting |
| `src/wheel.rs` | The quick wheel (`wheel/draw.rs` paints it) |
| `src/mixer.rs` | The effect mixer |
| `src/battery.rs`, `src/sounds.rs` | Battery wear and drain; the charging sounds |
| `src/popups.rs` | The lock key pop-up, and the window's side of those |
| `src/fps.rs` | Frame rate: Windows' DirectX and graphics-kernel events, or the X server's Present events on Linux |
| `src/insights.rs` | Session reports, weekly summary, cooling health |
| `src/keys.rs` | Key hook (NitroSense key, Windows key lock, shortcuts); on Linux a separate key helper (`keys/linux.rs`) |
| `src/desktop.rs` | Linux: the app in front, open windows, and placing the overlay, per desktop |
| `src/sys.rs` | Install, start-up task, uninstall, NitroSense switch-off and restore (`sys/win.rs`); autostart, desktop settings and updates on Linux (`sys/linux.rs`) |
| `src/stats.rs` | CPU / GPU load, clocks, memory, battery (`stats/win.rs`, `stats/linux.rs`) |
| `src/setup.rs`, `src/uninstall.rs` | The setup and uninstall windows (Windows) |
| `src/appinfo.rs` | Apps' names and icons for game profiles: from the exe (`appinfo/win.rs`) or the `.desktop` entry and icon theme (`appinfo/linux.rs`) |
| `src/linux_check.rs` | Linux: the first-start help when the driver or the permissions are missing, and `pulse --check` |
| `src/phone.rs`, `remote.rs`, `phone/index.html` | Phone remote: local web server and the phone page |
| `ui/app.slint` | The window, overlay and setup UI ([Slint](https://slint.dev)) |
| `install.sh` | The one-command Linux install |
| `packaging/linux/` | Linux installer, updater and uninstaller, the kernel driver, services, GNOME extension, menu entry and icons, AppImage entry point |
| `android/` | Android app: a WebView around the phone page, with scanning and notifications |
| `docs/` | Documentation and screenshots |

---

## Contributing

Issues and pull requests are welcome, especially:

- **Model reports**: the `machine:` and `self-check:` lines from the log, and what works.
- Anything from the [Roadmap](#roadmap). [docs/firmware.md](docs/firmware.md) documents the firmware interface.

Please don't post logs from someone else's machine, and check a log for anything personal before sharing it.

## License

Pulse is free software under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only):
you may use, study, change and share it, and anything you share that is built from it must be
under the same licence, with its source. Pulse's interface is made with
[Slint](https://slint.dev), used under its GPL-3.0 licence.

---

Pulse is an independent project, not made or endorsed by Acer. NitroSense, PredatorSense,
AcerSense, Nitro and Predator are trademarks of Acer Inc. Pulse talks to the laptop's firmware
the same way Acer's own apps do; use it at your own risk.
