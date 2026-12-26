// SPDX-License-Identifier: GPL-3.0-only

//! The settings, in the file of Momentum's app.

use oxiflipper_files::{Data, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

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

/// What the person changed since the app opened. Only this is written over what the card has, which may be another card
/// than the one that was in at first.
#[derive(Clone, Copy, Default)]
pub struct Chosen {
    pub vibrates: Option<bool>,
    pub is_lit: Option<bool>,
}

impl Chosen {
    pub fn over(self, settings: Settings) -> Settings {
        Settings {
            vibrates: self.vibrates.unwrap_or(settings.vibrates),
            is_lit: self.is_lit.unwrap_or(settings.is_lit),
            ..settings
        }
    }
}

/// As Momentum reads it: any version from the first one on, whatever the file is called inside, and only a 1 is on.
/// What is not there, or is not a number, is as it is at the first start, and of a field that is there twice the first
/// one counts. The fields may be in any order, which Momentum does not take.
pub fn read(files: &mut dyn Files) -> Result<Settings, Trouble> {
    let (mut has_type, mut version) = (false, None);
    let (mut vibrates, mut is_lit, mut saves) = (None, None, None);
    let result = read_lines::<96>(files, FILE, |part| {
        let Some(field) = part.field else { return Ok(()) };
        has_type |= field.key == "Filetype";
        let known = match field.key {
            "Version" => &mut version,
            "Haptic" => &mut vibrates,
            "Led" => &mut is_lit,
            "SaveSettings" => &mut saves,
            _ => return Ok(()),
        };
        known.get_or_insert(field.value.numbers::<u32>().one().ok());
        Ok(())
    });
    if let Err(Fault::Card(trouble)) = result
        && trouble != Trouble::Gone
    {
        return Err(trouble);
    }
    if result.is_err() || !has_type || version.flatten().is_none_or(|version| version < VERSION) {
        return Ok(Settings::default());
    }
    Ok(Settings {
        vibrates: vibrates.flatten().unwrap_or(1) == 1,
        is_lit: is_lit.flatten().unwrap_or(1) == 1,
        saves: saves.flatten().unwrap_or(1) != 0,
    })
}

/// The settings that there are now.
pub fn save(files: &mut dyn Files, chosen: Chosen) -> Result<Settings, Trouble> {
    let settings = chosen.over(read(files)?);
    if !settings.saves {
        return Ok(settings);
    }
    let number = |is_on: bool| Data::Number(is_on.into());
    let fields = [
        Line::Field("Haptic", number(settings.vibrates)),
        Line::Field("Led", number(settings.is_lit)),
        Line::Field("SaveSettings", number(true)),
    ];
    save_lines(files, FILE, Over::Itself, header("Color Guess Config File", VERSION).into_iter().chain(fields))?;
    Ok(settings)
}
