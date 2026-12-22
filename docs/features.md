# Features

Everything Pulse does, in detail. Which laptops support which hardware feature:
[models.md](models.md#feature-support-by-family).

- [The window](#the-window)
- [Cooling](#cooling)
- [Power](#power)
- [Keyboard lighting](#keyboard-lighting)
- [History and insights](#history-and-insights)
- [Games](#games)
- [Alerts](#alerts)
- [Settings](#settings)
- [The NitroSense key](#the-nitrosense-key)
- [Tray](#tray)
- [Phone remote](#phone-remote)
- [Install, start-up and Acer's app](#install-start-up-and-acers-app)

---

## The window

![Cooling](pulse-cooling.png)

The top half is a live cut-away of the laptop:

- **Fans** drawn as real blower fans, spinning at their measured speed, with motion blur that grows with rpm
- **Heat pipes** carrying the CPU and GPU temperature's colour (ice blue, mint, amber, ember, magma) with heat flowing along them
- **Chips** that fill with load, with their temperature
- **RAM** use, **battery**, and the **keyboard** showing the real lighting, zone by zone
- The **power mode's colour** (Quiet blue, Balanced cyan, Performance ember, Turbo pink, Eco green) on the chassis glow, the front light bar and the mode switch

Readouts beside it: fan rpm, CPU and GPU load and clock, the power mode actually running.
The tabs below bring their part of the machine forward. The window opens with a short
start-up animation, respects Windows' "Animation effects" setting, and keeps animating while
you drag it.

Closing the window leaves Pulse in the tray and frees everything the window used.

## Cooling

![Cooling](pulse-cooling.png)

| Fan mode | What happens |
|---|---|
| **Auto** | The laptop's firmware controls the fans |
| **Max** | Both fans at full speed |
| **Custom** | You set the CPU and GPU fan, 0 to 100 % |
| **Curve** | Each fan follows a curve you draw: five points of temperature against speed, dragged with the mouse (or a finger on the phone). Fans speed up at once and slow down gently |

- **Safety guard** (Custom and Curve): if the CPU or GPU reaches 90°, both fans go to full until it's back below 75°.
- Live CPU and GPU fan speed in rpm, and the case temperature.
- The mode and speeds are read back from the laptop at start, and re-applied after sleep.

## Power

![Power](pulse-power.png)

- **Quiet**, **Balanced** and **Performance**, the laptop's own power modes. The switch shows the mode actually running: on battery the firmware may hold Performance back, and a mark shows Balanced is running until the charger is in.
- **Turbo** and **Eco** join them on laptops whose firmware has them. Turbo needs the charger. On Predators the **Turbo button** switches Turbo on, and back to the mode before it.
- Windows' power mode (best power efficiency / balanced / best performance) follows the Acer mode. This can be switched off.
- Live CPU and GPU clock (the GPU shows "--" while it sleeps), CPU and GPU load.
- Battery level, charging, and memory use.

### Graphics
The **Graphics** button, on laptops that have something there:
- **GPU mode**: Hybrid (the built-in graphics drive the screen, the NVIDIA chip rests) or NVIDIA only (more frames, shorter battery life). It changes when the laptop restarts, and Pulse says so.
- **NVIDIA overclock**: up to +200 MHz on the core and +600 MHz on the memory, with Performance and Turbo only or in every mode, always only on the charger. Off by default. It goes through NVIDIA's own driver; voltage, power and temperature limits stay as they are. If the laptop goes down within two minutes of new clocks, Pulse leaves the overclock off at the next start and says so.

## Keyboard lighting

![Lighting](pulse-lighting.png)

### Built into the keyboard
| Effect | Options |
|---|---|
| **Static** | Four zones, each with its own colour and on / off |
| **Breathing** | Colour, speed, brightness |
| **Neon** | Speed, brightness |
| **Wave** | Speed, direction, brightness |
| **Shifting** | Colour, speed, direction, brightness |
| **Zoom** | Colour, speed, brightness |

### Drawn by Pulse
The Lighting tab lists them under **Drawn by Pulse**; the keyboard's own effects are under **Built into the keyboard**.

Each effect is drawn in two ways: as four zones on most laptops (described in this table), and key by key on [per-key keyboards](#on-per-key-keyboards).

| Effect | What it does | Options |
|---|---|---|
| **Screen glow** | The keys follow the colours on screen, zone by zone, left to right. Vivid colours count more, dark scenes dim, letterbox bars and the taskbar are ignored | Reaction (Fast for games, Even, Slow for films), colour (True, Rich, Bold), keep keys lit in dark scenes, swap left and right, one colour for the whole keyboard |
| **Thermal** | Ice blue to magma with temperature, smooth at 30 fps. Breathes slowly at rest, faster under load, pulses quickly past the hottest point | Each chip (CPU left, GPU right, blended) or Hotter chip everywhere; coolest and hottest colour points; Breathe with the load |
| **Audio** | Follows what's playing. Adapts to the volume, detects beats on the bass, eases in and out, glows softly between songs | Style: Spectrum (bass left, treble right, beats flash), Pulse (whole keyboard breathes, beats ripple; warm for bassy songs, cool for bright ones), Album colours. Sensitivity (Low, Normal, High); Glow softly when it's quiet |
| **Album art** | Colours from the cover of what's playing (Spotify, browsers, any player using Windows media controls), crossfading on track change and drifting across the zones | |
| **App colours** | The colours of the icon of the app in front, so each game gets its own look; they crossfade when you switch apps and drift slowly across the keys | Swap left and right |
| **Load meter** | The keys fill from left to right with the load, in the temperature's colour (the Thermal scale). A white mark holds the peak for a moment | CPU, GPU or the busier chip |
| **Battery** | The keys fill with the charge: green when full, amber at half, red when low, breathing below 20 % on battery. While charging, light flows up to the level; plugging in flashes green | |
| **Aurora** | Slow drifting gradients, never the same twice | Palette: Northern lights, Sunset, Ocean, Synthwave; speed |
| **Fire** | Embers flicker from deep red to gold | Burn with the CPU load (brighter and faster as it works harder); speed |
| **Airflow** | A light runs along the keys as fast as the fans spin; a faint breath when they stop | Colour, speed |
| **Power mode** | Quiet blue, Balanced cyan, Performance ember; a new mode sweeps across the keys | |
| **Daylight** | Follows the clock: bright cool white at midday, warm amber in the evening, a dim ember glow at night | |
| **Typing** | Each key press lights its part of the keyboard and spreads to the next zones in new colours, like a chain reaction. Pulse only notes which quarter of the keyboard was pressed, never which key, and keeps nothing | Rainbow or one colour; speed |

#### On per-key keyboards
Pulse works out a colour for every single key, 20 times a second:

- **Screen glow**: each key follows the part of the screen it sits under, top to bottom as well as left to right.
- **Audio**: an equaliser of 16 bands standing on the bottom row, with a white mark falling behind each peak. Pulse style: waves run outwards from the middle.
- **Fire**: flames rise from the bottom row. **Aurora**: curtains of light that sway.
- **Load meter** and **Battery**: the bar ends at a key instead of a quarter; charging light runs up to the level.
- **Airflow**: streaks of air, each row with its own. **Power mode**: the new colour sweeps in at a slant.
- **Typing**: rings spread in all directions. They start from a random spot in the quarter you pressed, since Pulse still never knows which key it was.
- **Daylight**: a soft sun crosses the keys from morning to evening, and a few keys glimmer at night.
- **Thermal**, **Album art** and **App colours**: smooth colour from key to key, with a slight slant.

The window's keyboard shows the same colours, key by key. None of this has been seen on a real per-key laptop yet.

![Screen glow](pulse-glow.png)

### Layers
Small signals on top of the lighting (the **Layers** button on the Lighting tab). They show over Static and every effect Pulse draws; the keyboard's own effects run without them.
- **Microphone muted**: the right of the keyboard glows red while the default microphone is muted (on by default). On per-key keyboards only the eight keys at the top right.
- **Caps Lock**: the left of the keyboard turns white while Caps Lock is on. On per-key keyboards only the Caps Lock key.
- **Battery low**: two amber pulses at 20 % and three at 10 % on battery, with any effect (on by default).

### Also
- **Fn + keyboard light keys** (Fn+F9 / F10 on the AN515-58) move Pulse's brightness too, in steps of 20 %, so the app always shows what the keyboard does. If your laptop's keys aren't recognised, teach Pulse the two keys in Settings > Laptop options.
- **Colours**: nine basic colours, nine recent colours (remembered), and a full colour mixer (hue, saturation, brightness, hex).
- **Presets**: save the current lighting under a name; apply in one click from the Lighting tab or the phone. Game profiles can use a preset.
- **Notification flash**: the keys pulse when a chat app flashes in the taskbar or a Windows notification appears (title changes don't count). Colour selectable.
- **Backlight timeout**: the keyboard light goes off after 30 seconds without input and comes back with any key or mouse move.
- **One-colour keyboards** (white, red or blue) get Static and Breathing with brightness, and the drawn keyboard lights in that colour. 
- **Per-key keyboards** (Predator Helios 16 / 18, Triton 17 X): every effect runs smoothly across the keys, and with Static you can **paint single keys**: pick a colour and click or drag over the keyboard picture; a click on a key that has the colour clears it. Presets keep painted keys.
- **Light bar and lid logo** (Predators that have them): leave each as it is, let it follow the keyboard, give it its own colour and brightness, or switch it off.

## History and insights

![History](pulse-history.png)

- **Graphs**: CPU and GPU temperature and load, scrolling, with the lowest and highest temperature above each.
- **Game session reports**: when a game closes (or has been in the background over a minute), Pulse records its length, peak and average temperatures, minutes above 85°, average fan speed and fps. Shown on the History page and the phone; a short note on the laptop.
- **Throttle detector**: during a session Pulse learns each chip's normal top clock under load. If the CPU (at 90° or more) or the GPU (at 84° or more) runs over 15 % slower than that while busy, it counts as slowing down from heat. The report says for how long and by how much, e.g. "The CPU slowed down from heat for 4 min (up to 18% slower)".
- **Weekly summary**: hours of games against the week before, number of sessions, the hottest session, average fps, minutes above 85°, most played, cooling health.
- **Cooling health** (dust check): every day Pulse notes the average temperature when the fans run at 80 % or more of their top speed under heavy load. After eight days it compares the first five with the last five: 4° warmer is "watch", 7° warmer is "clean the fans".

## Games

![Automate](pulse-automate.png)

- **Game profiles**: pick an app; while it's in front, Pulse switches the power mode, fan mode and lighting (or a lighting preset) and switches back after. Apps show with their own name and icon ("VALORANT", not "valorant.exe"), read from the app itself, in the window and on the phone.
- **Frame rate**: frames per second and 1 % low of the app in front. DirectX 9 to 12, **Vulkan and OpenGL** games are all counted, from Windows' own graphics events (as PresentMon does). Each game is counted from one source, so frames are never counted twice.
- **In-game overlay** (`Ctrl+Alt+O`): power mode, fps and 1 % low, CPU and GPU temperature and load, fan speeds. Click-through, never takes focus from the game, on the screen the game is on. Turns red with a message when a temperature alert fires. The **Overlay** button on the Automate tab picks the corner, size (small, normal, large), opacity (40 to 100 %) and which rows show.
- **Game boost**: lists apps with open windows using 200 MB or more (leaving out the game, your profiled apps and a keep list), closes the ones you pick the polite way (like their close button), and reports how much memory was freed. Offered automatically when a game profile starts and 800 MB or more could be freed.

![Overlay](pulse-overlay.png)

## Alerts

- **Temperature alert**: if the CPU or GPU stays at your limit (default 90°) for 8 seconds, the keyboard flashes red and the overlay appears with the reason.
- On the phone: too hot, battery at 15 %, session report, cooling warning, weekly summary.

## Settings

![Settings](pulse-settings.png)

| Setting | |
|---|---|
| NitroSense key | Shows what opens Pulse; **Teach the key** to use another key |
| Replace NitroSense | Switches Acer's app off (on by default); off restores it |
| Temperatures in | °C or °F, everywhere |
| Windows and Menu keys | Off while gaming, so a stray press doesn't drop you to the desktop |
| Sticky keys shortcut | Windows' Shift ×5 shortcut on or off |
| Keyboard light timeout | Off after 30 s without input |
| **Laptop options** | USB charging while the laptop is off (never, or until the battery is at 30, 20 or 10 %), the start-up sound, and teaching the keyboard light keys. Shows only what your laptop has |
| Start with Windows | In the tray at sign-in |
| Overlay, notification flash, alert temperature | As above |
| Shortcuts and tray | Keyboard shortcuts on or off; the tray icon opens the quick panel or the window |

### Keyboard shortcuts
Work everywhere, in games too. They need the left Alt key, so AltGr characters (€ and so on) still type.

| Keys | |
|---|---|
| `Ctrl+Alt+P` | Next power mode; the keys flash its colour |
| `Ctrl+Alt+E` | Next lighting effect |
| `Ctrl+Alt+K` | Keyboard lights off, and back on at the brightness they had |
| `Ctrl+Alt+O` | Show or hide the overlay |

The **speaker button** in the title bar opens the laptop's audio app (DTS:X Ultra, Realtek Audio Console or Acer Purified Voice, whichever is installed).

## The NitroSense key

Pressing it opens Pulse (on Predators, the PredatorSense key). The key reaches Pulse as a
firmware event, which Pulse switches on at start and after sleep, as Acer's service did.
**Teach the key** lets you use another key instead. Ordinary keys (letters, Win, Shift and so on)
are refused, so a stray press can't take over a key you type with. Pulse compares key codes
only; it never records what you type.

## Tray

The tray icon shows the keyboard's live colours. Clicking it opens the **quick panel**, a small
panel like Windows' own quick settings: CPU and GPU temperature, load and fans, power mode,
fan mode, lighting effect (previous / next) and brightness. It closes when you click elsewhere.
Double-click the icon (or **Open Pulse**) for the full window. The quick panel can be switched
off in Settings > Shortcuts and tray; then a click opens the window.

The right-click menu switches power mode, fan mode and lighting effect, opens the window, and quits.

## Phone remote

See [phone.md](phone.md): everything the window does from your phone, a now-playing strip,
lock / sleep / shut down, a second-screen view, alerts, and an Android app.

## Install, start-up and Acer's app

- **Setup**: one file, one permission prompt; choices for switching off Acer's app and starting with Windows. Updating keeps settings.
- **No prompts after install**: Pulse runs as administrator through its scheduled task, at sign-in and whenever it's opened.
- **Always there for the key**: started at sign-in, restarted if it ever crashes, key reports switched back on after sleep.
- **Acer's app switched off reversibly**: its state is saved first; uninstalling restores it exactly.
- **Uninstall** from Settings > Apps.
- **Cleans up** after updates.
