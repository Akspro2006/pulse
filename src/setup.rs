//! The setup window. The release's Pulse-Setup.exe is Pulse itself: run from anywhere but
//! Program Files, it installs (or updates) the copy there instead of running.

use crate::{SetupWindow, close_other_pulses, log, model, settings::Settings, sys};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::time::Duration;

pub fn run(preview: bool) {
    model::init(None);
    let m = model::get();
    let ui = SetupWindow::new().expect("setup window");
    ui.set_model_name(m.name.clone().into());
    ui.set_acer_app(m.acer_app.into());
    ui.set_acer_found(sys::nitrosense_installed());
    ui.set_updating(sys::installed_exe().exists());
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    // keep what the person chose last time when updating
    let (st, existed) = Settings::load();
    if existed {
        ui.set_replace(st.replace_nitrosense);
    }
    if sys::task_exists() {
        ui.set_autostart(sys::autostart_enabled());
    }

    let weak = ui.as_weak();
    ui.on_install(move || {
        let Some(ui) = weak.upgrade() else { return };
        let replace = ui.get_replace() && ui.get_acer_found();
        let autostart = ui.get_autostart();
        let app = ui.get_acer_app().to_string();
        let mut steps = vec!["Closing Pulse if it's running".to_string(), "Copying Pulse to Program Files".to_string()];
        if replace {
            steps.push(format!("Saving {app}'s settings and switching it off"));
        } else if ui.get_acer_found() {
            steps.push(format!("Leaving {app} on"));
        }
        steps.push("Letting Pulse start without a permission prompt".into());
        steps.push("Adding Pulse to Settings > Apps and the firewall".into());
        steps.push("Starting Pulse".into());
        ui.set_steps(ModelRc::new(VecModel::from(steps.iter().map(SharedString::from).collect::<Vec<_>>())));
        ui.set_step(0);
        ui.set_stage(1);
        let w = ui.as_weak();
        if preview {
            let n = steps.len() as i32;
            std::thread::spawn(move || {
                for i in 1..=n {
                    std::thread::sleep(Duration::from_millis(700));
                    let w = w.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = w.upgrade() {
                            ui.set_step(i);
                            ui.set_stage(if i == n { 2 } else { 1 });
                        }
                    });
                }
            });
            return;
        }
        std::thread::spawn(move || {
            let set = |step: i32, stage: i32, err: String| {
                let w = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = w.upgrade() {
                        ui.set_step(step);
                        ui.set_stage(stage);
                        ui.set_error(err.into());
                    }
                });
            };
            let mut i = 0;
            let next = |i: &mut i32| {
                *i += 1;
                set(*i, 1, String::new());
                std::thread::sleep(Duration::from_millis(150));
            };
            // 1. close every running Pulse (the installed one too)
            close_other_pulses(true);
            next(&mut i);
            // 2. files and Start menu entry
            if let Err(e) = sys::install_files() {
                log(&format!("setup: {e}"));
                set(i, 3, format!("Couldn't copy Pulse to Program Files: {e}. Close anything using it and run setup again."));
                return;
            }
            next(&mut i);
            // 3. Acer's app (the setting is per person; Pulse also applies it on every start)
            let (mut st, _) = Settings::load();
            if st.replace_nitrosense != replace {
                st.replace_nitrosense = replace;
                st.save();
            }
            if replace {
                sys::disable_nitrosense();
            }
            if steps.len() == 6 {
                next(&mut i);
            }
            // 4. the start-up task
            if let Err(e) = sys::set_autostart(autostart) {
                log(&format!("setup: task: {e}"));
                set(i, 3, format!("Couldn't create Pulse's start-up task: {e}"));
                return;
            }
            next(&mut i);
            // 5. Settings > Apps entry, and the phone remote's firewall rules
            sys::register_uninstall();
            sys::add_firewall_rules(&sys::installed_exe());
            next(&mut i);
            // 6. start it
            sys::run_task();
            std::thread::sleep(Duration::from_millis(800));
            log(&format!("setup: installed {} (replace {replace}, start with Windows {autostart})", env!("CARGO_PKG_VERSION")));
            set(i + 1, 2, String::new());
        });
    });

    ui.on_open_pulse(|| {
        // the task has started Pulse in the tray; ask it for its window
        std::thread::spawn(|| {
            for _ in 0..60 {
                if crate::signal_show_pub() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = slint::invoke_from_event_loop(|| {
                let _ = slint::quit_event_loop();
            });
        });
    });
    // "PULSE_SETUP_BMP=dir": save the choose, installing and done screens as images
    if let (true, Some(dir)) = (preview, std::env::var_os("PULSE_SETUP_BMP")) {
        let dir = std::path::PathBuf::from(dir);
        let w = ui.as_weak();
        let shots = [(800u64, "setup-choose.bmp", false), (2200, "setup-installing.bmp", false), (6800, "setup-done.bmp", true)];
        for (ms, name, last) in shots {
            let w = w.clone();
            let path = dir.join(name);
            slint::Timer::single_shot(Duration::from_millis(ms), move || {
                if let Some(ui) = w.upgrade() {
                    if name == "setup-installing.bmp" || (name == "setup-done.bmp" && ui.get_stage() == 0) {
                        ui.invoke_install();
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
    ui.on_cancel(|| {
        let _ = slint::quit_event_loop();
    });
    let _ = ui.run();
}
