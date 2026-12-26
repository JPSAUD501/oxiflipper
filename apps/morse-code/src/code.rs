// SPDX-License-Identifier: GPL-3.0-only

//! From how long a key is down and up to letters. In Morse code a dash is as long as three dots. Between two signs of a
//! letter is the time of one dot, between two letters that of three, and between two words that of seven. A hand is
//! never exact, so each limit is in the middle of what it tells apart.

/// The code of the International Telecommunication Union, for what Momentum's app knows.
const CODE: [(char, &str); 36] = [
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('0', "-----"),
];

/// The signs of a letter, in their order. More than a letter has are kept too, so that the person sees them.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Signs {
    /// Whether each one is a dash.
    are_dashes: [bool; Self::MOST],
    count: usize,
}

impl Signs {
    /// Whoever keys this many made a mistake a while ago.
    const MOST: usize = 8;

    fn push(&mut self, is_dash: bool) {
        if let Some(free) = self.are_dashes.get_mut(self.count) {
            *free = is_dash;
            self.count += 1;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = bool> + '_ {
        self.are_dashes[..self.count].iter().copied()
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// None is that no letter has these.
    fn letter(&self) -> Option<char> {
        let is_it = |code: &str| code.len() == self.count && code.bytes().map(|sign| sign == b'-').eq(self.iter());
        CODE.iter().find(|(_, code)| is_it(code)).map(|(letter, _)| *letter)
    }
}

/// What the hand does, and what came of it. Times are in milliseconds, from a clock that goes round.
#[derive(Clone, Copy, Default)]
pub struct Hand {
    pub signs: Signs,
    down: Option<u32>,
    /// Since when it rests, while there is still a letter or a space to come.
    up: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Letter(char),
    /// These are no letter.
    Unknown(Signs),
    Space,
}

/// How many dots long the pause is that ends a letter, and the one that ends a word.
const LETTER: u32 = 2;
const WORD: u32 = 5;

impl Hand {
    pub fn press(&mut self, now: u32) {
        (self.down, self.up) = (Some(now), None);
    }

    /// `dot` is how long a dot is.
    pub fn release(&mut self, now: u32, dot: u32) {
        if let Some(down) = self.down.take() {
            self.signs.push(now.wrapping_sub(down) >= 2 * dot);
            self.up = Some(now);
        }
    }

    pub const fn is_down(&self) -> bool {
        self.down.is_some()
    }

    /// When there may be something to say next.
    pub fn wakes(&self, dot: u32) -> Option<u32> {
        let dots = if self.signs.is_empty() { WORD } else { LETTER };
        self.up.map(|up| up.wrapping_add(dots * dot))
    }

    /// What this pause says so far. Ask until it says no more, before each press too, because it may be late.
    pub fn listen(&mut self, now: u32, dot: u32) -> Option<Said> {
        let rested = now.wrapping_sub(self.up?);
        if !self.signs.is_empty() {
            let signs = self.signs;
            return (rested >= LETTER * dot).then(|| {
                self.signs = Signs::default();
                signs.letter().map_or(Said::Unknown(signs), Said::Letter)
            });
        }
        (rested >= WORD * dot).then(|| {
            self.up = None;
            Said::Space
        })
    }

    /// The hand is off the key, and what it began is gone.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}
