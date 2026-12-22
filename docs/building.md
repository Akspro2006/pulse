# Building Pulse

For Linux, see [linux.md](linux.md#build).

- [Windows](#windows)
- [While developing](#while-developing)
- [Android app](#android-app)
- [Releases](#releases)
- [How the code is laid out](#how-the-code-is-laid-out)

## Windows

You need Windows 10 or 11 and [Rust](https://rustup.rs) (stable, MSVC toolchain, with the Visual
Studio C++ build tools).

```powershell
git clone https://github.com/Akspro2006/pulse
cd pulse
cargo build --release
```

`target\release\pulse.exe` **is** the setup: run it to install. A release build takes a few minutes.

## While developing

No Acer laptop is needed for most of it: the demo shows made-up readings and touches no hardware.

| | |
|---|---|
| `cargo test` | The tests. Those that need the laptop itself are marked ignored |
| `.\pulse.exe --snapshot demo` | The window with made-up readings; no administrator needed |
| `.\pulse.exe --demo` | The same as a Predator with every light and mode; it stays open |
| `.\pulse.exe --setup-preview`, `--uninstall-preview` | The setup and uninstall windows, changing nothing |
| `$env:PULSE_NO_SETUP=1; .\pulse.exe` | Runs the build where it is (asks for administrator once), taking over from the installed Pulse |
| `$env:PULSE_RENDERER='femtovg'` | Draws with the GPU instead of the software renderer |
| `.\pulse.exe --mem out.txt` | Measures the memory each background part adds |
| `python docs/charts.py` | Draws the graphs in the documentation again |

Pulse for Windows and for Linux come from the same code. Where they differ, a module has a
`win.rs` and a `linux.rs` with the same functions, so a feature is written for both.

## Android app

`android/` needs the Android SDK (build-tools 36, platform 34) and JDK 17. `sh android/build.sh`
builds `android/pulse.apk` with the SDK's tools directly, no Gradle. Release APKs are signed with
a debug key.

## Releases

A version tag (`v1.12.4`) makes GitHub Actions build the
[Windows setup](../.github/workflows/release.yml) and the
[Linux files](../.github/workflows/linux.yml), which are tested first. The files in a release are
the ones built there. The Android app is built by hand.

## How the code is laid out

**The laptop**

| Path | What |
|---|---|
| `src/hw.rs` | Sensors, fans, power modes, keyboard: `hw/win.rs` calls Acer's firmware ([firmware.md](firmware.md)), `hw/linux.rs` makes the same calls through Pulse's driver or the kernel's ([linux.md](linux.md)). `hw/features.rs`: what a model has beyond that |
| `src/model.rs` | Which laptop this is: its keyboard, fans, power modes and Acer app |
| `src/core.rs` | The background loop: sensors, fan curves, safety guard, lighting, profiles |
| `src/learn.rs` | The fan curve that learns |
| `src/acpi.rs`, `keys.rs`, `hold.rs` | The NitroSense key from the firmware; shortcuts and key lock; telling a tap from a hold. On Linux a separate key helper (`keys/linux.rs`) |
| `src/extras.rs`, `gpu.rs` | What only some laptops have: GPU mode, NVIDIA clocks, USB charging, start-up sound |
| `src/lights.rs`, `hid.rs`, `keymap.rs` | Per-key keyboards, light bars and lid logos |
| `src/stats.rs`, `battery.rs`, `fps.rs` | Loads, clocks and memory; battery wear and drain; frame rate |

**Lighting**

| Path | What |
|---|---|
| `src/fx.rs`, `glow.rs`, `audio.rs`, `media.rs` | The effects Pulse draws; Screen glow; Audio; what's playing |
| `src/keyart.rs`, `keyshow.rs`, `barart.rs` | The effects key by key; the six only for per-key keyboards; those for the light bar and logo |
| `src/custom.rs`, `maker.rs`, `mixer.rs` | Effects people make, the maker and sharing; the mix |
| `src/gamekeys.rs` | The keys a game is played with |

**The app**

| Path | What |
|---|---|
| `src/main.rs` | Start-up, window, tray, overlay |
| `ui/app.slint` | All of the interface, in [Slint](https://slint.dev) |
| `src/machine.rs` | The parts of the laptop's picture that are painted once and kept |
| `src/wheel.rs` | The quick wheel (`wheel/draw.rs` paints it) |
| `src/popups.rs`, `sounds.rs` | The lock key pop-up; the charging sounds |
| `src/settings.rs` | What Pulse remembers |
| `src/insights.rs` | Session reports, weekly summary, cooling health |
| `src/actions.rs`, `notify.rs`, `appinfo.rs` | Game boost and power actions; noticing notifications; apps' names and icons |
| `src/phone.rs`, `remote.rs`, `phone/index.html` | The phone remote: the web server and the page |
| `src/sys.rs`, `setup.rs`, `uninstall.rs` | Installing, start-up, switching Acer's app off and back on |
| `src/linux_app.rs`, `linux_check.rs`, `desktop.rs` | Linux: one Pulse at a time, the first-start help, and the desktops |
| `android/` | The Android app: the phone page, with scanning, notifications, widget and tile |
| `install.sh`, `packaging/linux/` | The one-command Linux install; installer, updater, kernel driver, services |
