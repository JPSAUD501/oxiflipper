// SPDX-License-Identifier: GPL-3.0-only

//! The settings, in the file of Momentum's app.

use oxiflipper_files::{Data, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "color_guess.conf";
const VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub vibrates: bool,
    pub is_lit: bool,
    /// Only somebody who changed the file by hand can turn this off, and then the app leaves the file alone.
    pub saves: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { vibrates: true, is_lit: true, saves: true }
    }
}

/// As Momentum reads it: any version from the first one on, whatever the file is called inside, and only a 1 is on.
/// What is not there, or is not a number, is as it is at the first start. The fields may be in any order, which
/// Momentum does not take.
pub fn read(files: &mut dyn Files) -> Settings {
    let mut settings = Settings::default();
    let (mut has_type, mut version) = (false, 0);
    let result = read_lines::<96>(files, FILE, |part| {
        let Some(field) = part.field else { return Ok(()) };
        has_type |= field.key == "Filetype";
        let Ok(value) = field.value.numbers::<u32>().one() else { return Ok(()) };
        match field.key {
            "Version" => version = value,
            "Haptic" => settings.vibrates = value == 1,
            "Led" => settings.is_lit = value == 1,
            "SaveSettings" => settings.saves = value != 0,
            _ => {}
        }
        Ok(())
    });
    if result.is_ok() && has_type && version >= VERSION { settings } else { Settings::default() }
}

pub fn save(files: &mut dyn Files, settings: Settings) -> Result<(), Trouble> {
    // The card may be another one than when the app opened.
    if !read(files).saves {
        return Ok(());
    }
    let number = |is_on: bool| Data::Number(is_on.into());
    let fields = [
        Line::Field("Haptic", number(settings.vibrates)),
        Line::Field("Led", number(settings.is_lit)),
        Line::Field("SaveSettings", number(true)),
    ];
    save_lines(files, FILE, Over::Itself, header("Color Guess Config File", VERSION).into_iter().chain(fields))
}
