// SPDX-License-Identifier: GPL-3.0-only

//! The file of settings, as Momentum's app has it. The order of its lines does not matter here.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = ".pinball0.conf";
const KINDS: &[Kind<()>] = &[Kind { name: "Pinball0 Settings File", versions: 1..=1, kind: () }];
const KEYS: [&str; 4] = ["Sound", "LED", "Vibrate", "Debug"];

/// The kit has no sound and no light yet. What the file says of them stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub sound: bool,
    pub light: bool,
    pub vibration: bool,
    /// The test tables are in the list, and the arrows move a ball before it is free.
    pub tests: bool,
}

impl Settings {
    pub const FIRST: Self = Self { sound: true, light: true, vibration: true, tests: false };

    /// In the order of the file.
    const fn all(&mut self) -> [&mut bool; 4] {
        [&mut self.sound, &mut self.light, &mut self.vibration, &mut self.tests]
    }
}

/// The first ones, when there is no file or when it is not one of ours.
pub fn read(files: &mut dyn Files) -> Result<Settings, Trouble> {
    let mut start = Header::new(KINDS);
    let mut settings = Settings::FIRST;
    let mut seen = [false; KEYS.len()];
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        if let Some(at) = KEYS.iter().position(|key| *key == field.key)
            && !core::mem::replace(&mut seen[at], true)
            && let Ok(number) = field.value.numbers::<u32>().one()
        {
            *settings.all()[at] = number != 0;
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(settings),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(Settings::FIRST),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

pub fn save(files: &mut dyn Files, mut settings: Settings) -> Result<(), Trouble> {
    let values = settings.all().map(|is_on| Data::Number(u32::from(*is_on).into()));
    let mut lines = KEYS.into_iter().zip(values).map(|(key, value)| Line::Field(key, value));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(&mut lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiflipper_stage::Slot;

    /// Momentum's app looks for a key only after the one before it. So these two lose what the person chose there, and
    /// not here.
    const READ_BETTER: [(&str, [bool; 4]); 2] =
        [("one is missing", [true, true, false, true]), ("another order", [false, false, true, false])];

    #[test]
    fn a_file_is_read_and_saved_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/pinball0").cases() {
            let Some(name) = case.name().strip_prefix("settings, ") else { continue };
            let mut slot = Slot::default();
            if case.find("file").is_some() {
                slot.put(FILE, &case.quoted("file"));
            }
            let mut settings = read(&mut slot).expect("a card");
            let better = READ_BETTER.iter().find(|(better, _)| *better == name);
            if let Some((_, on)) = better {
                assert_eq!(settings.all().map(|is_on| *is_on), *on, "{name}");
                continue;
            }
            let on = settings.all().map(|is_on| *is_on).into_iter().zip(["sound", "light", "vibration", "debug"]);
            let on: Vec<_> = on.filter(|(is_on, _)| *is_on).map(|(_, name)| name).collect();
            assert_eq!(on.join(" "), case.get("on"), "{name}");
            save(&mut slot, settings).expect("room on the card");
            assert_eq!(slot.text(FILE).map(str::as_bytes), Some(&*case.quoted("saved")), "{name}");
        }
    }
}
