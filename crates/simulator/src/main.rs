// SPDX-License-Identifier: GPL-3.0-only

//! Draws on a computer what the firmware draws on the Flipper, with the same code.

use std::{env, error::Error, path::Path};

use oxiflipper_design::{Fit, Key, Touch, Turn};
use oxiflipper_ui::{Language, Settings, Shell, System};

mod brand;
mod gallery;
mod sheet;

use sheet::Sheet;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    match env::args().nth(1).as_deref() {
        Some("screens") => screens(&root.join("docs/screens")),
        Some("gallery") => gallery::write(&root.join("docs/design/gallery")),
        Some("brand") => brand::write(&root.join("assets/brand")),
        _ => Err("say what to draw: screens, gallery or brand".into()),
    }
}

/// Each screen in both ways to hold the device and in both languages.
fn screens(folder: &Path) -> Result<(), Box<dyn Error>> {
    const PATHS: [(&str, &[Touch]); 6] = [
        ("home", &[]),
        ("menu", &[Touch::Press(Key::Ok)]),
        ("language", &[Touch::Press(Key::Ok), Touch::Press(Key::Ok)]),
        ("about", &[Touch::Press(Key::Ok), Touch::Press(Key::Up), Touch::Press(Key::Ok)]),
        ("quick", &[Touch::Hold(Key::Back)]),
        ("lock", &[Touch::Hold(Key::Back), Touch::Press(Key::Ok)]),
    ];
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            for (name, touches) in PATHS {
                let settings =
                    Settings { language, turn, sideways: Turn::Landscape, sound: None, code: None, lock_after: None };
                let mut shell = Shell::new(System::new(), settings);
                touches.iter().for_each(|touch| shell.touch(*touch));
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
