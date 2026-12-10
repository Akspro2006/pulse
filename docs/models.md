# Supported laptops

Pulse works on Acer's gaming laptops: **Nitro, Nitro V, Nitro Lite, Predator Helios, Helios Neo,
Triton and ALG**. They all expose the same firmware interface (`AcerGamingFunction`, the one
NitroSense, PredatorSense and AcerSense use), so one Pulse runs on all of them. What differs is
the hardware around it: the keyboard, the number of fans, which power modes exist, extra lights.
Pulse works that out when it starts, and only shows what the laptop has.

**Tested on:** Acer Nitro 5 AN515-58 (2022, i5-12500H, RTX 3050, 4-zone RGB keyboard).
Everything else below is "expected": same interface, not yet run on that model. If you have
one, a report helps (see [Reporting a model](#reporting-a-model)).

- [How Pulse detects the laptop](#how-pulse-detects-the-laptop)
- [Feature support by family](#feature-support-by-family)
- [Model list](#model-list)
- [Not supported yet: what it would take](#not-supported-yet-what-it-would-take)
- [Reporting a model](#reporting-a-model)

---

## How Pulse detects the laptop

At every start (`src/model.rs`), in this order:

1. **Acer's own per-model settings.** Acer's setup writes them for the exact model under
   `HKLM\SOFTWARE\OEM\NitroSense`, `...\PredatorSense` or `...\AcerSense`
   (for example `RGB_Keyboard_Support`). If Acer's app was ever installed, this is the most reliable source.
2. **The firmware's answers.** Which sensors it reports (CPU fan, GPU fan, system temperature),
   whether it accepts the power-mode setting, whether it answers a keyboard-zone colour read.
3. **The model table** (below), for whatever the first two couldn't tell.

The result goes to the log (`%APPDATA%\Pulse\pulse.log`), for example:

```
machine: Nitro AN515-58 (Nitro), keyboard FourZone from acer, fans cpu true gpu true, power modes true, NitroSense
```

What Pulse does with it:

| The laptop has | Pulse shows |
|---|---|
| 4-zone RGB keyboard | Every lighting effect, zone colours, Screen glow, Audio, Thermal, Album art |
| Per-key RGB keyboard | The same, driven as 4 zones (left to right) |
| One-colour keyboard (white, red or blue) | Static and Breathing with brightness; colour and zone controls are hidden |
| No keyboard light Pulse can control | The Lighting tab says so; the Fn backlight keys still work |
| No power-mode setting | The mode switch is greyed out |
| NitroSense / PredatorSense / AcerSense | Names that app everywhere (the key, "Switch off ...") and switches off whichever is installed |

---

## Feature support by family

| Mark | Meaning |
|---|---|
| **Tested** | Works, tested on real hardware |
| Expected | Same firmware interface; should work, not yet tested on this family |
| Partial | Works with limits (explained under the table) |
| Not yet | The hardware has it; Pulse doesn't support it yet |
| n/a | The hardware doesn't have it |

Columns:
**N5-1C** Nitro 5, one colour (AN515-42/43/44, AN517-51) ·
**N5** Nitro 5 / 7 RGB (AN515-45 to -58, AN517-52 to -55, AN715) ·
**N-new** Nitro 14 / 16 / 17 / 18 ·
**NV** Nitro V and Nitro Lite ·
**H300** Predator Helios 300 / 500 ·
**Neo** Predator Helios Neo ·
**H16** Predator Helios 16 / 18 ·
**Tri** Predator Triton ·
**ALG** Acer ALG ·
**Linux** Pulse on Linux, any of these families ([linux.md](linux.md))

| Feature | N5-1C | N5 | N-new | NV | H300 | Neo | H16 | Tri | ALG | Linux |
|---|---|---|---|---|---|---|---|---|---|---|
| **Sensors**: CPU / GPU temperature, fan rpm | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | 6.14+ ⁹ |
| **Fan modes**: Auto, Max, Custom | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | 6.19+, some models ⁹ |
| Fan curves, safety guard | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | 6.19+, some models ⁹ |
| Each of 3+ fans on its own | n/a | n/a | n/a | n/a | n/a | n/a | Partial ¹ | n/a | n/a | n/a |
| **Power modes**: Quiet, Balanced, Performance | Partial ² | **Tested** | Expected | Expected | Partial ² | Expected | Expected | Expected | Expected | Yes ¹⁰ |
| Predator Turbo and Eco modes | n/a | n/a | n/a | n/a | Not yet | Not yet | Not yet | Not yet | n/a | Not yet ¹¹ |
| Turbo button | n/a | n/a | n/a | n/a | Not yet ³ | n/a | n/a | n/a | n/a | Kernel ¹¹ |
| **4-zone keyboard**: static colours, firmware effects | n/a | **Tested** | Expected | Partial ⁴ | Expected | Expected | Partial ⁵ | Expected | Expected | Module ¹² |
| Per-key keyboard colours | n/a | n/a | n/a | n/a | n/a | n/a | Not yet ⁵ | Not yet ⁵ | n/a | Not yet |
| One-colour keyboard: brightness, effects | Expected | Expected ⁴ | n/a | Expected | n/a | n/a | n/a | n/a | n/a | Module ¹² |
| Screen glow, Audio, Thermal, Album art lighting | n/a | **Tested** | Expected | Partial ⁴ | Expected | Expected | Partial ⁵ | Expected | Expected | Thermal only ¹³ |
| Rear light bar, lid logo LEDs | n/a | n/a | n/a | n/a | Not yet ⁶ | Not yet ⁶ | Not yet ⁶ | Not yet ⁶ | n/a | Not yet |
| NitroSense / PredatorSense key opens Pulse | Expected | Expected ⁷ | Expected | Expected | Expected | Expected | Expected | Expected | Expected | No ¹⁴ |
| Switch off Acer's app, restore on uninstall | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | n/a |
| Battery charge limit (80 %) | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet |
| CPU / GPU overclocking profiles | n/a | n/a | n/a | n/a | Not yet | Not yet | Not yet | Not yet | n/a | Not yet |
| GPU mode / MUX switch | n/a | n/a | Not yet | n/a | n/a | Not yet | Not yet | n/a | n/a | Not yet |
| USB charging when off, boot sound | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet | Not yet |
| **Windows-side features** ⁸ | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Partial ¹³ |

1. Helios 18 has three fans in two groups (CPU, GPU); Pulse controls the two groups, as the firmware exposes them.
2. Some older models (2018 to 2020, e.g. PH315-53) have no Quiet / Balanced / Performance setting in firmware and use a Turbo button instead. Pulse greys the switch out there.
3. The Turbo button on older Helios 300s sends its own firmware event; Pulse doesn't act on it yet.
4. Most Nitro V and Nitro Lite keyboards have one colour (white or blue); a few Nitro V 16 / 17 SKUs have 4 zones. Some Nitro 5 SKUs are red-only. Pulse picks per laptop.
5. Per-key keyboards are driven as 4 zones (each zone a quarter of the keyboard, left to right). Per-key colours need the keyboard's own USB protocol.
6. Predator light bars and logos use the firmware's LED methods (`SetGamingLED`, `SetGamingLEDBehavior`, `SetGamingLEDColor`); not wired up yet.
7. The key works through a firmware event that Pulse switches on (as Acer's service did). On the AN515-58 the event and the switch are in place; confirming it end to end is in progress.
8. Everything that doesn't depend on the model: game profiles, in-game overlay, frame rate (DirectX, Vulkan, OpenGL), game boost, session reports, weekly summary, cooling health, temperature alerts, notification flash, phone remote and Android app, Windows / Menu key lock, sticky keys, Windows power mode sync.
9. **Linux column**: Pulse on Linux, any family, through the kernel's `acer-wmi` driver. **Untested** on real hardware; details and kernel versions in [linux.md](linux.md). Fan control needs Linux 6.19+ and a model acer-wmi enables it for (AN515-58, PH16-72, PHN16-72, PT14-51; ANV15-51 and AN16-41 from 7.4). Elsewhere the fan switch is greyed out.
10. Through acer-wmi's platform profile: Linux 6.8+ on the first Predators, 6.14+ on the AN515-58, or any model with the `acer_wmi.predator_v4=1` option.
11. The kernel maps Turbo and Eco to its `performance` and `low-power` profiles and handles the Turbo button itself. Pulse sets NitroSense's Performance (`balanced-performance`) and shows Turbo as Performance and Eco as Quiet.
12. Needs the out-of-tree [acer-predator-turbo-and-rgb-keyboard-linux-module](https://github.com/JafarAkhondali/acer-predator-turbo-and-rgb-keyboard-linux-module) (`/dev/acer-gkbbl-*`). Mainline Linux has no keyboard colour control.
13. On Linux: Thermal lighting, temperature alerts, history, session temperatures, cooling health and the phone remote work. Screen glow, Audio, Album art, the overlay, frame rate, game profiles, game boost, notification flash, and the Windows key / Sticky Keys / power-slider settings are hidden.
14. On Linux the kernel driver owns the key and uses it to cycle power modes; Pulse follows the change.

---

## Model list

Keyboard types come from Acer's per-model settings, the Linux `acer-wmi` driver's model list,
Acer's forums and spec listings. Pulse checks the laptop itself first, so a wrong row here only
matters when Acer's settings and the firmware can't tell.

| Family | Model numbers | Keyboard | Fans | Acer app |
|---|---|---|---|---|
| Nitro 5 (2018 to 2019) | AN515-42, -43, -44, AN517-51 | one colour (red) | CPU, GPU | NitroSense |
| Nitro 5 (2020 to 2023) | AN515-45, -46, -47, -52, -54, -55, -56, -57, **-58**, AN517-52, -53, -54, -55 | 4-zone RGB (some SKUs red only) | CPU, GPU | NitroSense |
| Nitro 7 | AN715-51, -52 | 4-zone RGB | CPU, GPU | NitroSense |
| Nitro 14 / 16 / 17 / 18 | AN14-41, AN16-41, AN16-51, AN16-73, AN17-41, AN17-51, AN17-71, AN17-72, AN18-61 | 4-zone RGB | CPU, GPU | NitroSense / AcerSense |
| Nitro V 14 / 15 | ANV14-61, ANV15-41, ANV15-42, ANV15-51, ANV15-52 | one colour (white or blue) | CPU, GPU | NitroSense / AcerSense |
| Nitro V 16 / 17 | ANV16-41, ANV16-71, ANV16-72, ANV17-61 | one colour or 4-zone, by SKU | CPU, GPU | AcerSense |
| Nitro Lite | NL16-71 | one colour (white) | CPU, GPU | AcerSense |
| Predator Helios 300 | PH315-51, -52, -53, -54, -55, PH317-51 to -56 | 4-zone RGB | CPU, GPU | PredatorSense |
| Predator Helios 500 | PH517-51, -52, -61 | 4-zone RGB | CPU, GPU | PredatorSense |
| Predator Helios Neo 14 / 16 / 18 | PHN14-51, PHN16-71, PHN16-72, PHN18-71 | 4-zone RGB | CPU, GPU | PredatorSense |
| Predator Helios 16 / 18 | PH16-71, -72, -73, PH18-71, -72, -73, Helios 18P | per-key RGB | CPU, GPU (3 fans on 18) | PredatorSense |
| Predator Triton | PT314-51s, PT315-51, -52, -53, PT515-51, -52, PT516-52s, PT14-51 | 4-zone RGB | CPU, GPU | PredatorSense |
| Predator Triton 17 X | PTX17-71 | per-key RGB | CPU, GPU | PredatorSense |
| ALG (India, 2025 onward) | AL15G-53 | multi-colour per listings; decided at start | CPU, GPU | AcerSense |

The Linux `acer-wmi` driver confirms the shared interface and has specific entries for the
AN515-58, AN16-41, ANV15-51, PH315-53, PHN16-71, PHN16-72, PH16-71, PH16-72, PH18-71 and PT14-51.

---

## Not supported yet: what it would take

Each "Not yet" in the table, with what's known about it. Firmware method numbers refer to
`AcerGamingFunction` (see [firmware.md](firmware.md)).

| Feature | What's known | Work needed |
|---|---|---|
| Predator Turbo and Eco modes | Misc setting `0x0B` takes 5 (Turbo) and 6 (Eco) on Predator v4 firmware | Add the two modes to the switch on laptops that accept them; read back to confirm |
| Turbo button | Older Helios 300s send a firmware event for it | Map the event to "cycle power mode", like NitroSense |
| Per-key RGB | Helios 16 / 18 and Triton 17 X keyboards are USB devices with Acer's own protocol | Find the USB report format (other projects have started), add a per-key layer under the effects |
| Light bar, lid logo | `SetGamingLED` (2), `SetGamingLEDBehavior` (10), `SetGamingLEDColor` (12) | Probe on a Predator, then add a "Lights" section to Lighting |
| Battery charge limit | Acer Care Center sets an 80 % limit through a separate Acer battery interface | Identify the interface, add a switch to Power |
| Overclocking profiles | `SetCPUOverclockingProfile` (24) / `GetCPUOverclockingProfile` (25); PredatorSense's GPU OC | Probe values on a Predator; add with clear warnings |
| GPU mode / MUX | PredatorSense switches it on MUX laptops (restart needed) | Find the setting, add it with the restart prompt |
| USB charging when off, boot sound | PredatorSense "misc" settings (`SetGamingMiscSetting`, 22) | Probe the setting numbers |
| 3+ fans each on its own | Firmware exposes two groups | Only if the firmware turns out to accept per-fan values |

---

## Reporting a model

If you run Pulse on a model other than the AN515-58, an issue with these helps:

1. The `machine:` and `self-check:` lines from `%APPDATA%\Pulse\pulse.log`
2. What works and what doesn't (fans, modes, lighting, the key)
3. The laptop's exact model number (on the sticker underneath, e.g. `AN515-58`)
