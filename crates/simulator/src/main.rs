// SPDX-License-Identifier: GPL-3.0-only

//! Draws on a computer what the firmware draws on the Flipper, with the same code.

use std::{env, error::Error, path::Path};

use oxiflipper_design::{Fit, HOLD, Key, Turn};
use oxiflipper_ui::{Language, Settings, Shell, System};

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

/// Each screen in both ways to hold the device and in both languages.
fn screens(folder: &Path) -> Result<(), Box<dyn Error>> {
    // Each key as the person sees it, and for how long it is down.
    const PATHS: [(&str, &[(Key, u32)]); 6] = [
        ("home", &[]),
        ("menu", &[(Key::Ok, 0)]),
        ("language", &[(Key::Ok, 0), (Key::Ok, 0)]),
        ("about", &[(Key::Ok, 0), (Key::Up, 0), (Key::Ok, 0)]),
        ("quick", &[(Key::Back, HOLD)]),
        ("lock", &[(Key::Back, HOLD), (Key::Ok, 0)]),
    ];
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            for (name, keys) in PATHS {
                let settings =
                    Settings { language, turn, is_left_handed: false, sound: None, code: None, lock_after: None };
                let mut shell = Shell::new(System::new(), settings);
                let mut now = 0;
                for (key, length) in keys {
                    let key = turn.pressed(*key);
                    shell.down(key, now);
                    now += length;
                    shell.tick(now);
                    shell.up(key, now);
                }
                // The dolphin draws itself first.
                shell.tick(now + 500);
                let frame = shell.draw();
                // These words are all ours, so they fit whole.
                gallery::check(&format!("{name} in {held}, {suffix}"), &frame, Fit::Whole)?;
                let sheet = Sheet { scale: 4, columns: 1, turn };
                sheet.save(&[frame], &folder.join(format!("{name}.{held}.{suffix}.png")))?;
            }
        }
    }
    Ok(())
}
