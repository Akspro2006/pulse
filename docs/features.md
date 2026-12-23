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

<img src="hero.webp" width="100%" alt="Pulse's window, moving">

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

![A curve that Pulse is learning](pulse-learn.png)

- **Learn the curve** (Curve): choose a temperature from 65° to 85°, and Pulse finds the quietest curve that keeps both chips under it.
  - It watches how warm each chip runs. Steady and cool for a while: the curve comes down a little at that temperature. Too warm: it goes up. That takes a few hours of normal use, and goes on slowly after.
  - Over the target the fans speed up at once, before anything is learned. The curve never falls below a floor that rises with the temperature, and is always 100 % at 90°.
  - Your own curve is kept apart. **Keep as mine** turns the learned one into yours, to change by hand; **Start again** forgets what was learned.
  - A laptop at full load can be hotter than the target even with the fans at full speed. Then they simply run at full speed.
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

### Battery
<img src="pulse-battery.png" width="640" alt="The battery page">

The **Battery** button:
- **Wear**: how much the battery holds now, in % and Wh, next to what it held when new, and its charge cycles. Some batteries don't report one of these; then Pulse says so.
- What it uses now, and about how long it will last.
- **What uses it most**: apps, the system, and the screen with the laptop itself, over the last seven days on battery. It is an estimate: what the laptop draws beyond its quietest moment is shared out by each program's use of the processor and, on Windows, the graphics. **Start over** clears it. The list is kept in `battery.json` beside the settings, on the laptop only.

### Graphics
<img src="pulse-graphics.png" width="520" alt="Graphics: GPU mode and NVIDIA overclock">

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

#### Effects you make
<img src="pulse-effect-maker.png" width="520" alt="The effect maker">

**My effects**, in the same list, holds effects of your own; four are there to start from.

- **Make an effect**: one to four colours, a shape (Flow, Breathe, Chase, Rings, Twinkle, Blocks), a direction, the size, the speed, and soft or hard edges. The keyboard in the sheet shows it as you change it, in four zones or key by key like your own keyboard.
- **Share** saves an effect as a small `.pulsefx` file to send to someone, and **Open a file** adds one you got. The file holds only the effect's name, colours and numbers. Pulse checks every value, so a damaged or odd file can't do harm.
- Presets keep the effect they were saved with. The phone can choose between your effects.
- On Linux the file window comes from `zenity` or `kdialog`, whichever is installed.

#### Mix
**Mix** puts a different effect on each quarter of the keyboard, such as the temperature on the left and music on the right. Click a quarter, on the keyboard or in the list, then its effect. "One colour" keeps a quarter still, in a colour you pick.

- Every effect Pulse draws can take a quarter, your own too. The keyboard's built-in effects can't, as they always fill all of it.
- Each effect keeps the options set on its own page. Brightness and speed count for all of them.
- The load meter, the battery and the music are squeezed to fit their part, or two or three quarters side by side if you give them the same one.
- Presets and game profiles keep the mix.

#### On per-key keyboards
<img src="effects.webp" width="100%" alt="Aurora, Fire, Vortex, Lava lamp, Code rain and Load meter, as Pulse draws them for a per-key keyboard">

Pulse works out a colour for every single key, 20 times a second:

- **Screen glow**: each key follows the part of the screen it sits under, top to bottom as well as left to right.
- **Audio**: an equaliser of 16 bands standing on the bottom row, with a white mark falling behind each peak. Pulse style: waves run outwards from the middle.
- **Fire**: flames rise from the bottom row. **Aurora**: curtains of light that sway.
- **Load meter** and **Battery**: the bar ends at a key instead of a quarter; charging light runs up to the level.
- **Airflow**: streaks of air, each row with its own. **Power mode**: the new colour sweeps in at a slant.
- **Typing**: rings spread in all directions. They start from a random spot in the quarter you pressed, since Pulse still never knows which key it was.
- **Daylight**: a soft sun crosses the keys from morning to evening, and a few keys glimmer at night.
- **Thermal**, **Album art** and **App colours**: smooth colour from key to key, with a slight slant.

