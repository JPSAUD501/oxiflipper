// SPDX-License-Identifier: GPL-3.0-only

//! Draws on a computer what the firmware draws on the Flipper, with the same code.

use std::{env, error::Error, fs, path::Path};

use oxiflipper_catalog::System;
use oxiflipper_design::{Fit, HOLD, Key, Signal, Turn};
use oxiflipper_ui::{App, Language, Says, Settings, Shell};

mod apps;
mod brand;
mod gallery;
mod sheet;

use sheet::Sheet;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    match env::args().nth(1).as_deref() {
        Some("screens") => {
            screens(&root.join("docs/screens"))?;
            apps::write(&root.join("docs/screens/apps"))
        }
        Some("gallery") => gallery::write(&root.join("docs/design/gallery")),
        Some("brand") => brand::write(&root.join("assets/brand")),
        _ => Err("say what to draw: screens, gallery or brand".into()),
    }
}

/// Each screen in both ways to hold the device and in both languages, in a folder for each area.
fn screens(folder: &Path) -> Result<(), Box<dyn Error>> {
    if folder.exists() {
        // What is not a screen any more has no picture.
        fs::remove_dir_all(folder)?;
    }
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            let shell = |system| {
                let settings = Settings::new(language, turn);
                Shell::new(system, settings)
            };
            let save = |mut shell: Shell<System>, area: Option<&str>, words: &str| {
                // The dolphin draws itself first, and what takes a while says so.
                (0..50).for_each(|step| shell.tick(shell_time(step)));
                let look = shell.look(0);
                let (own, screen) = look.name().split_once('.').unwrap_or((look.name(), "first"));
                let (area, screen) = area.map_or((own, screen), |area| (area, own));
                let dash = if words.is_empty() { "" } else { "-" };
                let name = format!("{area}/{screen}{dash}{words}.{held}.{suffix}");
                let frame = shell.draw();
                gallery::check(&name, &frame, Fit::Shortened)?;
                Sheet { scale: 4, columns: 1, turn }.save(&[frame], &folder.join(format!("{name}.png")))
            };
            let mut result = Ok(());
            System::scenes(&mut |words, system| {
                if result.is_ok() {
                    let sends = system.nature().says == Says::Signal(Signal::Sending);
                    let mut shell = shell(system);
                    // Nothing sends by itself, so it stopped, and begins as it does for a person.
                    if sends && shell.draw().meaning(Key::Ok).is_some_and(|meaning| meaning.sends) {
                        shell.tick(HOLD - 100);
                        shell.down(Key::Ok, HOLD - 100);
                        shell.up(Key::Ok, HOLD - 50);
                    }
                    result = save(shell, None, words);
                }
            });
            result?;
            for guest in System::guests() {
                let mut shell = shell(System::default());
                shell.come(guest.scene()).map_err(|problem| format!("a guest has no room: {problem:?}"))?;
                save(shell, None, "")?;
            }

            // What the device shows by itself is the same over every area.
            let mut quick = shell(System::default());
            quick.down(Key::Back, 0);
            quick.tick(HOLD);
            quick.up(Key::Back, HOLD);
            save(quick, Some("shell"), "")?;
            let mut lock = shell(System::default());
            lock.lock();
            save(lock, Some("shell"), "")?;
            let mut acting = shell(System::default());
            acting
                .press_key(0, Key::Ok, false)
                .map_err(|problem| format!("an agent cannot press OK on the first screen: {problem:?}"))?;
            save(acting, Some("shell"), "while-an-agent-acts")?;
        }
    }
    Ok(())
}

/// A tick each hundredth of a second, for half a second.
const fn shell_time(step: u32) -> u32 {
    HOLD + 10 * step
}
