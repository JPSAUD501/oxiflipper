// SPDX-License-Identifier: GPL-3.0-only

//! The settings and the best score, in the file of Momentum's app.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::game::Difficulty;

const FILE: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Quadrastic Game Setting File", versions: 1..=1, kind: () }];
const DIFFICULTY: &str = "Difficulty";
const BEST: &str = "Best score";
const SOUND: &str = "Sound";
const VIBRATION: &str = "Vibro";
const LIGHT: &str = "LED";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Save {
    pub difficulty: Difficulty,
    pub best: u32,
    pub sound: bool,
    pub vibration: bool,
    /// The kit has no light for an app yet, so nothing here changes it. It is kept for Momentum.
    pub light: bool,
}

impl Default for Save {
    fn default() -> Self {
        Self { difficulty: Difficulty::Normal, best: 0, sound: true, vibration: true, light: true }
    }
}

impl Save {
    /// With no file, or one of another kind, it is as in a new app. So is each line that is not there.
    pub fn read(files: &mut dyn Files) -> Result<Self, Trouble> {
        let mut start = Header::new(KINDS);
        let mut save = Self::default();
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                DIFFICULTY => {
                    let number: u32 = field.value.numbers().one()?;
                    // One that is too high is the last, as in Momentum.
                    save.difficulty = *Difficulty::ALL.get(number as usize).unwrap_or(&Difficulty::Insane);
                }
                BEST => save.best = field.value.numbers().one()?,
                SOUND => save.sound = field.value.switches().one()?,
                VIBRATION => save.vibration = field.value.switches().one()?,
                LIGHT => save.light = field.value.switches().one()?,
                _ => {}
            }
            Ok(())
        });
        match result {
            Ok(()) | Err(Fault::Content(_)) if start.missing().is_none() => Ok(save),
            Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(Self::default()),
            Err(Fault::Card(trouble)) => Err(trouble),
        }
    }

    pub fn write(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let lines = [
            Line::Field(DIFFICULTY, Data::Number(self.difficulty as u32)),
            Line::Field(BEST, Data::Number(self.best)),
            Line::Field(SOUND, Data::Switch(self.sound)),
            Line::Field(VIBRATION, Data::Switch(self.vibration)),
            Line::Field(LIGHT, Data::Switch(self.light)),
        ];
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    #[test]
    fn the_file_is_that_of_momentum() {
        const TEXT: &str = "Filetype: Quadrastic Game Setting File\nVersion: 1\nDifficulty: 3\nBest score: 21\n\
                            Sound: false\nVibro: true\nLED: false\n";
        let mut slot = Slot::new(Card::In(&[(FILE, TEXT)]));
        let save = Save::read(&mut slot).expect("a card");
        let there = Save { difficulty: Difficulty::Insane, best: 21, sound: false, vibration: true, light: false };
        assert_eq!(save, there);
        save.write(&mut slot).expect("a card");
        assert_eq!(slot.text(FILE), Some(TEXT));
    }
}
