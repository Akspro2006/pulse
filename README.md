<div align="center">

<img src="ui/icons/app.png" width="92" alt="">

# Pulse

**Fans, power modes and keyboard lighting for Acer Nitro, Predator and ALG gaming laptops.**<br>
One small, fast app in place of NitroSense, PredatorSense or AcerSense, for Windows and Linux.

<a href="https://github.com/Akspro2006/pulse/releases/latest"><img src="docs/button-windows.svg" height="48" alt="Download for Windows"></a>&nbsp;
<a href="#linux"><img src="docs/button-linux.svg" height="48" alt="Install on Linux"></a>&nbsp;
<a href="#phone"><img src="docs/button-phone.svg" height="48" alt="Phone app"></a>

[Features](docs/features.md) &nbsp;•&nbsp; [Does it work on my laptop?](#supported-laptops) &nbsp;•&nbsp; [Help](docs/help.md) &nbsp;•&nbsp; [Release notes](https://github.com/Akspro2006/pulse/releases)

<br>

<img src="docs/hero.webp" width="100%" alt="Pulse's window: a live cut-away of the laptop with spinning fans, temperatures and the keyboard's colours">

</div>

<br>

Press the NitroSense key and Pulse is there: its window opens in under a tenth of a second. The laptop in it
is yours, live: fans at their real speed, heat running through the pipes, the keyboard in the
colours it has right now. Everything Acer's app does is below it, and a lot that it doesn't do.

<img src="docs/compare.svg" width="100%" alt="NitroSense and Pulse compared: time to open 6.4 s and 0.08 s, memory 171 MB and 30 MB, processor 7.0 % and 1.2 %">

With its window closed, NitroSense uses less than Pulse, because it quits while Pulse stays ready
for the key. With its default setting, a tap of the key first waits half a second to see whether you're
holding it for the [quick wheel](#the-quick-wheel). [All the numbers, and how they were measured](docs/performance.md).

> [!TIP]
> **▶ Watch the story: [I Used Claude to Beat a Billion-Dollar Company in 31 Hours](https://www.youtube.com/watch?v=gifYVy4jaHE)**<br>
> Eleven minutes on how a seven-minute keyboard script became a full NitroSense replacement.

## What you get

<table>
<tr>
<td width="44%"><img src="docs/wheel.webp" alt="The quick wheel, going through its parts"></td>
<td>

### The quick wheel

Hold the NitroSense key and a ring opens around your mouse, over the game. Power mode, fans,
sound, microphone, music, lights and the overlay are one flick away, and the game keeps
running in front.

Tap the key instead, and Pulse itself opens.

[How it works](docs/features.md#the-quick-wheel)

</td>
</tr>
<tr>
<td>

### Lights that do something

Beside the keyboard's own effects, Pulse draws 13 more. The keys can follow your
**screen**, your **music**, the **temperature**, the cover of the song that's playing or the
keys you press.

**Make your own** from up to four colours and share it as a file, or **mix** a different effect
into each quarter of the keyboard.

[Every effect](docs/features.md#keyboard-lighting)

</td>
<td width="50%"><img src="docs/pulse-effect-maker.png" alt="The effect maker"></td>
</tr>
<tr>
<td><img src="docs/close-curve.png" alt="A fan curve that Pulse is learning"></td>
<td>

### Fans that learn

Choose a temperature, and Pulse finds the quietest fan curve that stays under it, a little at a
time. Or draw the curve yourself, one for each fan.

A **safety guard** runs both fans at full if a chip reaches 90°.

[Cooling](docs/features.md#cooling)

</td>
</tr>
<tr>
<td>

### Ready for each game

A **profile** switches power, fans and lights when a game comes to the front, and back after.
The **overlay** shows fps, 1 % low and temperatures. When you're done, a **report** says how hot
it got, and whether the laptop slowed itself down.

[Games](docs/features.md#games)

</td>
<td><img src="docs/close-games.png" alt="Game profiles and the overlay"></td>
</tr>
<tr>
<td><img src="docs/pulse-battery.png" alt="The battery page"></td>
<td>

### An honest look at the battery

How much it still holds next to when it was new, its charge cycles, and which apps drained it
over the last seven days.

[Battery](docs/features.md#battery)

</td>
</tr>
</table>

Also in Pulse: a [quick panel](docs/features.md#tray) on the tray icon,
[night lighting](docs/features.md#night-lighting),
[keyboard shortcuts](docs/features.md#keyboard-shortcuts),
[charging sounds](docs/features.md#charging-sounds),
a Caps Lock pop-up, temperature alerts, notification flash, game boost, a weekly summary, and a
warning when the fans need cleaning. **[Everything, in detail](docs/features.md)**

<details>
<summary><b>More pictures</b></summary>
<br>

| | |
|---|---|
| ![Lighting](docs/pulse-lighting.png) | ![Power](docs/pulse-power.png) |
| ![Night lighting](docs/pulse-night.png) | ![Pop-ups and sounds](docs/pulse-sounds.png) |
| ![Settings](docs/pulse-settings.png) | ![Quick panel](docs/pulse-quick-panel.png) |

</details>

### On Predators

Keyboards with a light under every key get each effect drawn key by key, and six that only work
there. The light bar and lid logo have effects of their own, and Turbo, Eco, GPU mode and an
NVIDIA overclock show up where the laptop has them.

<img src="docs/effects.webp" width="100%" alt="Six effects on a per-key keyboard: Aurora, Fire, Vortex, Lava lamp, Code rain and Load meter">

> [!NOTE]
> The picture above is drawn by Pulse, not filmed. These parts were written without a Predator at
> hand and **nobody has reported trying them on a real one yet**. If you have one, please
> [tell how it goes](docs/models.md#reporting-a-model).

## Pulse and NitroSense

| | NitroSense | Pulse |
|---|:---:|:---:|
| Fan modes, power modes, temperatures, the NitroSense key | ✅ | ✅ |
| Four-zone colours and the keyboard's own effects | ✅ | ✅ |
| Fan curves, and a curve that learns | – | ✅ |
| Lights that follow the screen, music, temperature and more | – | ✅ |
| Effects you make, mix and share | – | ✅ |
| Quick wheel, game profiles, fps overlay, session reports | – | ✅ |
| Battery wear, and what drains it | – | ✅ |
| Phone remote and Android app | – | ✅ |
| Linux | – | ✅ |
| CPU overclocking (some Predators) | ✅ | [not yet](docs/models.md#not-supported-yet-what-it-would-take) |

**[The full comparison](docs/nitrosense.md)**, feature by feature.

## Install

### Windows

1. Download **Pulse-Setup** from the [latest release](https://github.com/Akspro2006/pulse/releases/latest) and run it. Windows asks for permission this once, and never again.
2. Leave **Switch off NitroSense** on. It isn't deleted: uninstalling Pulse puts it back exactly as it was.
3. Press the NitroSense key.

<img src="docs/setup-choose.png" width="49%" alt="The setup window"> <img src="docs/setup-done.png" width="49%" alt="The setup when it's done">

> [!IMPORTANT]
> **"Windows protected your PC"?** Click **More info**, then **Run anyway**. Windows shows this for
> apps without a paid or sponsored signature, and [Pulse doesn't have one yet](CODE_SIGNING_POLICY.md).
> GitHub builds each release from this code, and `SHA256SUMS.txt` lets you check your download.

Windows 10 or 11, 64-bit. To update, run the newer setup; your settings stay.
[What the setup does, updating and uninstalling](docs/install.md)

### Linux

```sh
curl -fsSL https://raw.githubusercontent.com/Akspro2006/pulse/main/install.sh | sh
```

Then restart the laptop once. Pulse starts by itself from then on. It works on Ubuntu, Debian,
Fedora, Arch, openSUSE and their relatives, on X11 and Wayland, has the features of the Windows
version, and updates itself. Pulse never runs as root there.

> [!IMPORTANT]
> **It has only been tried on one Acer laptop with Linux so far**, and that turned up bugs that are being
> fixed. Everything that doesn't need the laptop is tested on each change. If you try it, please
> [say how it went](https://github.com/Akspro2006/pulse/issues).

[All about the Linux version](docs/linux.md): what differs per desktop, Secure Boot, uninstalling.

### Phone

Click the phone button at the top of Pulse's window, switch on **Phone remote** and scan the code.
Your phone then controls everything the window does, on the same Wi-Fi, and can be a second screen
with live temperatures and fps.

Any browser works. The Android app, **Pulse.apk** in the
[latest release](https://github.com/Akspro2006/pulse/releases/latest), adds notifications, a
home-screen widget and a quick-settings tile. [Setting it up](docs/phone.md)

<img src="docs/pulse-phone.png" width="100%" alt="The phone page: cooling, lighting and history">

## Supported laptops

Acer gaming laptops that came with **NitroSense, PredatorSense or AcerSense**. Pulse looks at what
the laptop has when it starts, and shows only that.

| Family | Keyboard | Status |
|---|---|---|
| **Nitro 5, Nitro 7** (2020 to 2023) | 4 zones | **Tested** on the AN515-58 |
| Nitro 5 (2018 and 2019) | one colour | Expected |
| Nitro 14, 16, 17, 18 | 4 zones | Expected |
| Nitro V | one colour, some 4 zones | Tried on one; the fixes for what was found there are still to be confirmed |
| Nitro Lite | one colour | Expected |
| Predator Helios 300, 500, Neo | 4 zones | Expected |
| Predator Helios 16, 18 | every key | Expected |
| Predator Triton | 4 zones, or every key | Expected |
| Acer ALG | found out at start | Expected |

**Expected** means the laptop has the same firmware interface, but nobody has reported on it yet. The
[full list](docs/models.md) has every model number and what each family supports.

**Yours isn't tested?** [Open an issue](https://github.com/Akspro2006/pulse/issues) with your model
and what works. That is the most useful thing you can do for Pulse, next to a ⭐: the programs that
sign open-source apps for free look at how well known a project is.

## Privacy and safety

- **No accounts, no telemetry.** On Windows, Pulse never connects to the internet, not even to check for updates. On Linux, a separate updater asks GitHub for a newer release once a day, which you can switch off.
- **What you type is never recorded.** For the key and the shortcuts Pulse compares key codes only. The lock key pop-up looks at Caps, Num and Scroll Lock only, and the quick wheel at its own keys while it is open. The Typing effect only counts which quarter of the keyboard a press was in, in memory; which key is never kept, logged or sent.
- **Your screen stays yours.** Screen glow reads a tiny shrunk copy of it on the graphics card to pick colours. Nothing is saved or sent.
- **The same firmware calls as Acer's app.** The firmware's own heat protection always stays in charge. The NVIDIA overclock is off until you switch it on, and never touches voltages or limits.
- **The phone remote** answers only devices on your local network that know its 128-bit pairing key, and is off until you switch it on. On Windows, the setup's firewall rules allow it on Private networks and block it on Public ones.
- **Where it keeps things:** `%APPDATA%\Pulse` and `C:\ProgramData\Pulse` on Windows, `~/.config/pulse-acer` on Linux.

## Roadmap

- [ ] First reports from Predators and other Nitros, and more from Linux
- [ ] Signed releases, so Windows doesn't warn ([where that stands](CODE_SIGNING_POLICY.md))
- [ ] CPU overclocking on Predators, if someone records what PredatorSense sends

## Documentation

| | |
|---|---|
| [Features](docs/features.md) | Everything Pulse does, with every option |
| [Pulse and NitroSense](docs/nitrosense.md) | The full comparison |
| [Supported laptops](docs/models.md) | Every model, and what works on which |
| [Installing](docs/install.md) | What the setup does, updating, uninstalling |
| [Help](docs/help.md) | When something doesn't work, and common questions |
| [Linux](docs/linux.md) | Install, desktops, the driver, troubleshooting |
| [Phone](docs/phone.md) | Setting it up, the Android app, security |
| [Performance](docs/performance.md) | The measurements, and why Pulse is light |
| [Building Pulse](docs/building.md) | From source, and how the code is laid out |
| [Acer's firmware](docs/firmware.md) | How to talk to these laptops, for developers |

## Contributing

Issues and pull requests are welcome, model reports most of all. [Building Pulse](docs/building.md)
gets you started. Please check a log for anything personal before you share it.

## License

[GPL-3.0](LICENSE): use, study, change and share it, and share what you build from it under the
same licence, with its source. The interface is made with [Slint](https://slint.dev), used under its GPL-3.0 licence.

<sub>Pulse is an independent project, not made or endorsed by Acer. NitroSense, PredatorSense, AcerSense,
Nitro and Predator are trademarks of Acer Inc. Use it at your own risk.</sub>
