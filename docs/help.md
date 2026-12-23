# Help

- [How do I...](#how-do-i)
- [When something doesn't work](#when-something-doesnt-work)
- [Common questions](#common-questions)

Linux has its own list: [linux.md](linux.md#troubleshooting).

## How do I...

| To | Do |
|---|---|
| Open Pulse | Press the **NitroSense key** (Predator: PredatorSense key), or open it from the Start menu, or double-click the tray icon |
| Switch power mode | The switch at the top of the window, the tray menu, a game profile, or the phone |
| See temperatures and switch modes quickly | Click the tray icon for the **quick panel**; double-click opens the window |
| Show or hide the in-game overlay | `Ctrl` + `Alt` + `O` |
| Change modes, sound, microphone or lights in a game | Hold the **NitroSense key**, or press `Ctrl` + `Alt` + `W`, for the **quick wheel** |
| Next power mode, next effect, lights off / on | `Ctrl` + `Alt` + `P`, `E` or `K` |
| Change the keyboard brightness | The slider on the Lighting tab, or the keyboard's own Fn keys (Fn+F9 / F10 on the AN515-58) |
| Close the window | The ✕ button; Pulse keeps running in the tray and frees the window's memory |
| Quit completely | Tray icon > **Quit Pulse** |
| Use the phone | Phone button in the title bar > Phone remote on > scan the code |
| Open the laptop's audio app | Speaker button in the title bar |

## When something doesn't work

| Problem | Try |
|---|---|
| The NitroSense key doesn't open Pulse | Check Pulse is running (tray icon). After installing, restart once. Or Settings > **Teach the key** and press it. On Linux: [Troubleshooting](linux.md#troubleshooting) |
| The key opens NitroSense, not Pulse | Update Pulse: up to 1.12.4 it didn't know NitroSense 5, which Nitro V and other newer models have. Check that **Replace NitroSense** is on in Settings |
| A UAC prompt appears when opening Pulse | Pulse isn't installed through setup (for example you ran an extracted `pulse.exe`). Run `Pulse-Setup` |
| "Access denied" at the bottom of Settings | Pulse is running without administrator rights. Quit it from the tray and open it from the Start menu |
| Fans or modes don't change | See "Access denied" above. If the log says the firmware refused, your model may need support: please open an issue |
| Performance mode falls back to Balanced | The firmware holds Performance back on battery; plug in the charger |
| No fps in the overlay | Only the app in front is measured. Some anti-cheat games block Windows' graphics events |
| No brightness or effects on a Nitro V | Its keyboard light can only be set with its own key; Acer gives apps no way to do it. "Backlight off when idle" works |
| Lighting does nothing | The Lighting tab says if this keyboard can't be controlled. Check the keyboard backlight isn't off (Fn keys) |
| Screen glow stops in a game | Some full-screen games take the screen exclusively; Pulse resumes when they let go. Borderless mode works best |
| Phone can't connect | Same Wi-Fi as the laptop; the network must be **Private** in Windows (Settings > Network & internet); Phone remote on |
| NitroSense came back | A Windows or Acer update re-enabled it. Settings > Replace NitroSense off and on again |
| The wheel doesn't show in a game | The game has the screen to itself (exclusive full screen). Choose borderless or windowed full screen in the game |
| Holding the key opens Pulse, not the wheel | Settings > Shortcuts, "The NitroSense key opens": choose **Hold for the wheel** |
| Two sounds when the charger goes in | Update Pulse; since 1.12.3 it also mutes the sound driver's own beep. A beep from the laptop's hardware can't be muted |
| Something else | Open an issue with `%APPDATA%\Pulse\pulse.log` (Linux: `~/.config/pulse-acer/pulse.log`) |

## Common questions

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

**Does it use the internet?** Not on Windows. On Linux only its updater does, once a day, and you can switch it off. See [Privacy and safety](../README.md#privacy-and-safety).

