// SPDX-License-Identifier: GPL-3.0-only

//! What is kept: the settings, in the file of Momentum's app, and the best time, in one of ours. Momentum keeps none.

use oxiflipper_files::{Data, Header, Kind, Line, SAVED_HEADER, Saved, header, saved_header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "settings.bin";
/// What Momentum's app calls magic.
const MAGIC: u8 = 0x69;
const VERSION: u8 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub sound: bool,
    pub fps: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { sound: true, fps: false }
    }
}

impl Settings {
    /// With no file, or one that is not right, they are as in a new app.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut bytes = [0; SAVED_HEADER + 2];
        let mut count = 0;
        while let Ok(more @ 1..) = files.read(FILE, count as u32, &mut bytes[count..]) {
            count += more;
        }
        match Saved::read(MAGIC, &bytes[..count]) {
            Ok(Saved { version: VERSION, data: &[sound, fps] }) => Self { sound: sound != 0, fps: fps != 0 },
            _ => Self::default(),
        }
    }

    pub fn write(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let data = [self.sound.into(), self.fps.into()];
        let mut bytes = saved_header(MAGIC, VERSION, &[&data]).into_iter().chain(data);
        files.save(FILE, Over::Itself, &mut |piece| {
            piece.iter_mut().zip(&mut bytes).map(|(place, byte)| *place = byte).count()
        })
    }
}

const BEST: &str = "best.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Air Arkanoid Best", versions: 1..=1, kind: () }];
const KEY: &str = "Seconds";

/// The shortest time in which the wall went, in seconds. None when there is none yet, or when the file says nothing.
pub fn best(files: &mut dyn Files) -> Result<Option<u32>, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = None;
    let result = read_lines::<64>(files, BEST, |part| {
        start.read(&part)?;
        if let (None, Some(field)) = (best, part.field.filter(|field| field.key == KEY)) {
            best = field.value.beginning().trim().parse().ok();
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(None),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves it when it is shorter than what the card has, and gives the one that is there then.
pub fn keep(files: &mut dyn Files, seconds: u32) -> Result<u32, Trouble> {
    if let Some(best) = best(files)?.filter(|best| *best <= seconds) {
        return Ok(best);
    }
    let line = Line::Field(KEY, Data::Number(seconds));
    save_lines(files, BEST, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([line]))?;
    Ok(seconds)
}

#[cfg(test)]
mod tests {
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    #[test]
    fn the_settings_are_in_the_file_of_momentum() {
        let mut slot = Slot::new(Card::In(&[]));
        assert_eq!(Settings::read(&mut slot), Settings::default());
        // The sound is off and the number is on.
        let file = [0x69, 0, 1, 0, 0, 0, 0, 0, 0, 1];
        slot.put(FILE, &file);
        let settings = Settings { sound: false, fps: true };
        assert_eq!(Settings::read(&mut slot), settings);
        settings.write(&mut slot).expect("a card");
        assert_eq!(slot.bytes(FILE), Some(file.as_slice()));
    }
}
