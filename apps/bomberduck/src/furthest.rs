// SPDX-License-Identifier: GPL-3.0-only

//! The furthest level, in a file of its own. Momentum's Bomberduck keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "level.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Bomberduck Level", versions: 1..=1, kind: () }];

/// As the game counts, from 0. It is the first one when there is none yet, or when what the file says is not one.
pub fn read(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(KINDS);
    let mut level = 1_u16;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Level") {
            level = field.value.beginning().trim().parse().unwrap_or(1);
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(level.saturating_sub(1)),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves it when it is further than what the card has, and gives the one that is there then. The card is asked again,
/// because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, level: u16) -> Result<u16, Trouble> {
    let furthest = read(files)?;
    if level <= furthest {
        return Ok(furthest);
    }
    let number = Line::Field("Level", Data::Number(u32::from(level) + 1));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([number]))?;
    Ok(level)
}

#[cfg(test)]
mod tests {
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    #[test]
    fn a_card_that_is_further_stays_as_it_is() {
        let mut slot = Slot::new(Card::In(&[]));
        assert_eq!(keep(&mut slot, 3), Ok(3));
        assert_eq!(keep(&mut slot, 1), Ok(3));
        assert_eq!(read(&mut slot), Ok(3));
    }
}
