// SPDX-License-Identifier: GPL-3.0-only

//! What is kept between two games, in the file of Momentum's app: eight bytes, with two numbers.

use oxiflipper_kit::{Files, Over, Trouble};

const FILE: &str = "jetpack.save";
const LENGTH: usize = 8;
/// Momentum counts with a sign, so more than this would come out under zero there.
const MOST: u32 = i32::MAX as u32;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Save {
    /// The farthest of all games, in steps.
    pub best: u32,
    /// The coins of all games.
    pub coins: u32,
}

impl Save {
    /// The two of them together: the farther one, and all coins.
    pub fn and(self, other: Self) -> Self {
        Self { best: self.best.max(other.best).min(MOST), coins: self.coins.saturating_add(other.coins).min(MOST) }
    }

    /// A file that is not there, or that is too short, has nothing in it. A number under zero is none.
    pub fn read(files: &mut dyn Files) -> Result<Self, Trouble> {
        let mut bytes = [0; LENGTH];
        let mut count = 0;
        while count < LENGTH {
            match files.read(FILE, count as u32, &mut bytes[count..]) {
                Ok(0) | Err(Trouble::Gone) => return Ok(Self::default()),
                Ok(more) => count += more,
                Err(trouble) => return Err(trouble),
            }
        }
        let [a, b, c, d, e, f, g, h] = bytes;
        let number = |bytes| u32::try_from(i32::from_le_bytes(bytes)).unwrap_or(0);
        Ok(Self { best: number([a, b, c, d]), coins: number([e, f, g, h]) })
    }

    pub fn write(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut bytes = self.best.to_le_bytes().into_iter().chain(self.coins.to_le_bytes());
        files.save(FILE, Over::Itself, &mut |piece| {
            piece.iter_mut().zip(&mut bytes).map(|(place, byte)| *place = byte).count()
        })
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    #[test]
    fn coins_that_momentum_counted_to_under_zero_are_none() {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put(FILE, &[7, 0, 0, 0, 0, 0, 0, 0x80]);
        assert_eq!(Save::read(&mut slot), Ok(Save { best: 7, coins: 0 }));
        let most = Save { best: 7, coins: MOST };
        assert_eq!(most.and(Save { best: 0, coins: 1 }), most);
    }

    #[test]
    fn a_game_is_added_to_the_file_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/jetpack");
        for case in golden.cases().iter().filter(|case| case.find("before").is_some()) {
            let mut slot = Slot::new(Card::In(&[]));
            match case.get("before") {
                "none" => {}
                "empty" => slot.put(FILE, &[]),
                _ => slot.put(FILE, &case.hex("before")),
            }
            // The same game each time.
            let game = Save { best: 355, coins: 10 };
            let before = Save::read(&mut slot).expect("a card");
            before.and(game).write(&mut slot).expect("a card");
            let mut after = [0; LENGTH + 1];
            assert_eq!(slot.read(FILE, 0, &mut after), Ok(LENGTH), "{}", case.name());
            assert_eq!(after[..LENGTH], case.hex("after"), "{}", case.name());
        }
    }
}
