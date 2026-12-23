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
| Per-key RGB keyboard | The same, and every key can be painted in its own colour |
| One-colour keyboard (white, red or blue) | Static and Breathing with brightness; colour and zone controls are hidden |
| One-colour keyboard that only its own key sets (Nitro V) | The Lighting tab says so and has "Backlight off when idle"; no brightness or effects |
| No keyboard light Pulse can control | The Lighting tab says so; the Fn backlight keys still work |
| No power-mode setting | The mode switch is greyed out |
| Turbo or Eco | They join the mode switch |
| A light bar or lid logo | **Light bar and logo** on the Lighting tab |
| A GPU that can be switched, or an NVIDIA GPU | **Graphics** on the Power tab |
| USB charging while off, a start-up sound | **Laptop options** in Settings |
| NitroSense / PredatorSense / AcerSense | Names the app that is installed everywhere (the key, "Switch off ..."), else the one the family comes with, and switches it off |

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
| **Sensors**: CPU / GPU temperature, fan rpm | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ⁹ |
| **Fan modes**: Auto, Max, Custom | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ⁹ |
| Fan curves, the curve that learns, safety guard | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ⁹ |
| Each of 3+ fans on its own | n/a | n/a | n/a | n/a | n/a | n/a | Partial ¹ | n/a | n/a | n/a |
| **Power modes**: Quiet, Balanced, Performance | Partial ² | **Tested** | Expected | Expected | Partial ² | Expected | Expected | Expected | Expected | Untested ¹⁰ |
| Turbo and Eco modes | n/a | Expected ¹⁴ | Expected ¹⁴ | Expected ¹⁴ | Partial ³ | Expected | Expected | Expected | n/a | Untested ¹¹ |
| Turbo button | n/a | n/a | n/a | n/a | Expected ³ | n/a | n/a | Expected | n/a | Kernel ¹¹ |
| **4-zone keyboard**: static colours, firmware effects | n/a | **Tested** | Expected | Partial ⁴ | Expected | Expected | Expected ⁵ | Expected | Expected | Untested ⁹ |
| Per-key keyboard colours | n/a | n/a | n/a | n/a | n/a | n/a | Expected ⁵ | Expected ⁵ | n/a | Untested ⁹ |
| One-colour keyboard: brightness, effects | Expected | Expected ⁴ | n/a | Not possible ¹⁸ | n/a | n/a | n/a | n/a | n/a | Untested ⁹ |
| Effects drawn by Pulse, your own effects, Mix | n/a | **Tested** | Expected | Partial ⁴ | Expected | Expected | Expected ⁵ | Expected | Expected | Untested ⁹ ¹² |
| Light bar, lid logo | n/a | n/a | n/a | n/a | Partial ⁶ | Partial ⁶ | Expected ⁶ | Partial ⁶ | n/a | Untested ⁹ |
| NitroSense / PredatorSense key opens Pulse | Expected | **Tested** ⁷ | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ¹³ |
| Switch off Acer's app, restore on uninstall | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | n/a |
| NVIDIA overclocking ¹⁵ | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ⁹ |
| CPU overclocking | n/a | n/a | n/a | n/a | Not yet | Not yet | Not yet | Not yet | n/a | Not yet |
| GPU mode (MUX switch) ¹⁶ | n/a | Expected | Expected | Expected | n/a | Expected | Expected | Expected | n/a | Untested ⁹ |
| USB charging when off, start-up sound ¹⁶ | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Untested ⁹ |
| Keyboard light keys (Fn) move Pulse's brightness | Expected ¹⁷ | **Tested** | Expected ¹⁷ | Expected ¹⁷ | Expected ¹⁷ | Expected ¹⁷ | Expected ¹⁷ | Expected ¹⁷ | Expected ¹⁷ | Untested ¹⁷ |
| **Windows-side features** ⁸ | Expected | **Tested** | Expected | Expected | Expected | Expected | Expected | Expected | Expected | Yes ¹² |

