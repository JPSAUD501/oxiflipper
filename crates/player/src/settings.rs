// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "player.txt";

/// What a player keeps from one day to the next: a few small numbers, each with a name, in a file that Momentum's
/// players never look at.
pub struct Kept<const COUNT: usize> {
    /// "Oxiflipper WAV Player Settings"
    pub kind: Kind<()>,
    pub names: [&'static str; COUNT],
    /// Those of a player that was never used.
    pub first: [u8; COUNT],
}

impl<const COUNT: usize> Kept<COUNT> {
    /// Where the card says nothing that makes sense, they are the first ones.
    pub fn read(&'static self, files: &mut dyn Files) -> [u8; COUNT] {
        let mut start = Header::new(core::slice::from_ref(&self.kind));
        let mut numbers = self.first;
        let result: Result<(), Fault> = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            for (number, name) in numbers.iter_mut().zip(self.names) {
                if field.key == name {
                    *number = field.value.beginning().trim().parse().unwrap_or(*number);
                }
            }
            Ok(())
        });
        if result.is_ok() && start.missing().is_none() { numbers } else { self.first }
    }

    pub fn save(&self, files: &mut dyn Files, numbers: [u8; COUNT]) -> Result<(), Trouble> {
        let fields = self.names.into_iter().zip(numbers);
        let fields = fields.map(|(name, number)| Line::Field(name, Data::Number(number.into())));
        save_lines(files, FILE, Over::Itself, header(self.kind.name, 1).into_iter().chain(fields))
    }
}
