//! Desktop integration: start-up, sticky keys, power mode sync, Acer's own app, the app in front.
//! Windows: sys/win.rs. Linux: sys/linux.rs (the same functions).

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

// ---------------------------------------------------------------- app shortcuts
pub const AUDIO_APPS: [(&str, &str); 3] = [
    ("DTS:X Ultra", "DTSInc.DTSXUltra_t5j2fzbtdg37r!App"),
    ("Realtek Audio Console", "RealtekSemiconductorCorp.RealtekAudioControl_dt26b99r8h8gj!App"),
    ("Purified Voice Console", "AcerIncorporated.AcerPurifiedVoiceConsoleR_48frkmn4z8aw4!App"),
];

/// The system's own shell processes: never offered as apps to make a profile for.
pub fn is_shell_exe(exe: &str) -> bool {
    matches!(
        exe,
        "" | "explorer.exe"
            | "searchhost.exe"
            | "searchapp.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "shellhost.exe"
            | "textinputhost.exe"
            | "applicationframehost.exe"
            | "lockapp.exe"
            | "systemsettings.exe"
            | "taskmgr.exe"
            | "consent.exe"
            | "pulse.exe"
            | "gnome-shell"
            | "plasmashell"
            | "kwin_wayland"
            | "cinnamon"
            | "xfdesktop"
            | "xfce4-panel"
            | "mate-panel"
            | "gnome-control-center"
            | "systemsettings"
    ) || exe.starts_with("pulse")
}