1. Helios 18 has three fans in two groups (CPU, GPU); Pulse controls the two groups, as the firmware exposes them.
2. Some older models (2018 to 2020, e.g. PH315-53) have no Quiet / Balanced / Performance setting in firmware and use a Turbo button instead. Pulse greys the switch out there, except on the PH315-53 (note 3).
3. On the PH315-53 (2020), which has no power modes, Pulse offers Balanced and Turbo: Turbo turns the fans up fully and switches on the firmware's own overclock, as the Linux kernel does. Other Predators of that age: not yet. The button switches Turbo on, and back to the mode before it.
4. Most Nitro V and Nitro Lite keyboards have one colour (white or blue); a few Nitro V 16 / 17 SKUs have 4 zones. Some Nitro 5 SKUs are red-only. Pulse picks per laptop.
5. Through the keyboard's own USB protocol ([firmware.md](firmware.md#per-key-keyboards)). Pulse draws every effect itself there, key by key. If the keyboard isn't one of the known USB ids, Pulse falls back to the firmware's 4 zones.
6. The PH16-71's light bar, lid logos that the firmware answers for, and the USB lamps of newer Predators ([firmware.md](firmware.md#light-bars-and-lid-logo)). Other light bars: not yet.
7. The key works through a firmware event that Pulse switches on (as Acer's service did). Tested on the AN515-58.
8. Everything that doesn't depend on the model: the quick wheel, battery wear and drain, charging sounds, the lock key pop-up, game profiles, in-game overlay, frame rate (DirectX, Vulkan, OpenGL), game boost, session reports, weekly summary, cooling health, temperature alerts, notification flash, phone remote and Android app, Windows / Menu key lock, sticky keys, Windows power mode sync.
9. **Linux column**: Pulse on Linux, any family. The same firmware calls as on Windows, through Pulse's own kernel driver; **nobody has run it on a laptop yet**. See [linux.md](linux.md).
10. Through the kernel's platform profile (Linux 6.8+ on the first Predators, 6.14+ on the AN515-58, or any model with the `acer_wmi.predator_v4=1` option), else through Pulse's driver.
11. The kernel maps Turbo and Eco to its `performance` and `low-power` profiles and handles the Turbo button itself. Pulse's Performance is NitroSense's (`balanced-performance`).
12. The parts that don't need the laptop are tested automatically on Ubuntu. The few differences from Windows are listed in [linux.md](linux.md#what-pulse-does-on-linux).
13. The kernel takes this key and switches power modes with it; Pulse notices, puts the mode back and opens. It needs a kernel that does this on your model.
14. Whichever modes the firmware lists. One AN515-58 owner's laptop lists Turbo.
15. Any laptop with an NVIDIA GPU whose driver allows clock offsets; some models' drivers don't. Off until you switch it on.
16. Only where the firmware answers with a value Pulse knows. The values come from other owners' reports; see [firmware.md](firmware.md#settings).
17. With the two key codes the AN515-58 uses; teach Pulse the keys in Settings > Laptop options if yours differ. Linux needs the names that Pulse's installer adds.
18. On the Nitro V only the keyboard's own key changes the brightness. The firmware refuses the light settings on the ANV15-52, and on another Nitro V they changed nothing. Pulse can only switch "off after 30 seconds without a key press" on and off there. A Nitro V 16 / 17 with a 4-zone keyboard has everything a 4-zone keyboard has.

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
| Nitro V 14 / 15 | ANV14-61, ANV15-41, ANV15-42, ANV15-51, ANV15-52 | one colour (white or blue) | CPU, GPU | NitroSense 5 |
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

| Feature | What's known | Work needed |
|---|---|---|
| CPU overclocking | `SetCPUOverclockingProfile` (24) / `GetCPUOverclockingProfile` (25) exist; nobody has published what they take | Someone with a Predator that has it, recording what PredatorSense sends. Pulse won't try values on people's CPUs |
| Turbo on other 2018 to 2020 Predators | The PH315-53's three calls | A report from each model that the same calls work |
| Other light bars | The PH16-71's calls, and USB lamps | The `features:` line from the log, and which USB devices the laptop has |
| 3+ fans each on its own | Firmware exposes two groups | Only if the firmware turns out to accept per-fan values |

**Everything marked Expected was written from Linux drivers, other tools and owners' reports,
without that laptop at hand.** Pulse asks the firmware first, shows a control only when the answer
makes sense, and reads settings back after changing them. A report that something works is as useful
as one that it doesn't.

---

## Reporting a model

If you run Pulse on a model other than the AN515-58, an issue with these helps:

1. The `machine:`, `features:` and `self-check:` lines from `%APPDATA%\Pulse\pulse.log`
2. What works and what doesn't (fans, modes, lighting, the key, and on a Predator the Turbo button, light bar and logo)
3. The laptop's exact model number (on the sticker underneath, e.g. `AN515-58`)
