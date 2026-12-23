# Acer firmware interface

Reference for contributors: how Pulse talks to Acer gaming laptops. Everything here was read
from the hardware (Nitro 5 AN515-58), Acer's WMI description (MOF) on the laptop, and the Linux
`acer-wmi` driver. Code: `src/hw.rs`.

## Access

| | |
|---|---|
| WMI class | `root\WMI:AcerGamingFunction` |
| GUID | `{7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56}` |
| Rights | Administrator |
| How Pulse calls it | `WmiOpenBlock` / `WmiExecuteMethodW` from `advapi32.dll`: the WMI data-block API that goes straight to the ACPI WMI driver (`PNP0C14`) instead of the WMI service. A call takes well under a millisecond |
| Instance name | One of the `ACPI\PNP0C14\...` instances; Pulse tries each and keeps the one that answers |

## Methods

| Id | Name | Used for |
|---|---|---|
| 1 / 3 | Set / GetGamingProfile | (not used) |
| 2 / 4 | Set / GetGamingLED | The Turbo button's light on 2020 Predators; turns on the PH16-71's light bar |
| 5 | GetGamingSysInfo | Sensors, supported-sensor list |
| 6 | SetGamingRgbKb | One keyboard zone's colour; the PH16-71's light bar |
| 7 | GetGamingRgbKb | Zone colour read (keyboard detection) |
| 8 / 9 | Set / GetGamingProfileSetting | (not used) |
| 10 / 11 | Set / GetGamingLEDBehavior | (not used) |
| 12 / 13 | Set / GetGamingLEDColor | Lid logo |
| 14 / 15 | Set / GetGamingFanBehavior | Fan mode |
| 16 / 17 | Set / GetGamingFanSpeed | Custom fan speeds |
| 18 / 19 | Set / GetGamingFanTable | (not used) |
| 20 / 21 | Set / GetGamingKBBacklight | Keyboard effect, speed, brightness, direction, colour |
| 22 / 23 | Set / GetGamingMiscSetting | Power mode, GPU mode, start-up sound ([settings](#settings)) |
| 24 / 25 | Set / GetCPUOverclockingProfile | Never called: what they take isn't documented anywhere, and Pulse doesn't guess with a CPU's voltages and clocks |

Most methods take a 64-bit value in and return a 32- or 64-bit value. The low byte of the
result is a status: 0 means success.

## Sensors

`GetGamingSysInfo(0x01 | id << 8)`; value = `(result >> 8) & 0xFFFF`.

| Id | Sensor |
|---|---|
| `0x01` | CPU temperature, °C |
| `0x02` | CPU fan, rpm |
| `0x03` | System (case) temperature, °C |
| `0x06` | GPU fan, rpm |
| `0x0A` | GPU temperature, °C |

`GetGamingSysInfo(0x0000)`: bits 24 to 39 of the result list the supported sensors
(bit *n* set = sensor *n + 1* is there). Pulse uses this to detect the fans.

## Fans

| Call | Meaning |
|---|---|
| `SetGamingFanBehavior(0x410009)` | Auto: the firmware controls both fans |
| `SetGamingFanBehavior(0x820009)` | Max: both fans full speed |
| `SetGamingFanBehavior(0xC30009)` | Custom: speeds set below |
| `SetGamingFanSpeed(0x01 \| pct << 8)` | CPU fan, 0 to 100 % |
| `SetGamingFanSpeed(0x04 \| pct << 8)` | GPU fan, 0 to 100 % |
| `GetGamingFanBehavior(9)` | Current mode |
| `GetGamingFanSpeed(1)` / `(4)` | Current custom speeds |

Fan curves and the safety guard are Pulse's own: it sets Custom speeds from the temperature,
ramping up at once and easing down.

## Power modes

`SetGamingMiscSetting(0x0B | mode << 8)`, read back with `GetGamingMiscSetting(0x0B)`.

| Value | Mode |
|---|---|
| 0 | Quiet |
| 1 | Balanced (Default) |
| 4 | Performance |
| 5 | Turbo |
| 6 | Eco |

Setting `0x0A` reports the supported modes, one bit per value (`0x33` = Quiet, Balanced,
Performance, Turbo). Pulse offers the modes in it, and doesn't believe an answer without
Balanced; then it falls back to Quiet, Balanced and Performance if the mode read succeeds. The
firmware may hold Performance back on battery; Pulse shows the mode actually running.

**2020 Predators** (PH315-53) have no such setting. There Turbo is made of three calls, as in
Linux's `acer-wmi`: the button's light (`SetGamingLED(0x10001)`, off `0x1`), the fans at full,
and settings `0x05` and `0x07` at 2 (0 to go back), the firmware's own overclock.

**The Turbo button** sends `APGeEvent` function 7, key 4, on Predators that have one.

## Settings

`SetGamingMiscSetting(id | value << 8)`; `GetGamingMiscSetting(id)` answers the status in the low
byte and the value in the next. Pulse reads each one back after writing it.

| Id | Setting | Values |
|---|---|---|
| `0x02` | GPU mode, from the next restart | 1 to 3, see below |
| `0x05`, `0x07` | Overclock that belongs to Turbo on 2020 Predators | 0, 2 |
| `0x06` | Start-up sound | 0 off, 1 on |
| `0x09` | Whether the GPU mode can be switched | both low bits set: yes |
| `0x0A` | Supported power modes | bits |
| `0x0B` | Power mode | above |

**GPU mode numbers differ between models.** Some use 1 for NVIDIA only and 2 for hybrid, others 1
for hybrid and 3 for NVIDIA only. Pulse compares the number with the GPU that drives the
laptop's own screen to tell which it is, once per start of the laptop, and offers the switch only
if the two fit together. On the AN16-61 an owner reported that the setting is stored but nothing
changes after a restart.

**USB charging while the laptop is off** goes through `APGeAction` (see [the
key](#the-nitrosense--predatorsense-key)): method 2 with `0x4` reads it, method 1 writes it.

| Read | Write | Meaning |
|---|---|---|
| `0x0A1F00` | `0x0A1F04` | Off |
| `0x0A0F00` | `0x0A0F04` | Until the battery is at 10 % |
| `0x140F00` | `0x140F04` | Until 20 % |
| `0x1E0F00` | `0x1E0F04` | Until 30 % |

These are the settings NitroSense and PredatorSense change. The values were collected from the
Linux drivers and from tools and reports by owners of other models. Pulse shows a control only if the
laptop gives one of the known answers.

## Keyboard

**Effect** with `SetGamingKBBacklight`, 16 bytes:
`[mode, speed, brightness, 0, direction, r, g, b, 0, 1, 0, 0, 0, 0, 0, 0]`

| Mode | Effect |
|---|---|
| 0 | Static |
| 1 | Breathing |
| 2 | Neon |
| 3 | Wave |
| 4 | Shifting |
| 5 | Zoom |

`GetGamingKBBacklight(1)` answers `[status, mode, speed, brightness, 0xFF, direction, ...]`: what
was last set, **not** what the Fn keys changed since.

**Keyboards only their own key sets** (Nitro V). There `GetGamingKBBacklight(1)` answers with status 1, "not
supported" (ANV15-52), and nothing else sets the brightness. What works is the light's idle timer, through
`APGeAction`: `GetFunction(0x88401)` answers the seconds in byte 5, `SetFunction(0x1E0000088402)` sets 30
seconds and `SetFunction(0x88402)` never.

**Fn + keyboard light** (Fn+F9 / F10 on the AN515-58) dims the light inside the keyboard's own
controller. No WMI event is sent, but the keys do reach the system as scan codes `E0 70` (dimmer)
and `E0 6F` (brighter). Pulse steps its own brightness on them and sets the result, which keeps
the two in step. Other Nitros and Predators are expected to use the same two codes. Pulse can be
taught others (Settings > Laptop options).

**Zone colour** with `SetGamingRgbKb(zone_mask | r << 8 | g << 16 | b << 24)`; zone masks
`1, 2, 4, 8` from left to right (verified). A zone update takes about 0.25 ms, which is what
lets Screen glow, Audio and Thermal run at 30 fps.

## Per-key keyboards

The keyboards of the Helios 16 / 18 and Triton 17 X are USB devices; the firmware accepts the
zone calls and nothing happens. Code: `src/lights.rs`, `src/hid.rs`, `src/keymap.rs`.

| Make | USB id | Interface |
|---|---|---|
| Chicony | `04F2:0117`, `0119`, `011A` | usage page `FF02` (the fourth, without typed keys) |
| Sunrex | `05AF:666A` to `668E`, `766A` to `767E`, `866A` to `868E` (last digit A to E) | the same |

Commands are 8-byte feature reports: seven bytes and `0xFF` minus their sum. One picture is:

1. `88 00 00 00 00 00 00`, then `12 00 00 08 00 00 00`
2. eight output reports of 64 bytes, 16 cells each, `00 r g b` per cell (128 cells)
3. `08 02 33 05 64 08 01`: show it, at full brightness

`14 00 ..` followed by `08 02 03 05 <brightness> 01 05` starts the keyboard's own rainbow; Pulse
leaves it on that when it quits. Cells count in columns of six from the left; the two makes number
them differently, and `src/keymap.rs` has both tables. On the PH16-73 an owner reported that the
keyboard goes dark after about 30 seconds without a key press, whatever a program sends.

## Light bars and lid logo

| Laptop | How |
|---|---|
| PH16-71 light bar | Firmware: `SetGamingLED` with `10 00 00 00 00 00 FF FF FF 15 00 00`, then `SetGamingKBBacklight` with target 2 (byte 9), then `SetGamingRgbKb` per part (left, centre, right) |
| Lid logo behind the firmware | `SetGamingLEDColor(1, r, g, b, brightness, on)`, then `SetGamingKBBacklight` with byte 9 = 2. `GetGamingLEDColor(1)` answers the same; all zeros means there is none |
| Newer Predators | USB lamps, `0D62:A20A` and `0D62:A00A`, by the HID LampArray standard (the one Windows' Dynamic Lighting uses). Kind 7 is the front strip with the logo on the palm rest, 5 the lid logo, 10 the bar at the back |

Pulse takes the USB lamps over only while a light is set to something else than "Leave as is", and
hands them back when it quits.

## NVIDIA clocks

Not Acer's firmware: NVIDIA's own driver. Windows: NVAPI's performance states, as overclocking
tools use. Linux: NVML (`nvmlDeviceSetGpcClkVfOffset`, `nvmlDeviceSetMemClkVfOffset`), which takes
them from root only, so a small service sets them ([linux.md](linux.md#the-graphics-clock-service)).
Only clock offsets are ever set, never voltages, power or temperature limits. The driver forgets them
at a restart. Code: `src/gpu.rs`.

## The NitroSense / PredatorSense key

The key doesn't produce a key code. The firmware sends a WMI **event**, and only once an app has
told it that "Launch Manager" is active:

| | |
|---|---|
| Switch on | `APGeAction` (`{61EF69EA-865C-4BC3-A502-A0DEBA0CB531}`), method 1 `SetFunction`, input `0x000101FFFFFFFF01` |
| Event | `APGeEvent` (`{676AA15E-6A47-4D9F-A2CC-1E6D18D14026}`); first bytes `[function, key]` |
| The key | function 7 (gaming key), key 5 (NitroSense / PredatorSense); key 4 on Nitros without a Turbo button. On a Predator with Turbo, key 4 is the Turbo button |
| Also watched | `AcerGenericEvent` (`{2E6B3CE2-6A58-4AF2-8767-4640CA8A38E3}`) |

Acer's service sends the switch-on at start. With that service switched off, nothing does, and
the key goes silent. That's why Pulse sends it at start and again after sleep. The Linux driver
does the same.

The key never says that it was let go. While it is held the event comes again and again, after about half a
second on the AN515-58, as a letter key repeats. Pulse tells a tap from a hold by that (`src/hold.rs`).

**The same key without WMI.** On most models it is also a key press: scan code `E0 75`, key code `0xFF`
(AN515-58, AN16, ANV15, PHN16). Some newer ones report it on a HID device of Acer's own instead, usage
page `0x88`, usage 1: `81 FF` after the report number. Pulse listens for all three and takes what comes
within moments as one press.

## Acer's own software

| Piece | Role |
|---|---|
| `PSSvc` (Predator Service) | Shared by NitroSense and PredatorSense. Started on demand by an event trace that `PSLauncher.exe` writes, and by the key |
| `AASSvc`, `AcerLightingService` (from the driver package `predatorservice.inf`) | NitroSense and PredatorSense **5**, on Nitro V and other models from 2023 on, in place of `PSSvc`. `AASSvc` hears the key and opens the app |
| `ASMSvc` (from `sysmonitorservice.inf`) | The same for AcerSense |
| Task `NitroSenseLauncher` / `PredatorSenseLauncher` | Opens version 5 at sign-in |
| Task `NitroSense` / `PredatorSense` / `AcerSense` | Runs `PSLauncher` at sign-in |
| `HKLM\SOFTWARE\OEM\NitroSense` (or `PredatorSense`, `AcerSense`) | Per-model settings Acer's setup writes: `RGB_Keyboard_Support`, `KBBackLight_State`, `Model_Name_1st`, ... |

Pulse's "switch off" sets those services to Disabled, stops them, disables the tasks and closes
the processes, after saving their original state to `C:\ProgramData\Pulse\acer-app-backup.json`.
Uninstalling restores exactly that.
