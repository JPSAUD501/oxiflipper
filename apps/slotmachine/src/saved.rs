// SPDX-License-Identifier: GPL-3.0-only

//! The best win is in the file of Momentum's app: four bytes with the lowest one first, and nothing else. The money and
//! the bet, which it does not keep, are in a file of ours that it never looks at.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_table::Kept;

use crate::game::{Game, PARTS};

const BEST: &str = "slotmachine.save";
const GAME: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Slot Machine", versions: 1..=1, kind: () }];

/// As Momentum reads it: a file that is too short has none, and what comes after the four bytes does not count. It
/// takes a number below zero too, which is no win here.
pub fn best(files: &mut dyn Files) -> Result<u32, Trouble> {
    let mut bytes = [0; 4];
    let mut count = 0;
    while count < bytes.len() {
        match files.read(BEST, count as u32, &mut bytes[count..]) {
            Ok(0) | Err(Trouble::Gone) => return Ok(0),
            Ok(more) => count += more,
            Err(trouble) => return Err(trouble),
        }
    }
    Ok(i32::from_le_bytes(bytes).max(0) as u32)
}

pub fn save_best(files: &mut dyn Files, best: u32) -> Result<(), Trouble> {
    let bytes = i32::try_from(best).unwrap_or(i32::MAX).to_le_bytes();
    let mut left = bytes.as_slice();
    files.save(BEST, Over::Itself, &mut |piece| {
        let count = left.len().min(piece.len());
        let (now, then) = left.split_at(count);
        piece[..count].copy_from_slice(now);
        left = then;
        count
    })
}

impl Kept for Game {
    const NEW: Self = Self::NEW;

    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        let mut start = Header::new(KINDS);
        let (mut money, mut sixths, mut bet) = (None, None, None);
        let result = read_lines::<64>(files, GAME, |part| {
            start.read(&part)?;
            if let Some(field) = part.field {
                let value = match field.key {
                    "Money" => &mut money,
                    "Sixths" => &mut sixths,
                    "Bet" => &mut bet,
                    _ => return Ok(()),
                };
                *value = Some(field.value.numbers::<u32>().one()?);
            }
            Ok(())
        });
        match result {
            Ok(()) if start.missing().is_none() => Ok(money.zip(sixths).zip(bet).and_then(|((money, sixths), bet)| {
                Self::checked(u64::from(money) * PARTS + u64::from(sixths).min(PARTS - 1), bet)
            })),
            Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(None),
            Err(Fault::Card(trouble)) => Err(trouble),
        }
    }

    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let fields = [
            Line::Field("Money", Data::Number((self.money / PARTS) as u32)),
            // Money has thirds and halves of a bet in it.
            Line::Field("Sixths", Data::Number((self.money % PARTS) as u32)),
            Line::Field("Bet", Data::Number(self.bet)),
        ];
        save_lines(files, GAME, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(fields))
    }
}
