//! The uninstall window ("pulse.exe --uninstall", from Settings > Apps). Same look as the
//! setup: confirm, the steps as they happen, then a restart, so Acer's app and its key work
//! again (its service and sign-in tasks start with Windows).

use crate::{UninstallWindow, close_other_pulses, log, model, settings, sys};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::Cell;
use std::time::Duration;

thread_local! {
    // UI thread only: the restart countdown
    static TIMER: Timer = Timer::default();
    static LEFT: Cell<i32> = const { Cell::new(0) };
}

/// Seconds between "Pulse is removed" and the restart, with "Not now" to stop it.
const COUNTDOWN: i32 = 15;

pub fn run(preview: bool) {
    model::init(None);
    let m = model::get();
    let ui = UninstallWindow::new().expect("uninstall window");
    ui.set_model_name(m.name.clone().into());
    ui.set_acer_app(m.acer_app.into());
    // Acer's app comes back if Pulse switched it off (its backup is there)
    ui.set_acer_back(preview || sys::acer_backup_exists());
    ui.set_version(env!("CARGO_PKG_VERSION").into());

    let weak = ui.as_weak();
    ui.on_uninstall(move || {
        let Some(ui) = weak.upgrade() else { return };
        let app = ui.get_acer_app().to_string();
        let acer_back = ui.get_acer_back();
        let keep = ui.get_keep_settings();
        let restart = ui.get_restart();
        let mut steps = vec!["Closing Pulse".to_string()];
        if acer_back {
            steps.push(format!("Switching {app} back on, as it was"));
        }
        steps.push("Removing the start-up task and firewall rules".into());
        steps.push("Removing Pulse from the Start menu and Settings > Apps".into());
        if !keep {
            steps.push("Deleting your Pulse settings".into());
        }
        let n = steps.len() as i32;
        ui.set_steps(ModelRc::new(VecModel::from(steps.iter().map(SharedString::from).collect::<Vec<_>>())));
        ui.set_step(0);
        ui.set_stage(1);

        let w = ui.as_weak();
        // runs on the UI thread once the steps are done
        let finished = move || {
            let Some(ui) = w.upgrade() else { return };
            ui.set_step(n);
            ui.set_stage(2);
            if restart {
                start_countdown(&ui);
            }
        };

        let w = ui.as_weak();
        std::thread::spawn(move || {
            let set = |step: i32| {
                let w = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = w.upgrade() {
                        ui.set_step(step);
                    }
                });
            };
            let mut i = 0;
            let mut next = |work: &dyn Fn()| {
                if !preview {
                    work();
                }
                std::thread::sleep(Duration::from_millis(if preview { 650 } else { 250 }));
                i += 1;
                set(i);
            };
            next(&|| close_other_pulses(true));
            if acer_back {
                next(&sys::restore_nitrosense);
            }
            next(&|| {
                sys::remove_task();
                sys::remove_firewall_rule();
            });
            next(&|| {
                sys::remove_start_menu_entry();
                sys::unregister_uninstall();
                sys::remove_program_data();
            });
            if !keep {
                next(&|| {
                    let _ = std::fs::remove_dir_all(settings::dir());
                });
            }
            if !preview {
                log("uninstalled");
            }
            let _ = slint::invoke_from_event_loop(finished);
        });
    });

    let w = ui.as_weak();
    ui.on_not_now(move || {
        stop_countdown();
        if let Some(ui) = w.upgrade() {
            ui.set_countdown(0);
        }
    });
    ui.on_restart_now(move || {
        stop_countdown();
        finish(preview, true);
    });
    let w = ui.as_weak();
    ui.on_cancel(move || {
        // closing after the removal still removes the folder
        let removed = w.upgrade().map(|ui| ui.get_stage() >= 2).unwrap_or(false);
        if removed {
            finish(preview, false);
        } else {
            let _ = slint::quit_event_loop();
        }
    });

    // "PULSE_SETUP_BMP=dir" with --uninstall-preview: save the screens as images
    if let (true, Some(dir)) = (preview, std::env::var_os("PULSE_SETUP_BMP")) {
        let dir = std::path::PathBuf::from(dir);
        let shots = [(800u64, "uninstall-confirm.bmp", false), (2000, "uninstall-removing.bmp", false), (5200, "uninstall-done.bmp", true)];
        for (ms, name, last) in shots {
            let w = ui.as_weak();
            let path = dir.join(name);
            Timer::single_shot(Duration::from_millis(ms), move || {
                if let Some(ui) = w.upgrade() {
                    if name == "uninstall-removing.bmp" {
                        ui.invoke_uninstall();
                    }
                    if let Ok(buf) = ui.window().take_snapshot() {
                        crate::save_bmp(&path, &buf);
                    }
                    if last {
                        let _ = slint::quit_event_loop();
                    }
                }
            });
        }
    }
    let _ = ui.run();
}

fn start_countdown(ui: &UninstallWindow) {
    LEFT.set(COUNTDOWN);
    ui.set_countdown(COUNTDOWN);
    let w = ui.as_weak();
    TIMER.with(|t| {
        t.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(ui) = w.upgrade() else { return };
            let s = LEFT.get();
            if s <= 0 {
                return;
            }
            LEFT.set(s - 1);
            ui.set_countdown(s - 1);
            if s - 1 == 0 {
                ui.invoke_restart_now();
            }
        })
    });
}

fn stop_countdown() {
    TIMER.with(|t| t.stop());
    LEFT.set(0);
}

/// Removes C:\Program Files\Pulse once this process (which runs from it) has ended, then
/// restarts the laptop if asked. Never touches anything in the preview.
fn finish(preview: bool, restart: bool) {
    if !preview {
        if let Some(dir) = sys::installed_exe().parent() {
            use std::os::windows::process::CommandExt;
            let mut cmd = format!("ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display());
            if restart {
                cmd.push_str(" & shutdown /r /t 0");
            }
            let _ = std::process::Command::new("cmd").args(["/c", &cmd]).creation_flags(0x0800_0000 | 0x0000_0008).spawn();
        }
    }
    let _ = slint::quit_event_loop();
}
