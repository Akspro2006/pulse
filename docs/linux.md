# Pulse on Linux

> **Tried on one Acer laptop so far.** Pulse for Linux has every feature of the Windows version.
> Everything that doesn't need the laptop itself is tested automatically on each change
> (see [What is tested](#what-is-tested)). The parts that talk to the laptop (fans, power modes,
> keyboard lighting, the NitroSense key) send the same firmware calls as Pulse on Windows. The first
> try on a laptop found that Pulse didn't start by itself, that the NitroSense key did nothing and
> that Eco and Turbo showed on a Nitro without them; the fixes still have to be confirmed on a laptop.
> If you try it, please [report](#reporting) what happens.

- [Install](#install)
- [Updates](#updates)
- [What Pulse does on Linux](#what-pulse-does-on-linux)
- [What each part needs](#what-each-part-needs)
- [Pulse's driver](#pulses-driver)
- [The key helper](#the-key-helper)
- [The graphics clock service](#the-graphics-clock-service)
- [Wayland](#wayland)
- [What gets installed](#what-gets-installed)
- [First start: the help sheet](#first-start-the-help-sheet)
- [Start at sign-in](#start-at-sign-in)
- [Build](#build)
- [What is tested](#what-is-tested)
- [Troubleshooting](#troubleshooting)
- [What the kernel offers by itself](#what-the-kernel-offers-by-itself)
- [Reporting](#reporting)

---

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/Akspro2006/pulse/main/install.sh | sh
```

Run it from your own account; it asks for your password through `sudo`. Then **restart the laptop
once**: Pulse starts in the tray when you sign in, and the NitroSense key opens it. (You can also
open **Pulse** from the app menu right away; only the GNOME extension needs the restart.)

It downloads the latest release, checks it against the checksum published with it, installs the
few packages Pulse uses, builds [Pulse's driver](#pulses-driver) for your kernel and puts
everything in place ([list](#what-gets-installed)). It works on 64-bit Intel and AMD PCs with
glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later, Arch, openSUSE Tumbleweed).

You can read [the script](../install.sh) and [the installer it runs](../packaging/linux/install.sh)
first. Options go after `sh -s --`, for example `... | sh -s -- --no-updates`:

| Option | What |
|---|---|
| `--no-updates` | Don't set up auto-update |
| `--no-driver` | Don't build Pulse's driver |
| `--no-deps` | Don't install packages |
| `--no-autostart` | Don't start Pulse at sign-in |

To remove Pulse: `sudo /usr/local/lib/pulse-acer/uninstall.sh`. Your settings in
`~/.config/pulse-acer` stay.

**Other ways.** Each release also has `pulse-linux-x86_64.tar.gz` (unpack it and run
`sudo ./install.sh`) and `Pulse-x86_64.AppImage`, which runs without being installed.
`sudo ./Pulse-x86_64.AppImage --install` installs it properly; `--install-permissions` sets up only
the permissions and the driver. An AppImage that isn't installed has no key helper and no
auto-update.

---

## Updates

An installed Pulse looks for a new release once a day and installs it, driver included. A
running Pulse switches to the new version by itself once its window is closed and no game
profile is on.

- **Switch it off or on**: "Auto-update" at the bottom of Pulse's Settings. Switching it on also
  checks at once.
- **By hand**: `sudo /usr/local/lib/pulse-acer/pulse-acer-update`, or the install command again.
- **What it did**: `journalctl -u pulse-acer-update`.

It is a systemd timer (`pulse-acer-update.timer`) running as root, because Pulse itself has no
right to replace its own program. A download is only installed if it matches the release's
SHA-256 checksum. That protects against broken or altered downloads. It is not a signature:
someone who took over the project's GitHub account could publish both. If you would rather decide
on each update yourself, switch it off.

---

## What Pulse does on Linux

Everything the Windows version does. Where Linux works differently:

| Feature | On Linux |
|---|---|
| Fans, fan curves, safety guard, sensors | The same firmware calls, through [Pulse's driver](#pulses-driver) |
| Power modes | Through the kernel's platform profile, so the desktop's power slider and Pulse agree; through Pulse's driver where the kernel has none |
| Keyboard lighting, all effects | The same firmware calls, through Pulse's driver |
| Screen glow | X11: reads the screen directly. Wayland: the desktop asks once whether Pulse may see the screen |
| Audio, Album art, Typing, App colours, your own effects, Mix and the rest | The same |
| Learning fan curve, night lighting, battery page | The same; the battery's list goes by the processor only |
| Charging sounds | The same; the desktop's own plug sounds are switched off for your account while they're on |
| The NitroSense / PredatorSense key opens Pulse | The kernel takes this key and switches the power mode with it. Pulse notices, puts the mode back and opens. Turn "key opens Pulse" off in Settings to keep the kernel's behaviour. It needs a kernel that switches modes with the key on your model ([list](#what-the-kernel-offers-by-itself)) |
| Game profiles, game boost, session reports, app names and icons | The same. Windows games (Proton, Wine) go by their own `.exe` |
| fps and 1 % low | Games on X11 or XWayland, which covers nearly all, Proton included. Not games that draw straight to Wayland, nor OpenGL with NVIDIA's driver on an X11 session |
| In-game overlay, quick panel, quick wheel, lock key pop-up | The same; on Wayland they need XWayland, which every big desktop has |
| Ctrl+Alt+P / E / K / W / O | The same, but the app in front gets the key press too |
| Super and menu key lock, backlight off when idle | The same, through [the key helper](#the-key-helper) |
| Notification flash | Any notification an app sends to the desktop |
| Sticky Keys shortcut | GNOME, KDE, Cinnamon, MATE; hidden elsewhere |
| Match the desktop's power mode | GNOME's and KDE's slider (power-profiles-daemon or tuned) |
| The NitroSense key | A tap opens Pulse, holding it opens the quick wheel. It comes as a key press, `KEY_PROG1`, which the installer names on every Nitro and Predator, and [through the kernel](#what-the-kernel-offers-by-itself) |
| Fn + keyboard light follows in the app | The installer names these keys for every Nitro and Predator (systemd knows only three models). Others can be taught |
| Turbo and Eco | Only where the firmware lists them, through the kernel's `performance` and `low-power` profiles. The kernel handles the Turbo button itself; Pulse follows |
| GPU mode, USB charging while off, start-up sound | The same firmware calls, through Pulse's driver |
| Per-key keyboards, light bars, lid logo | The same; the installer opens only their lighting devices to Pulse, never the one with typed keys |
| NVIDIA overclock | Through NVIDIA's own driver, by [a small service](#the-graphics-clock-service) |
| Audio button | Opens the desktop's sound settings |
| Phone remote | The same. Allow TCP port 47821 from your home network if you use a firewall, e.g. `sudo ufw allow from 192.168.0.0/16 to any port 47821 proto tcp` |
| Phone: lock, sleep, shut down, screen off | The same; screen off works on X11, GNOME, KDE, Hyprland and Sway |
| Switching off Acer's app | There is none on Linux |

Settings and the log are in `~/.config/pulse-acer/` (not `~/.config/pulse`, which is PulseAudio's).

---

## What each part needs

The installer takes care of these on Debian, Ubuntu, Fedora, Arch, openSUSE and their relatives.
On others, and on image-based systems (Silverblue, Bazzite), install them your system's way.

| For | Needs | Debian / Ubuntu | Fedora | Arch |
|---|---|---|---|---|
| Audio lighting, volume, microphone layer | `parec`, `pactl` (they work with PipeWire too) | `pulseaudio-utils` | `pulseaudio-utils` | `libpulse` |
| Screen glow on Wayland | `gst-launch-1.0` with the PipeWire plugin | `gstreamer1.0-tools` `gstreamer1.0-plugins-base` `gstreamer1.0-pipewire` | `gstreamer1` `gstreamer1-plugins-base` `pipewire-gstreamer` | `gstreamer` `gst-plugins-base` `gst-plugin-pipewire` |
| Pulse's driver | DKMS and your kernel's headers | `dkms` `linux-headers-generic` | `dkms` `kernel-devel` | `dkms` `linux-headers` |
| Shortcuts, Typing, key lock, auto-update | systemd | | | |
| Tray icon | A tray for StatusNotifierItem; GNOME needs the AppIndicator extension | | | |

---

## Pulse's driver

The kernel's own `acer-wmi` driver covers only some models and has no keyboard colours. So Pulse
brings a small kernel driver, [`pulse_acer`](../packaging/linux/driver/pulse_acer.c) (about 200
lines). It adds one device, `/dev/pulse-acer`, that passes a fixed list of calls to the laptop's
firmware: read the sensors, read and set the fans, the power mode, the lighting, the GPU mode, the
start-up sound and USB charging while off, each only with the values it knows.
Anything else is refused by the driver itself. It works next to `acer-wmi` and changes nothing
about it. Only the `pulse-acer` group can open the device.

DKMS builds it for your kernel and again after each kernel update. The build log is
`/usr/local/lib/pulse-acer/driver.log`.

**Secure Boot.** With Secure Boot on, the laptop only loads drivers signed with a key it knows.
DKMS signs the driver with a key made on your machine, which has to be enrolled once. The
installer prints the command: `sudo mokutil --import ...`. Choose a password, restart, pick
**Enroll MOK** on the blue screen and enter it.

**Without the driver** Pulse uses what the kernel offers by itself
([below](#what-the-kernel-offers-by-itself)), and keyboard colours through
[JafarAkhondali's module](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module)
if that is installed. Each control that isn't there is greyed out, and Pulse says why.

---

## The key helper

The shortcuts, the Typing effect, the Super-key lock and "off when idle" need to know about key
presses. On Linux a program can only see them with rights that would let it read everything you
type. Pulse doesn't take those rights. A separate system service, `pulse-acer-keys`, watches the
keyboard and tells Pulse only:

- that one of Pulse's shortcuts was pressed;
- while the Typing effect runs, which **quarter of the keyboard** a key was in;
- that something was pressed or moved, at most twice a second;
- that the keyboard light's own Fn keys were pressed;
- while "Teach the key" listens, the code of a special key. Letters, digits, Enter, arrows and
  the like never count.

Nothing you type is kept, logged or passed on. The service has no network and no access to your
files, and only the `pulse-acer` group can connect to it. Any program you run could connect too,
and would learn the same five things and no more.

---

## The graphics clock service

NVIDIA's driver takes clock offsets from root only. When you switch the overclock on, Pulse writes
two numbers to `/var/lib/pulse-acer/gpu-clock`; the system service `pulse-acer-gpu` reads them, holds
them inside Pulse's limits (+200 / +600 MHz) and the driver's own, sets them and ends. It has no network, no access to
your files, and does nothing else. It doesn't run at all while the overclock is off.

---

## Wayland

- **Pulse's own windows** go through XWayland, because Wayland lets no program place its window,
  which the overlay and the quick panel need. `PULSE_WAYLAND=1 pulse` uses Wayland directly,
  without those two.
- **Which app is in front** comes from the desktop: KDE Plasma (a small script Pulse gives KWin
  while it runs), Sway and Hyprland (their own sockets), GNOME (the "Pulse" shell extension the
  installer adds, for GNOME 45 and newer; it starts working after you sign out and in). On other
  Wayland desktops Pulse sees only X11 apps, which includes nearly all games.
- **Screen glow** uses the desktop's screen sharing: it asks once and shows its sharing icon
  while the effect runs. If you said no, choose Screen glow again to be asked again.

---

## What gets installed

| File | What |
|---|---|
| `/usr/local/bin/pulse` | Pulse. It runs as you, never as root |
| `/usr/local/share/applications/pulse-acer.desktop`, icons | "Pulse" in the app menu |
| the `pulse-acer` group | Created, and your account added to it |
| `/etc/udev/rules.d/60-pulse-acer.rules`, `/usr/local/lib/pulse-acer/pulse-acer-perms` | Give the group access to Pulse's driver, the power mode, the kernel's fan files and the USB lights of Predators, and nothing else |
| `/etc/udev/hwdb.d/61-pulse-acer.hwdb` | Names the NitroSense key and the keyboard light keys |
| `pulse-acer-gpu.service`, `.path` | The graphics clock service |
| `/usr/src/pulse-acer-1.1`, `/etc/modules-load.d/pulse-acer.conf` | Pulse's driver, through DKMS |
| `pulse-acer-keys.service`, `/etc/modules-load.d/pulse-acer-keys.conf` | The key helper |
| `pulse-acer-update.service`, `.timer`, `.path`, `/usr/local/lib/pulse-acer/pulse-acer-update` | Auto-update |
| `/var/lib/pulse-acer` | The auto-update switch |
| `/usr/local/share/gnome-shell/extensions/pulse-acer@akspro2006.github.io` | The GNOME extension (does nothing on other desktops) |
| `/usr/local/lib/systemd/user/pulse-acer.service` | Optional: starts Pulse under window managers |
| `~/.config/autostart/pulse-acer.desktop` | Starts Pulse at sign-in |

---

## First start: the help sheet

When Pulse starts and can't control the laptop yet, its window opens with a sheet that says why
and gives the one command that fixes it, with a Copy button. The same text goes to the terminal
and the log. It comes back each start until the problem is gone.

| Pulse finds | The sheet says |
|---|---|
| No way to the laptop's controls | Load Pulse's driver, or run the installer |
| Controls it can't write to, and no `pulse-acer` group | Run the installer |
| Controls it can't write to, and you aren't in the group | Join the group, restart |
| You're in the group, but this session is older | Restart. (The installed Pulse normally gets around this by itself, through `sg`) |
| Your session has the group, but the files weren't handed over | Run the permissions helper, or restart |

---

## Start at sign-in

The installer switches it on, as the setup on Windows does. Settings, "Start at sign-in", switches
it off and on.

- **On a desktop** (GNOME, KDE, Cinnamon, Xfce, MATE, LXQt, Budgie and so on) it is the entry
  `~/.config/autostart/pulse-acer.desktop`, which starts `pulse --tray`. Run from the AppImage, the
  entry starts the AppImage file, so keep it where it is.
- **Under a window manager** (Sway, Hyprland, i3) nothing starts such entries. If your session
  tells systemd when it is up (`systemctl --user is-active graphical-session.target`), Pulse's
  switch uses the systemd user unit `pulse-acer.service` instead. If not, add `pulse --tray` to the
  window manager's own config, for example `exec pulse --tray` in Sway's and i3's.

At sign-in Pulse is often up before the desktop's tray is. It waits for the tray, then shows its
icon. If the installed Pulse crashes, it starts again after five seconds.

Starting Pulse again while it runs (from the menu, say) opens the running Pulse's window. The two
copies talk over a socket in `$XDG_RUNTIME_DIR`.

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
Controlling the laptop needs the permissions: `sudo packaging/linux/install.sh` installs your build with them.
`./target/release/pulse --snapshot demo` shows the window with made-up readings, with no Acer
laptop needed.

Your own build doesn't update itself.

---

## What is tested

On GitHub's Ubuntu machines, for every change
([workflow](../.github/workflows/linux.yml)):

| Tested | How |
|---|---|
| Start at sign-in, the tray icon with a tray that starts late, the group right after installing | Run for real |
| The install command, a damaged download, the updater, the uninstall | Run for real |
| The driver builds and installs | Through DKMS on two kernels. The machine has no Acer firmware, so its calls are not run |
| The graphics clock service | Asked for clocks and for nonsense; the machine has no NVIDIA GPU |
| Shortcuts, Typing zones, what the key helper says and to whom | A virtual keyboard; the service as installed |
| Screen glow, app in front, overlay position and click-through, fps, closing a window | A real X server and window manager |
| Audio, volume, now playing and cover colours, notifications | A sound server, a stand-in player and notification |
| App in front on Wayland | Sway, KDE Plasma and GNOME, without a screen |

**Never tested here**: anything on an Acer laptop, Hyprland, the desktops' screen-sharing question,
the Super-key lock on a real keyboard, Secure Boot, and distributions other than Ubuntu.

---

## Troubleshooting

`pulse --check` prints what each part of Pulse sees, and changes nothing.

| What you see | What to do |
|---|---|
| "Pulse can't change the ..." | Your session may not have the group yet: run `id` and look for `pulse-acer`, then restart the laptop |
| The NitroSense key does nothing | Restart once after installing. Then `sudo evtest`, choose the built-in keyboard and press it: `KEY_PROG1` should show. If it does and Pulse still stays shut, `systemctl status pulse-acer-keys`; if not, please [report](#reporting) your model |
| Eco or Turbo shows, but your laptop has none | Pulse can't ask the firmware without [its driver](#pulses-driver): see "greyed out" below |
| Fans or keyboard greyed out | Pulse's driver isn't loaded: `sudo modprobe pulse_acer` says why. "Key was rejected": see [Secure Boot](#pulses-driver) |
| The driver didn't build | Read `/usr/local/lib/pulse-acer/driver.log`. Usually the headers for the running kernel are missing: update, restart, run the install command again |
| Shortcuts or Typing do nothing | `systemctl status pulse-acer-keys` |
| Audio lighting stays dark | `pactl info` must work; see [What each part needs](#what-each-part-needs) |
| Screen glow stays dark on Wayland | Choose the effect again and allow the screen. `gst-inspect-1.0 pipewiresrc` must find the plugin |
| Game profiles don't switch on GNOME | Sign out and in after installing, then `gnome-extensions info pulse-acer@akspro2006.github.io` |
| Power mode jumps back | Another program manages it too (TLP, auto-cpufreq). Pulse notices the desktop's own service and stops touching its slider |
| No tray icon on GNOME | Install the AppIndicator / KStatusNotifierItem extension. |
| The AppImage doesn't start | `chmod +x` it. "FUSE" errors: install `libfuse2` (Debian / Ubuntu: `sudo apt install libfuse2`; on 24.04 `libfuse2t64`), or start it with `--appimage-extract-and-run`. |
| The log | `~/.config/pulse-acer/pulse.log` |

---

## What the kernel offers by itself

What Pulse uses when its own driver isn't installed. The kernel's own `acer-wmi` driver talks to the same `AcerGamingFunction` WMI interface Pulse uses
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
| `low-power` | Eco (6) | Eco |
| `quiet` | Quiet (0) | Quiet |
| `balanced` | Balanced (1) | Balanced |
| `balanced-performance` | Performance (4), what NitroSense calls Performance | **Performance** (what Pulse sets) |
| `performance` | Turbo (5) | Turbo |

The names say little about the laptop: kernels before 6.14 and from 6.17 on offer all five on every
Nitro and Predator. So Pulse asks the firmware for its own list, through its driver, and shows only
those. Without the driver, a Nitro that is offered all five gets Quiet, Balanced and Performance.

**Fan control.** `pwmN` is 0..255 (the driver scales it to the firmware's 0..100 %). `pwmN_enable`:
`0` = full speed (the firmware's Turbo / Max fan mode), `1` = manual (the `pwmN` value),
`2` = automatic. Fan 1 is the CPU fan, fan 2 the GPU fan.

**The NitroSense / PredatorSense key** arrives twice. The keyboard sends scan code `f5`, which
systemd's hardware database calls `KEY_PROG1` on some models and Pulse's rule on all of them. And
the firmware tells the kernel, which cycles the power mode (key code 5 since 6.8; key code 4 on
Nitro models from 7.4), or toggles Turbo on models with a Turbo LED. Pulse opens on the key press, or
on a firmware event followed by a power mode change, and puts the power mode back.

---

## Reporting

Please open an issue at [github.com/Akspro2006/pulse/issues](https://github.com/Akspro2006/pulse/issues) with:

- your model (`cat /sys/class/dmi/id/product_name`), distribution, desktop and kernel (`uname -r`);
- the output of `pulse --check`;
- the `linux:`, `machine:`, `features:` and `self-check:` lines from `~/.config/pulse-acer/pulse.log`;
- what works and what doesn't.

Check them for anything personal before posting; `pulse --check` lists your open apps.
