# Pulse and NitroSense

Everything NitroSense does, and what Pulse does. PredatorSense and AcerSense cover the same
ground on their laptops.

![Time to open, memory and processor use of both](compare.svg)

| Feature | NitroSense | Pulse |
|---|---|---|
| **Cooling** | | |
| Fan modes Auto, Max, Custom | ✅ | ✅ |
| CPU and GPU fan speed sliders | ✅ | ✅ |
| Fan curves (speed follows temperature) | – | ✅ |
| A curve that learns to stay under your temperature | – | ✅ |
| Safety guard (full fans at 90°) | – | ✅ |
| Live fan rpm | ✅ | ✅ |
| **Power** | | |
| Quiet, Balanced, Performance | ✅ | ✅ |
| Shows the mode actually running (Performance held back on battery) | ✅ | ✅ |
| Windows power mode follows | – | ✅ |
| CPU and GPU clocks | ✅ | ✅ |
| Turbo and Eco modes, Turbo button | ✅ (PredatorSense) | ✅ (not yet tried on a Predator) |
| GPU mode (MUX switch) | ✅ (some models) | ✅ (not yet tried) |
| GPU overclocking | ✅ (PredatorSense) | ✅ (NVIDIA; not yet tried) |
| CPU overclocking | ✅ (some Predators) | – ([why](models.md#not-supported-yet-what-it-would-take)) |
| **Monitoring** | | |
| CPU and GPU temperature and load | ✅ | ✅ |
| History graphs with lowest and highest | ✅ | ✅ |
| Battery, memory, case temperature | – | ✅ |
| Live cut-away of the laptop (fans, heat pipes, chips, keyboard) | – | ✅ |
| Battery wear, charge cycles, and what drains it | – | ✅ |
| **Keyboard lighting** | | |
| Static 4 zones, on / off per zone | ✅ | ✅ |
| Breathing, Neon, Wave, Shifting, Zoom | ✅ | ✅ |
| Speed, direction, brightness | ✅ | ✅ |
| Basic colours, recent colours, colour mixer | ✅ | ✅ |
| One-colour keyboards (brightness, Static, Breathing) | ✅ | ✅ |
| Per-key keyboards, light bar, lid logo | ✅ (PredatorSense) | ✅ (not yet tried on a Predator) |
| Screen glow, Audio, Thermal, Album art | – | ✅ |
| Typing, Aurora, Fire, App colours and five more | – | ✅ |
| Layers: microphone muted, Caps Lock, battery low | – | ✅ |
| Effects you make and share, a different effect on each quarter | – | ✅ |
| Night lighting, a game's keys lit up | – | ✅ |
| Lighting presets, notification flash | – | ✅ |
| Backlight off after 30 s idle | ✅ | ✅ |
| **Games** | | |
| Quick wheel over the game | – | ✅ |
| Game profiles, fps and 1 % low, in-game overlay | – | ✅ |
| Session reports, throttle detector, weekly summary | – | ✅ |
| Game boost | – | ✅ |
| **Settings** | | |
| Windows and Menu keys off | ✅ | ✅ |
| Sticky Keys shortcut off | ✅ | ✅ |
| °C or °F | ✅ | ✅ |
| Shortcut to the audio app | ✅ | ✅ |
| USB charging while off, start-up sound | ✅ | ✅ (not yet tried) |
| Lock key pop-up, charging sounds | – | ✅ |
| **The app** | | |
| Opens with the NitroSense key | ✅ | ✅ (or a key you teach it) |
| Time to open | 6.3 to 13.2 s | 0.07 to 0.10 s |
| Memory with the window open | 171 MB | 30 MB |
| CPU with the window open | 7.0 % | 1.2 % |
| Memory with the window closed | 13 MB (service only) | 29 MB with Screen glow running |
| Runs as administrator with no prompt | ✅ (service) | ✅ (scheduled task) |
| Phone remote, Android app | – | ✅ |
| Quick panel on the tray icon, keyboard shortcuts | – | ✅ |
| Linux | – | ✅ ([not yet tried on a real laptop](linux.md)) |

Measured on a Nitro 5 AN515-58; see [Performance](performance.md), also for the half second a tap of the key
waits by default. "Not yet tried" means written from
what's known about those laptops, without one at hand.

## Only in Pulse

| Feature | What it does |
|---|---|
| **Fan curves** | Five points of temperature against speed per fan, dragged with the mouse or a finger |
| **Learn the curve** | Pulse finds the quietest curve that keeps both chips under the temperature you choose |
| **Safety guard** | In Custom and Curve, full fans at 90° until back below 75° |
| **Screen glow** | Keys follow the colours on screen, zone by zone |
| **Audio lighting** | Spectrum or pulse with beat detection, or album colours |
| **Thermal lighting** | Ice blue to magma with temperature, breathing faster under load |
| **Album art lighting** | Colours from the cover of what's playing |
| **Typing and eight more effects** | Key presses that ripple across the keys, App colours, Load meter, Battery, Aurora, Fire, Airflow, Power mode, Daylight |
| **Effects you make** | Up to four colours, six shapes; share them as small files |
| **Mix** | A different effect on each quarter of the keyboard |
| **Night lighting** | Dimmer or warmer lights between two times |
| **Game keys** | The keys a game is played with light up, the rest dims |
| **Layers** | Microphone muted, Caps Lock and low battery shown on top of the lighting |
| **Lighting presets** | Save and apply lighting by name; game profiles can use them |
| **Notification flash** | Keys pulse on chat and Windows notifications |
| **Quick wheel** | Power, fans, sound, microphone, music and lights in a ring over the game: hold the NitroSense key |
| **Game profiles** | Power, fans and lighting switch while a game is in front, shown with the game's own name and icon |
| **fps and 1 % low** | DirectX 9 to 12, Vulkan and OpenGL |
| **In-game overlay** | Click-through, never steals focus: mode, fps, temperatures, loads, fans |
| **Game boost** | Closes background apps you pick, the polite way, and reports the memory freed |
| **Session reports and weekly summary** | Length, peak and average temperatures, fps, time above 85° |
| **Throttle detector** | Session reports say when the CPU or GPU slowed itself down from heat, for how long and by how much |
| **Cooling health** | Notices when the fans need cleaning |
| **Battery page** | Wear, charge cycles, and which apps drained it in the last seven days |
| **Lock key pop-up, charging sounds** | Caps, Num and Scroll Lock at a glance; six sets of sounds for the charger |
| **Temperature alert** | Keyboard flashes red, the overlay shows why |
| **Windows power mode sync** | Windows' own power mode follows the Acer mode |
| **Phone remote and Android app** | Everything from the phone, plus media keys, lock, sleep, shut down, a second-screen view and alerts |
| **Quick panel and shortcuts** | Temperatures, mode, fans and lighting in one click on the tray icon, or from the keyboard |
| **Teach the key** | Use another key to open Pulse |
| **Reversible install** | Acer's app switched off, and restored exactly on uninstall |