Six more effects are only offered there, under **Single keys**:

| Effect | What it does | Options |
|---|---|---|
| **Code rain** | Drops of light fall down the keys, each column at its own pace | Colour, speed |
| **Fireworks** | Rockets climb from the bottom row and burst | Speed |
| **Lava lamp** | Slow blobs drift, meet and part | Aurora's palettes; speed |
| **Starlight** | Single keys flare up like stars and fade | Colour, speed |
| **Snake** | A snake hunts for its food by itself, and grows until it starts again | Speed |
| **Vortex** | Every colour, winding into the middle | Speed |

The window's keyboard shows the same colours, key by key. None of this has been seen on a real per-key laptop yet.

![Pulse with a per-key keyboard](pulse-per-key.png)

### Layers
<img src="pulse-layers.png" width="460" alt="Lighting layers">

Small signals on top of the lighting (the **Layers** button on the Lighting tab). They show over Static and every effect Pulse draws; the keyboard's own effects run without them.
- **Microphone muted**: the right of the keyboard glows red while the default microphone is muted (on by default). On per-key keyboards only the eight keys at the top right.
- **Caps Lock**: the left of the keyboard turns white while Caps Lock is on. On per-key keyboards only the Caps Lock key.
- **Game keys** (off by default): while a game profile is on, the keys that game is played with light up in a colour you choose and the rest dims.
  - Kinds: Shooter (WASD, R, G, E, Q, Space, Shift, Ctrl, 1 to 5), MOBA (QWER, D, F, B, Space, Tab, 1 to 6), Racing (WASD, arrows, Space, Shift, C) and Adventure (WASD, E, F, Space, Shift, Tab, M, I).
  - **Auto** goes by the game's name or the folder it's installed in, and leaves other apps alone. The Automate tab sets the kind for each game.
  - Pulse can't read the keys you set inside a game; these are the usual ones. On four zones it lights the quarters where the main keys are.
- **Battery low**: two amber pulses at 20 % and three at 10 % on battery, with any effect (on by default).

### Night lighting
<img src="pulse-night.png" width="460" alt="Night lighting">

The **Night** button on the Lighting tab. Between two times you choose (21:00 to 07:00 to begin with), the keyboard, light bar and logo get no brighter than a limit. The lighting stays the same, or becomes a warm glow or one of your presets. By day your usual lighting is back.

If you change the lighting by hand at night, yours stays until the next evening. A game profile's effect counts over it, at the night's brightness; a preset in a game profile brings its own.

