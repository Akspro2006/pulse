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
| 1 | SetGamingProfile | (not used) |
| 2 | SetGamingLED | Predator light bar / logo (not yet) |
| 3 | GetGamingProfile | (not used) |
| 4 | GetGamingLED | (not yet) |
| 5 | GetGamingSysInfo | Sensors, supported-sensor list |
| 6 | SetGamingRgbKb | One keyboard zone's colour |
| 7 | GetGamingRgbKb | Zone colour read (keyboard detection) |
| 8 / 9 | Set / GetGamingProfileSetting | (not used) |
| 10 / 11 | Set / GetGamingLEDBehavior | (not yet) |
| 12 / 13 | Set / GetGamingLEDColor | (not yet) |
| 14 / 15 | Set / GetGamingFanBehavior | Fan mode |
| 16 / 17 | Set / GetGamingFanSpeed | Custom fan speeds |
| 18 / 19 | Set / GetGamingFanTable | (not used) |
| 20 / 21 | Set / GetGamingKBBacklight | Keyboard effect, speed, brightness, direction, colour |
| 22 / 23 | Set / GetGamingMiscSetting | Power mode (setting `0x0B`) |
| 24 / 25 | Set / GetCPUOverclockingProfile | (not yet) |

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
| 5 | Turbo (Predator) |
| 6 | Eco (Predator) |

Setting `0x0A` is meant to report the supported modes as a bitmap, but isn't reliable across
models; Pulse checks whether the mode read succeeds instead. The firmware may hold Performance
back on battery; Pulse shows the mode actually running.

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

**Fn + keyboard light** (Fn+F9 / F10 on the AN515-58) dims the light inside the keyboard's own
controller. No WMI event is sent, but the keys do reach the system as scan codes `E0 70` (dimmer)
and `E0 6F` (brighter). Pulse steps its own brightness on them and sets the result, which keeps
the two in step. On some other Acer models `E0 6F` dims the screen instead.

**Zone colour** with `SetGamingRgbKb(zone_mask | r << 8 | g << 16 | b << 24)`; zone masks
`1, 2, 4, 8` from left to right (verified). A zone update takes about 0.25 ms, which is what
lets Screen glow, Audio and Thermal run at 30 fps.

## The NitroSense / PredatorSense key

The key doesn't produce a key code. The firmware sends a WMI **event**, and only once an app has
told it that "Launch Manager" is active:

| | |
|---|---|
| Switch on | `APGeAction` (`{61EF69EA-865C-4BC3-A502-A0DEBA0CB531}`), method 1 `SetFunction`, input `0x000101FFFFFFFF01` |
| Event | `APGeEvent` (`{676AA15E-6A47-4D9F-A2CC-1E6D18D14026}`); first bytes `[function, key]` |
| The key | function 7 (gaming key), key 5 (NitroSense / PredatorSense); key 4 on models without a Turbo button |
| Also watched | `AcerGenericEvent` (`{2E6B3CE2-6A58-4AF2-8767-4640CA8A38E3}`) |

Acer's service sends the switch-on at start. With that service switched off, nothing does, and
the key goes silent. That's why Pulse sends it at start and again after sleep. The Linux driver
does the same.

## Acer's own software

| Piece | Role |
|---|---|
| `PSSvc` (Predator Service) | Shared by NitroSense and PredatorSense. Started on demand by an event trace that `PSLauncher.exe` writes, and by the key |
| Task `NitroSense` / `PredatorSense` / `AcerSense` | Runs `PSLauncher` at sign-in |
| `HKLM\SOFTWARE\OEM\NitroSense` (or `PredatorSense`, `AcerSense`) | Per-model settings Acer's setup writes: `RGB_Keyboard_Support`, `KBBackLight_State`, `Model_Name_1st`, ... |

Pulse's "switch off" sets those services to Disabled, stops them, disables the tasks and closes
the processes, after saving their original state to `C:\ProgramData\Pulse\acer-app-backup.json`.
Uninstalling restores exactly that.
