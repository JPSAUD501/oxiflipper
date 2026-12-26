// SPDX-License-Identifier: GPL-3.0-only

//! The best score, where Momentum's app has it. Its file is the memory of that app as it was, with addresses and rocks
//! in it. When it opens, it sets all of that anew but the best score, so a zero is as good in every other place.

use oxiflipper_kit::{Files, Over, Trouble};

const FILE: &str = "game_asteroids.save";
/// Where the score is, the lowest byte first.
const AT: usize = 32;
/// Read: the size of the `AsteroidsApp` of app.c on the chip. Momentum takes a file of any size.
const SIZE: usize = 2272;

/// Zero when there is none yet, or when the file ends before it.
pub fn read(files: &mut dyn Files) -> Result<u32, Trouble> {
    let mut score = [0; 4];
    let mut have = 0;
    while have < score.len() {
        match files.read(FILE, (AT + have) as u32, &mut score[have..]) {
            Ok(0) | Err(Trouble::Gone) => return Ok(0),
            Ok(count) => have += count,
            Err(trouble) => return Err(trouble),
        }
    }
    Ok(u32::from_le_bytes(score))
}

/// Saves it when it is more than what the card has, and gives the one that is there then. The card is asked again,
/// because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, score: u32) -> Result<u32, Trouble> {
    let best = read(files)?;
    if score <= best {
        return Ok(best);
    }
    let mut bytes = (0..SIZE).map(|at| {
        let digit = at.checked_sub(AT).and_then(|at| score.to_le_bytes().get(at).copied());
        digit.unwrap_or(0)
    });
    files.save(FILE, Over::Itself, &mut |piece| {
        let mut count = 0;
        for (place, byte) in piece.iter_mut().zip(&mut bytes) {
            *place = byte;
            count += 1;
        }
        count
    })?;
    Ok(score)
}
