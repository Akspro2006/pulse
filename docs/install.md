# Installing on Windows

On Linux it's [one command](linux.md#install). For the phone, see [phone.md](phone.md).

- [Install](#install)
- [What setup does](#what-setup-does)
- [Why there's no UAC prompt after install](#why-theres-no-uac-prompt-after-install)
- [Update](#update)
- [Uninstall](#uninstall)

## Install

**Requirements:** an Acer Nitro, Predator or ALG gaming laptop ([list](models.md#model-list)),
Windows 10 or 11 (64-bit), an administrator account for the one-time install.

1. Download **`Pulse-Setup-<version>.exe`** from the [latest release](https://github.com/Akspro2006/pulse/releases/latest).
2. Run it. Windows asks for permission once (UAC). **This is the only time it asks.**
3. Choose what setup does, then click **Install**:
   - **Switch off NitroSense** (or PredatorSense / AcerSense, whichever your laptop has).
     Its settings are saved first, and uninstalling Pulse switches it back on exactly as it was.
   - **Start with Windows**: Pulse starts in the tray at sign-in, ready for the key.
4. Click **Open Pulse**, or press the **NitroSense key**.

<table>
<tr>
<td><img src="setup-choose.png" alt="Setup: choose"></td>
<td><img src="setup-installing.png" alt="Setup: installing"></td>
<td><img src="setup-done.png" alt="Setup: done"></td>
</tr>
</table>

**"Windows protected your PC"?** Windows SmartScreen shows this for apps that aren't signed with a
code-signing certificate. Click **More info**, then **Run anyway**. Pulse applied to the
[SignPath Foundation](https://signpath.org/), which signs open-source projects for free, but was turned down for
now because it isn't well known enough yet. GitHub Actions has built every release since 1.8.0 from this
repository, and `SHA256SUMS.txt` in each release lets you check the download. See the
[code signing policy](../CODE_SIGNING_POLICY.md).

To check a download, compare what this prints with the line in `SHA256SUMS.txt`:

```powershell
Get-FileHash .\Pulse-Setup-1.12.4.exe
```

## What setup does

| Step | Detail |
|---|---|
| Closes Pulse | Any running copy, so it can be replaced |
| Copies Pulse | To `C:\Program Files\Pulse\pulse.exe` (a folder only administrators can change) and adds a Start menu entry |
| Switches off Acer's app | Saves how it was set up to `C:\ProgramData\Pulse\acer-app-backup.json`, then sets its services to Disabled (`PSSvc`; for version 5 `AASSvc`, `AcerLightingService` and `ASMSvc`; any other `Acer\*Sense*` service), stops them, turns off the NitroSense / PredatorSense / AcerSense sign-in tasks and closes the app. Care Center, Quick Access and other Acer services stay on. **Nothing is deleted** |
| Start-up task | Creates the scheduled task **Pulse Control Center**: runs Pulse as administrator, at sign-in if you chose that, and whenever you open Pulse |
| Settings > Apps | Adds Pulse to the installed apps list, with an Uninstall button |
| Firewall | Allows the phone remote's port from your home network (Private networks only) and blocks Pulse on Public networks, so Windows never asks "Allow access?" |
| Starts Pulse | In the tray |

## Why there's no UAC prompt after install

Fan control, power modes, the fps counter and the overlay need administrator rights. Acer's
apps get them from a Windows service that runs as SYSTEM. Pulse uses Windows' Task Scheduler
instead: during setup, with your one-time permission, it registers a task that runs Pulse
**with highest privileges** for your account. Windows starts that task without asking.

| You | What happens |
|---|---|
| Sign in | The task starts Pulse in the tray, as administrator |
| Open Pulse from the Start menu, search or taskbar | The Start menu entry starts as a normal user, sees Pulse already running (or starts the task) and opens the window. No prompt |
| Press the NitroSense key | The running Pulse opens its window |
| Pulse crashes | The task restarts it within a minute (up to 10 times) |

The task can only start `C:\Program Files\Pulse\pulse.exe`, which only administrators can
replace, so it can't be used to run anything else with your rights.

## Update

Download and run the newer `Pulse-Setup`. It shows **Update**, keeps your settings and your
earlier choices, and replaces the running copy.

## Uninstall

**Settings > Apps > Installed apps > Pulse > Uninstall** (Windows asks for permission once).
The uninstaller looks like the setup: choose whether to **keep your Pulse settings** and whether to
**restart when done**, then watch each step.

<table>
<tr>
<td><img src="uninstall-confirm.png" alt="Uninstall: confirm"></td>
<td><img src="uninstall-removing.png" alt="Uninstall: removing"></td>
<td><img src="uninstall-done.png" alt="Uninstall: done"></td>
</tr>
</table>

It:

- closes Pulse and removes its task, firewall rules, Start menu entry, Settings > Apps entry and the `C:\Program Files\Pulse` folder
- switches NitroSense / PredatorSense / AcerSense back on **exactly as it was**, from the saved
  backup: each service's start type (including delayed start), whether it was running, and which sign-in tasks were on
- keeps your Pulse settings in `%APPDATA%\Pulse` in case you install again, unless you switch **Keep my Pulse settings** off
- restarts the laptop 15 seconds after it's done, so Acer's app and its key work again. **Not now**
  stops the countdown; Acer's app then starts at your next sign-in.

**Switching Acer's app back on without uninstalling:** Settings > **Replace NitroSense** off.
