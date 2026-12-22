# Phone remote and Android app

Control the laptop from your phone, on the same Wi-Fi: everything the window does, plus a few
things only a phone is good for.

![The phone page: cooling, lighting and history](pulse-phone.png)

## Set it up

1. In Pulse, click the **phone button** in the title bar (top right) and switch on **Phone remote**.
   A QR code and an address (like `http://192.168.1.20:47821`) appear.
2. On the phone, either:
   - **Android app** (recommended): install `Pulse.apk` from the [latest release](https://github.com/Akspro2006/pulse/releases/latest)
     (Android asks to allow installing from your browser or file manager the first time).
     Open it and tap **Scan code**, then point the phone at the code. If the scanner isn't available on
     the phone, **Open camera** uses the camera app: tap the link it finds and choose Pulse.
     You can also type the address.
   - **Any phone browser**: scan the code with the camera and open the link, then add the page to the
     home screen.
3. Done. The phone stays paired; it reconnects by itself when the laptop is back on the Wi-Fi.

**New code** (under the QR code) unpairs every phone at once.

## What's on the phone

| Page | What's there |
|---|---|
| Cooling | Live fans and temperatures, fan mode, speeds, curves you drag with a finger, safety guard |
| Power | Power mode (Turbo and Eco where the laptop has them), GPU mode, NVIDIA overclock, battery, memory, CPU and GPU clocks |
| Lighting | Every effect with speed, direction, zones, colours, recent colours, presets, Screen glow, Audio, Thermal and Album art options, light bar and lid logo |
| History | 90-second graphs, game session reports, weekly summary card |
| Automate | Game profiles (add, change, remove), game boost |
| Settings | Pulse's settings, including Teach the key, USB charging while off and the start-up sound |

Only on the laptop: painting single keys, and teaching the keyboard light keys.

On every page: a **now-playing strip** (play / pause, skip, volume, mute) and the **laptop**
controls: lock, screen off, sleep, and shut down (sleep and shut down need a second tap; shut down
waits a minute and can be cancelled).

**Display** turns the phone into a second screen: big live temperatures, loads, fans, power
mode, fps and a graph, landscape, screen kept on.

<img src="pulse-phone-display.png" width="640" alt="The Display view">

**Alerts**: too hot, battery at 15 %, game session report, cooling warning, weekly summary. A banner
and vibration while Pulse is open on the phone; in the Android app also as phone notifications.
Each kind can be switched off on the phone.

## The Android app

A small app (about 100 KB) around the phone page the laptop serves, adding:

- a built-in QR scanner (or the camera app as a fallback), and remembering the laptop
- real phone notifications for alerts
- keeping the screen on for the Display view
- opening Pulse pairing links straight from the camera
- a **home-screen widget**: CPU and GPU temperature and load, fan speeds and the power mode.
  It updates every 30 minutes, when you leave the app, and when you tap the readings; tap
  "Pulse" to open the app. Away from the laptop's Wi-Fi it shows the last readings, marked Offline.
- a **quick-settings tile**, "Laptop power": shows the power mode, and a tap switches to the next
  one your laptop has. Add it by editing the tiles in the notification shade.

The widget and tile use the same pairing key and API as the page; the key is kept in the app's
private storage and forgotten when you tap Unpair.

It needs Android 8 or newer. Permissions: network, camera (only when you tap Scan code),
notifications, vibration. Source: `android/`.

## Security

- The laptop answers only devices on the **local network**. The setup adds two firewall rules for
  Pulse, so Windows never shows its "Allow access?" box: one allows port 47821 from the local
  subnet on **Private** and Domain networks, the other blocks Pulse on **Public** networks, where
  the phone can't connect. Nothing is reachable while the remote is off, because Pulse only
  listens when it's on. Uninstalling removes both rules.
- Every request must carry the **pairing key**: 128 random bits made when the remote is first
  switched on. The QR code carries it in the link's `#k=` part, which browsers never send over the
  network; the page keeps it on the phone and sends it in a request header. Requests without the
  right key are refused.
- The phone talks to the laptop directly; nothing goes through the internet.

## For developers

| Endpoint | |
|---|---|
| `GET /` | The phone page (`phone/index.html`, built into `pulse.exe`) |
| `GET /api/state` | Live readings and settings as JSON. Header `X-Pulse-Key: <key>` |
| `POST /api/do` | A change as JSON, for example `{"profile": 2}`. Same header |

The demo serves the page on this computer only: `PULSE_REMOTE=1 pulse.exe --snapshot demo`,
then open `http://127.0.0.1:47822/#k=<PULSE_REMOTE_KEY>`.
