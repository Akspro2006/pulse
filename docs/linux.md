# Pulse on Linux

> **Untested.** Nobody working on Pulse has run it on Linux hardware yet. The Linux backend was
> written from the kernel sources and the RGB module's code, and it is checked to compile for
> `x86_64-unknown-linux-gnu`, but it has never run on a laptop. If you try it, please report
> what happens (see [Reporting](#reporting)).

Pulse on Linux controls the same Acer gaming laptops (Nitro, Nitro V, Predator, ALG) through what
the Linux kernel offers, instead of calling the firmware itself as it does on Windows. So what
works depends on your **kernel version**, your **model**, and one **optional out-of-tree module**
for keyboard colours.

- [What Linux offers for these laptops](#what-linux-offers-for-these-laptops)
- [What Pulse does on Linux](#what-pulse-does-on-linux)
- [Download](#download)
- [Build](#build)
- [Install and permissions](#install-and-permissions)
- [First start: the help sheet](#first-start-the-help-sheet)
- [Start at sign-in](#start-at-sign-in)
- [Keyboard colours: the gkbbl module](#keyboard-colours-the-gkbbl-module)
- [Troubleshooting](#troubleshooting)
- [Reporting](#reporting)

---

## What Linux offers for these laptops

### Mainline `acer-wmi` driver

The kernel's own `acer-wmi` driver talks to the same `AcerGamingFunction` WMI interface Pulse uses
on Windows (see [firmware.md](firmware.md)). Gaming features are switched on per model by a DMI
quirk table, or by the `predator_v4` module option. The versions below were checked against
the commit history of `drivers/platform/x86/acer-wmi.c` in Linus Torvalds' tree (the first
release tag that contains each change).

| Feature | Since | Where it shows up | Notes |
|---|---|---|---|
| Power modes (platform profile) on PHN16-71 | 6.8 | `/sys/firmware/acpi/platform_profile` | First gaming-laptop support. The mode key cycles the profile. |
| `predator_v4` module option | 6.9 (also backported to 6.8.x) | `acer_wmi.predator_v4=1` | Turns on power modes and sensors for laptops not in the quirk table. **It replaces the model's own quirk**, so on a model that is in the table it drops anything extra the table gives, such as fan control. |
| Proper hwmon: temperatures and fan rpm | 6.14 | hwmon device named `acer` | `temp1_input` CPU, `temp2_input` GPU, `temp3_input` system (millidegrees C); `fan1_input` CPU, `fan2_input` GPU (rpm). Only sensors the firmware reports are created. |
| **Nitro AN515-58** in the quirk table | 6.14 | | Sensors and power modes without `predator_v4`. |
| Platform profile class device | 6.14 | `/sys/class/platform-profile/platform-profile-N/` (`name` = `acer-wmi`) | Same profile as the legacy file, per driver. |
| Profile choices from the model list, not the firmware bitmap | 6.17 | | All five profiles listed (see below). |
| **Fan control** | 6.19 | `pwm1`, `pwm2`, `pwm1_enable`, `pwm2_enable` on the `acer` hwmon device | Only on models whose quirk sets it: PH16-72, PHN16-72, PT14-51, and the AN515-58 (also 6.19). Coming in 7.4 (release candidates in December 2026): Nitro ANV15-51 and AN16-41. There is **no** module option to force it. |
| Mode key 0x4 cycles the profile on Nitro models | 7.4 (release candidates) | | Some Nitro models (e.g. AN16-41) report their mode key as 0x4, which did nothing on models without a Turbo LED before this. |

**Power profiles.** The driver maps the firmware's modes to these names:

| Profile name | Firmware mode | Pulse shows |
|---|---|---|
| `low-power` | Eco (6) | Quiet |
| `quiet` | Quiet (0) | Quiet |
| `balanced` | Balanced (1) | Balanced |
| `balanced-performance` | Performance (4), what NitroSense calls Performance | **Performance** (what Pulse sets) |
| `performance` | Turbo (5) | Performance |

**Fan control.** `pwmN` is 0..255 (the driver scales it to the firmware's 0..100 %). `pwmN_enable`:
`0` = full speed (the firmware's Turbo / Max fan mode), `1` = manual (the `pwmN` value),
`2` = automatic. Fan 1 is the CPU fan, fan 2 the GPU fan.

**The NitroSense / PredatorSense key** belongs to the kernel driver. It cycles the power mode
(key code 5 since 6.8; key code 4 on Nitro models from 7.4), or toggles Turbo on models with a
Turbo LED. It doesn't reach programs as a key press, so Pulse can't
open its window with it on Linux. Pulse follows the power mode the key sets.

**Keyboard colours:** mainline `acer-wmi` has **none**: no four-zone RGB, no effects, no
brightness. That needs the out-of-tree module below.

### Out-of-tree: `acer-predator-turbo-and-rgb-keyboard-linux-module`

[github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module)
is a patched copy of `acer-wmi` (module name `facer`) that adds two character devices:

| Device | Write | What it does |
|---|---|---|
| `/dev/acer-gkbbl-0` | exactly 16 bytes: `[0]` mode (0 static, 1 breathing, 2 neon, 3 wave, 4 shifting, 5 zoom), `[1]` speed 1..9, `[2]` brightness 0..100, `[3]` 8 for wave else 0, `[4]` direction (1 right-to-left, 2 left-to-right), `[5..7]` red, green, blue, `[9]` = 1 | Keyboard effect and brightness (the firmware's `SetGamingKBBacklight`) |
| `/dev/acer-gkbbl-static-0` | exactly 4 bytes: zone bit (`0x01` leftmost ... `0x08` rightmost), red, green, blue | One zone's colour (the firmware's `SetGamingRGBKB`) |

These are the same bytes Pulse sends through WMI on Windows, so every lighting effect Pulse drives
itself (Static, the firmware effects, Thermal) works the same way.

Things to know about it:

- It **replaces** `acer-wmi`: its installer unloads `acer_wmi` and loads `facer`. Being a fork, it
  only has what mainline had when it was forked plus its own additions. It registers its own
  platform profile on 6.14+, but it may not have mainline's newer hwmon or fan control. Check
  what your kernel and the module each give before choosing. Pulse uses whatever is there.
- It is built against your kernel's headers (DKMS-style), and needs signing with Secure Boot on.
- It has its own Turbo handling for Predator models. It has no custom fan speeds.

### Other projects

[Linuwu-Sense](https://github.com/0x7375646F/Linuwu-Sense) is another out-of-tree `acer-wmi`
replacement for Nitro and Predator laptops. It exposes fan speed, keyboard and battery settings
under its own sysfs paths. Pulse doesn't use it: its paths differ between forks, and its formats
couldn't be verified for this release.

---

## What Pulse does on Linux

| Feature | Linux | Needs |
|---|---|---|
| CPU / GPU / system temperature, fan rpm | Yes | Linux 6.14+ (`acer` hwmon). Older kernels: CPU temperature from `coretemp` / `k10temp`, GPU from `amdgpu` / `nouveau`; no fan rpm. |
| Power modes: Quiet, Balanced, Performance | Yes | A platform profile from acer-wmi (6.8+ on the first models, 6.14+ on the AN515-58, or `predator_v4=1`) |
| Performance only on the charger, follows the mode key | Yes | |
| Fan modes: Auto, Max, Custom, Curve, and the safety guard | Yes, where the kernel allows | Linux 6.19+ on a model with fan control (see above). Otherwise the fan switch is greyed out and the laptop runs its fans itself. |
| Keyboard: Static zones, Breathing, Neon, Wave, Shifting, Zoom, Thermal | Yes | The gkbbl module (`/dev/acer-gkbbl-*`) |
| Temperature alert (red keyboard flash) | Yes | The gkbbl module |
| CPU / GPU load and clocks, memory, battery | Yes | NVIDIA: `libnvidia-ml.so.1` (comes with the driver). AMD: `amdgpu`. Read only while the GPU is awake. |
| History, session reports' temperatures, cooling health | Yes | |
| Phone remote | Yes | Allow TCP port 47821 from your home network in your firewall (e.g. `sudo ufw allow from 192.168.0.0/16 to any port 47821 proto tcp`) |
| Tray icon | Yes | A tray that supports StatusNotifierItem (KDE, most others; GNOME needs the AppIndicator extension) |
| Start at sign-in | Yes | Autostart entry or systemd user unit |
| Screen glow, Audio, Album art lighting | **Hidden** | Screen and audio capture need per-desktop portals (Wayland asks every time) |
| In-game overlay, frame rate | **Hidden** | Needs a click-through, never-focused window and frame timing (Windows: ETW) |
| Game profiles, game boost | **Hidden** | Linux desktops don't tell other programs which window is in front. (The part that names apps is ready: Pulse reads an app's name and icon from its `.desktop` entry and the icon theme, PNG icons only.) |
| NitroSense key opens Pulse | **Hidden** | The kernel driver owns the key |
| Switch off Acer's app | **Hidden** | There is no Acer app on Linux |
| Windows power slider sync, Sticky Keys, Windows key lock, audio app button | **Hidden** | Windows features |
| Backlight off when idle | **Hidden** | Would need reading input devices; Pulse doesn't read your keyboard |
| Notification flash | **Hidden** | No cross-desktop notification hook yet |

Pulse greys out or hides each of these the same way it hides features a model doesn't have.
The Settings tab names anything the hardware has but Pulse isn't allowed to change yet (for
example "Pulse can't change the fans, power modes: install its udev rule").

Settings and the log are in `~/.config/pulse-acer/` (`settings.json`, `pulse.log`). The name
isn't `~/.config/pulse` because PulseAudio uses that folder.

Pulse's window has the app id `pulse-acer`, the name of its menu entry, so docks and task
switchers show its name and icon.

---

## Download

Every push to the `linux-support` branch is built on GitHub Actions (Ubuntu 22.04, so it runs
on distributions with glibc 2.35 or newer). Open the latest **Linux build** run under the
repository's Actions tab; its `pulse-linux-x86_64` artifact holds both downloads:

| File | Use it to |
|---|---|
| `pulse-linux-x86_64.tar.gz` | Install Pulse: unpack it, then run `sudo ./install.sh` in the folder |
| `Pulse-x86_64.AppImage` | Run Pulse without installing it: `chmod +x Pulse-x86_64.AppImage`, then start it. It needs FUSE 2 (`libfuse2` on Debian / Ubuntu); without it, start it with `--appimage-extract-and-run`. |

Both hold the same program. It links only against glibc and fontconfig and loads the X11 or
Wayland libraries every desktop has, so nothing else needs installing.

The build also starts the program on a virtual screen and saves a picture of each page (the
`screenshots` artifact), which shows it runs. It has no Acer laptop, so those pictures use
sample readings.

---

## Build

Needs Rust (stable) and a C toolchain, plus the development files Slint's window system needs:
fontconfig, xkbcommon, and Wayland and X11 libraries.

```sh
# Debian / Ubuntu
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev
# Fedora
sudo dnf install gcc pkgconf-pkg-config fontconfig-devel libxkbcommon-devel wayland-devel libX11-devel
# Arch
sudo pacman -S base-devel fontconfig libxkbcommon wayland libx11

git clone https://github.com/Akspro2006/pulse
cd pulse
cargo build --release
```

The program is `target/release/pulse`. To try it without installing: `./target/release/pulse`.
It reads the sensors without any setup, but changing modes needs the permissions below.
`./target/release/pulse --snapshot demo` shows the window with made-up readings, with no Acer
laptop needed.

---

## Install and permissions

Pulse never needs to run as root. The fans, power mode and keyboard are plain files in `/sys`
and `/dev`. A udev rule gives a group, `pulse-acer`, write access to **exactly those files**, and
your account joins that group. One script, `install.sh`, sets this up; run it with `sudo` from
your own account (it adds that account to the group).

| You have | Run |
|---|---|
| The tarball, unpacked | `sudo ./install.sh` in the unpacked folder |
| The AppImage, and want Pulse installed | `sudo ./Pulse-x86_64.AppImage --install` |
| The AppImage, and want to keep running it from where it is | `sudo ./Pulse-x86_64.AppImage --install-permissions` |
| A source checkout | `cargo build --release` (as yourself), then `sudo packaging/linux/install.sh` |

`--install-permissions` (and `install.sh --perms-only`) installs only the first three rows
below: the rule, its helper and the group.

| File | What |
|---|---|
| `/etc/udev/rules.d/60-pulse-acer.rules` | Runs the helper below when acer-wmi starts, and gives the gkbbl devices to the group |
| `/usr/local/lib/pulse-acer/pulse-acer-perms` | Gives the `pulse-acer` group write access to `pwm1`, `pwm1_enable`, `pwm2`, `pwm2_enable` of the `acer` hwmon device and to acer-wmi's platform profile |
| the `pulse-acer` group | Created, and your account added to it |
| `/usr/local/bin/pulse` | Pulse |
| `/usr/local/share/applications/pulse-acer.desktop` | "Pulse" in the app menu |
| `/usr/local/share/icons/hicolor/{48x48,64x64,128x128,256x256}/apps/pulse-acer.png` | Its icon |
| `/usr/local/lib/systemd/user/pulse-acer.service` | Optional user service (see below) |

The script applies the rule at once (no reboot). **Sign out and back in once** so your session
has the group. To remove everything again: `sudo ./uninstall.sh` (tarball),
`sudo ./Pulse-x86_64.AppImage --uninstall`, or `sudo packaging/linux/uninstall.sh`. Your
settings in `~/.config/pulse-acer` stay.

Why not polkit? polkit is for running one privileged action on request. Pulse writes these files
up to every second (fan curves, lighting effects), so a group with access to just these files is
simpler and safer than a privileged helper.

---

## First start: the help sheet

When Pulse starts and can't control the laptop yet, it opens its window with a sheet that says
why, and gives the one command that fixes it, with a Copy button. The same text goes to the
terminal and the log (`first-run help:`). It comes back each start until the problem is gone.

| Pulse finds | The sheet says | Command |
|---|---|---|
| No `acer` hwmon device, no acer-wmi platform profile and no gkbbl device, on a kernel older than 6.14 | Update the kernel: sensors need 6.14, power modes 6.8, fan control 6.19 | `uname -r` |
| The same, with the `acer_wmi` (or `facer`) module not loaded | Load the module | `sudo modprobe acer_wmi` |
| The same, with the module loaded | The model isn't in acer-wmi's list; `acer_wmi.predator_v4=1` may help (see above) | `cat /sys/class/dmi/id/product_name; uname -r` |
| Files it can't write, and no `pulse-acer` group | Run the installer | `sudo .../install.sh`, or the AppImage's `--install-permissions`, for the copy that is running |
| Files it can't write, and you aren't in the group | Join the group, sign out and in | `sudo usermod -aG pulse-acer <you>` |
| You're in the group, but this session started before you joined | Sign out and back in | |
| Your session has the group, but the files weren't handed over | Run the helper (or restart) | `sudo /usr/local/lib/pulse-acer/pulse-acer-perms` |

A keyboard without the gkbbl module is not on this list: the Lighting tab explains that one.

---

## Start at sign-in

Either one, not both:

- **Pulse's own switch** (Settings, "Start at sign-in") writes
  `~/.config/autostart/pulse-acer.desktop`. It starts `pulse --tray` when you sign in to any
  desktop that follows the XDG autostart spec. Run from the AppImage, the entry starts the
  AppImage file, so keep it where it is.
- **The systemd user unit**: `systemctl --user enable --now pulse-acer.service`. It also restarts
  Pulse if it crashes. When the unit is installed, Pulse's switch enables and disables the unit
  instead of writing an autostart entry, so Pulse never starts twice.

Starting Pulse again while it runs (from the menu, say) opens the running Pulse's window. The two
copies talk over a socket in `$XDG_RUNTIME_DIR`.

---

## Keyboard colours: the gkbbl module

1. Install the module following its README (it builds against your kernel headers, and unloads
   `acer_wmi` in favour of `facer`).
2. Check that `/dev/acer-gkbbl-0` and `/dev/acer-gkbbl-static-0` exist.
3. If Pulse is already installed, run the installer again (or
   `sudo udevadm trigger --sysname-match='acer-gkbbl*'`) so the devices get the group.
4. Restart Pulse. The Lighting tab now shows the effects.

Without the module, the Lighting tab says Pulse can't reach the keyboard, and the Fn backlight
keys keep working as usual.

---

## Troubleshooting

| Problem | Check |
|---|---|
| "Pulse can't find your laptop's Acer controls" (help sheet), or "Acer gaming controls not found" (Settings) | `ls /sys/class/hwmon/*/name` and `cat` them: one should say `acer`. If none does, your kernel is older than 6.14 or your model isn't in acer-wmi's list. Try `acer_wmi.predator_v4=1` on the kernel command line, but not on a model that is already listed (see above). |
| "One step left", "Sign out and back in" (help sheet), or "Pulse can't change the ..." (Settings) | The udev rule isn't active yet, or your session doesn't have the group: run `id` and look for `pulse-acer`, sign out and in, then `sudo /usr/local/lib/pulse-acer/pulse-acer-perms`. |
| Fan switch greyed out | No `pwm1_enable` in the `acer` hwmon folder: needs Linux 6.19+ and a model with fan control in acer-wmi. |
| Power mode jumps back | Something else manages the profile too (power-profiles-daemon, tuned, TLP). Pulse and they share the same setting; the last one to write wins. |
| No tray icon on GNOME | Install the AppIndicator / KStatusNotifierItem extension. |
| The AppImage doesn't start | `chmod +x` it. "FUSE" errors: install `libfuse2` (Debian / Ubuntu: `sudo apt install libfuse2`; on 24.04 `libfuse2t64`), or start it with `--appimage-extract-and-run`. |
| The log | `~/.config/pulse-acer/pulse.log`: the `linux:` line lists what Pulse found, the `machine:` line what it decided. |

---

## Reporting

Please open an issue at [github.com/Akspro2006/pulse/issues](https://github.com/Akspro2006/pulse/issues) with:

- your model (`cat /sys/class/dmi/id/product_name`) and kernel (`uname -r`);
- the `linux:`, `machine:` and `self-check:` lines from `~/.config/pulse-acer/pulse.log`;
- what works and what doesn't.

Check a log for anything personal before posting it.