### Also
- **Fn + keyboard light keys** (Fn+F9 / F10 on the AN515-58) move Pulse's brightness too, in steps of 20 %, so the app always shows what the keyboard does. If your laptop's keys aren't recognised, teach Pulse the two keys in Settings > Laptop options.
- **Colours**: nine basic colours, nine recent colours (remembered), and a full colour mixer (hue, saturation, brightness, hex).
- **Presets**: save the current lighting under a name; apply in one click from the Lighting tab or the phone. Game profiles can use a preset.
- **Notification flash**: the keys pulse when a chat app flashes in the taskbar or a Windows notification appears (title changes don't count). Colour selectable.
- **Backlight timeout**: the keyboard light goes off after 30 seconds without input and comes back with any key or mouse move.
- **One-colour keyboards** (white, red or blue) get Static and Breathing with brightness, and the drawn keyboard lights in that colour. 
- **Per-key keyboards** (Predator Helios 16 / 18, Triton 17 X): every effect runs smoothly across the keys, and with Static you can **paint single keys**: pick a colour and click or drag over the keyboard picture; a click on a key that has the colour clears it. Presets keep painted keys.
- **Light bar and lid logo** (Predators that have them): leave each as it is, let it follow the keyboard, give it its own colour, an effect of its own, or switch it off. The sheet shows a laptop with both lights as they shine at that moment; click either to choose it. The front edge of the window's laptop shows the bar too.
  - Effects for both: Breathing, Heartbeat, Rainbow, Fire, Aurora, Temperature, Load, Battery, Power mode, Music and Beat. The bar also has Scanner, Comet and Ripple, which travel along it. Speed, brightness and, where it makes sense, colour.
  - **Music** and **Beat** follow the sound playing, whatever the keyboard shows: Music has the bass in the middle and the treble at the ends, Beat flashes in your colour. Pulse listens only while one of them is on, and keeps nothing.
  - A bar or logo that sits behind the laptop's firmware (PH16-71) changes twice a second at most, so calm effects look best there.

<img src="pulse-light-bar.png" width="520" alt="Light bar and logo">

- **Predator demo**: `pulse --demo` in a terminal opens a second Pulse window that shows every light and mode a Predator can have, with made-up readings. It touches no hardware, saves nothing, leaves the keys to the real Pulse, and closing it ends it.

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

<img src="pulse-overlay-options.png" width="520" alt="Overlay options">

## Alerts

- **Temperature alert**: if the CPU or GPU stays at your limit (default 90°) for 8 seconds, the keyboard flashes red and the overlay appears with the reason.
- On the phone: too hot, battery at 15 %, session report, cooling warning, weekly summary.

## Settings

![Settings](pulse-settings.png)

| Setting | |
|---|---|
| The NitroSense key | Shows what opens Pulse; **Teach the key** to use another key |
| Replace NitroSense | Switches Acer's app off (on by default); off restores it |
| Temperatures in | °C or °F, everywhere |
| Windows and Menu keys | Off while gaming, so a stray press doesn't drop you to the desktop |
| Sticky keys shortcut | Windows' Shift ×5 shortcut on or off |
| Keyboard light timeout | Off after 30 s without input |
| **Laptop options** | USB charging while the laptop is off (never, or until the battery is at 30, 20 or 10 %), the start-up sound, and teaching the keyboard light keys. Shows only what your laptop has |
| Start with Windows | In the tray at sign-in |
| **Pop-ups and sounds** | **Lock key pop-up**: a key that presses down and lights up at the bottom of the screen for two seconds when Caps, Num or Scroll Lock changes, with what that means for typing (on by default). It takes no clicks and no focus. **Charging sounds**: see below |
| Overlay, notification flash, alert temperature | As above |
| Shortcuts | Keyboard shortcuts on or off; what the NitroSense key opens; the tray icon opens the quick panel or the window |

### Charging sounds
<img src="pulse-sounds.png" width="520" alt="Pop-ups and sounds">

Pulse plays a sound of its own when the charger goes in, and another when it comes out (on by default). There are six sets, Glass, Power up, Marimba, Arcade, Reactor and Soft, plus "No sound". The two moments are chosen separately, with a volume, and a click plays them.

- **In place of the system's**: on Windows, Pulse mutes "System sounds" in the volume mixer for 2.5 seconds as the charger goes in or out, and the helper of Realtek's sound driver, which has a charger sound of its own, for 6 seconds. Then it switches them back on. A docking station's own sound is muted along with it. On Linux it switches off the desktop's plug and unplug sounds for your account while the option is on, the way sound themes provide for it, and in Linux Mint's own sound settings.
- A beep made by the laptop's own hardware can't be changed by any program.
- Pulse makes the sounds itself, note by note; there are no recordings in it.

### Keyboard shortcuts
<img src="pulse-shortcuts.png" width="460" alt="Shortcuts">

Work everywhere, in games too. They need the left Alt key, so AltGr characters (€ and so on) still type.

| Keys | |
|---|---|
| `Ctrl+Alt+P` | Next power mode; the keys flash its colour |
| `Ctrl+Alt+E` | Next lighting effect |
| `Ctrl+Alt+K` | Keyboard lights off, and back on at the brightness they had |
| `Ctrl+Alt+W` | The [quick wheel](#the-quick-wheel) |
| `Ctrl+Alt+O` | Show or hide the overlay |

The **speaker button** in the title bar opens the laptop's audio app (DTS:X Ultra, Realtek Audio Console or Acer Purified Voice, whichever is installed).

## The NitroSense key

Pressing it opens Pulse (on Predators, the PredatorSense key). Depending on the model, the key
reaches Pulse as a firmware event, which Pulse switches on at start and after sleep, as a key press,
or from a small device of Acer's own; Pulse listens for all of them. Should Acer's app open for the
same press all the same, Pulse closes it and switches off what started it.
**Teach the key** lets you use another key instead. Ordinary keys (letters, Win, Shift and so on)
are refused, so a stray press can't take over a key you type with. Pulse compares key codes
only; it never records what you type.

### The quick wheel
<img src="wheel.webp" width="440" alt="The quick wheel, going through its parts">

A ring around the mouse, over the game, for the things worth changing mid-match: power
mode, fans, overlay, sound, music, microphone, keyboard lights and effect. Bars on the rim show
how far each is turned up, and two arcs around the middle the temperatures. Only what your laptop
has is shown.

- **Opening it**: hold the NitroSense key, or press `Ctrl+Alt+W`. While an app is full screen or
  has a game profile, a tap of the key opens it too. Pressing the key again in the wheel opens
  Pulse. Settings > Shortcuts sets what the key does: always Pulse, hold for the wheel, or always
  the wheel. (The key never says that it was let go, only that it is still down, so with "hold for
  the wheel" a tap opens Pulse after half a second, once it is clear that it isn't a hold.)
- **Where it opens**: around the mouse pointer, on whichever screen that is. Near an edge or a
  corner it moves in just far enough to be seen whole. In a game that hides the pointer, it opens
  in the middle of the game's screen.
- **Using it**: ← → choose, ↑ ↓ or Enter change, 1 to 8 change a part at once, Esc closes. Where
  a mouse pointer shows, hover, click and scroll work too. It closes by itself after six seconds.
- **Windows**: the game keeps the focus. Only while the wheel is open, the arrows, Enter, Esc and
  1 to 8 go to it and not to the game; every other key still reaches the game. In a game that
  hides the pointer, clicks go to the game.
- **Linux**: the wheel takes the focus while it is open, as Pulse's key helper never holds keys
  back. It needs X11 or XWayland, and can't tell that a native Wayland app is full screen: give
  the game a profile, or use the shortcut.
- A game in exclusive full screen covers the wheel, as it does every overlay; use borderless or
  windowed full screen.

## Tray

<img src="pulse-quick-panel.png" width="300" alt="The quick panel">

The tray icon shows the keyboard's live colours. Clicking it opens the **quick panel**, a small
panel like Windows' own quick settings: CPU and GPU temperature, load and fans, power mode,
fan mode, lighting effect (previous / next) and brightness. It closes when you click elsewhere.
Double-click the icon (or **Open Pulse**) for the full window. The quick panel can be switched
off in Settings > Shortcuts; then a click opens the window.

The right-click menu switches power mode, fan mode and lighting effect, opens the window, and quits.

## Phone remote

![The phone page](pulse-phone.png)

See [phone.md](phone.md): everything the window does from your phone, a now-playing strip,
lock / sleep / shut down, a second-screen view, alerts, and an Android app.

## Install, start-up and Acer's app

Step by step, with pictures: [install.md](install.md).

- **Setup**: one file, one permission prompt; choices for switching off Acer's app and starting with Windows. Updating keeps settings.
- **No prompts after install**: Pulse runs as administrator through its scheduled task, at sign-in and whenever it's opened.
- **Always there for the key**: started at sign-in, restarted if it ever crashes, key reports switched back on after sleep.
- **Acer's app switched off reversibly**: its state is saved first; uninstalling restores it exactly.
- **Uninstall** from Settings > Apps.
- **Cleans up** after updates.
