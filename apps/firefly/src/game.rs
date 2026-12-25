// SPDX-License-Identifier: GPL-3.0-only

//! The rules of Firefly. Its height and speed are in sixteenths of a dot.

use oxiflipper_arcade::{ACROSS, ALONG};
use oxiflipper_kit::Random;

/// How long each piece of the cave is, in dots.
pub const PIECE: i32 = 4;
/// One more than fits, because the first one is on its way out.
pub const PIECES: usize = (ALONG / PIECE) as usize + 1;
/// Where the firefly is along the cave.
pub const PLACE: i32 = 20;
/// Its light lasts this many steps, which is 10 seconds.
pub const LIGHT: u16 = 250;

const DOT: i32 = 16;
/// A mote comes after this many pieces.
const APART: u8 = 11;

#[derive(Clone, Copy)]
pub struct Piece {
    /// The cave is open from here to there.
    pub from: i32,
    pub to: i32,
    pub mote: Option<i32>,
}

pub struct Firefly {
    pub pieces: [Piece; PIECES],
    /// How many dots of the first piece are gone.
    pub gone: i32,
    height: i32,
    speed: i32,
    /// It hovers until the first key.
    has_begun: bool,
    pub is_rising: bool,
    pub light: u16,
    until_mote: u8,
    pub score: u16,
}

impl Firefly {
    pub fn new(random: &mut Random) -> Self {
        let open = Piece { from: 6, to: ACROSS - 6, mote: None };
        let mut game = Self {
            pieces: [open; PIECES],
            gone: 0,
            height: ACROSS / 2 * DOT,
            speed: 0,
            has_begun: false,
            is_rising: false,
            light: LIGHT,
            until_mote: APART,
            score: 0,
        };
        // The start is open, and the cave begins behind it.
        for at in PIECES / 2..PIECES {
            game.pieces[at] = game.next(game.pieces[at - 1], random);
        }
        game
    }

    pub fn height(&self) -> i32 {
        self.height / DOT
    }

    /// The cave gets narrower with each mote, down to a room that can still be flown.
    fn next(&mut self, before: Piece, random: &mut Random) -> Piece {
        let room = (38 - i32::from(self.score.min(32)) / 2).max(22);
        let middle = (before.from + before.to) / 2 + random.below(7) as i32 - 3;
        let from = (middle - room / 2).clamp(2, ACROSS - 2 - room);
        self.until_mote -= 1;
        let mote = (self.until_mote == 0).then(|| {
            self.until_mote = APART;
            from + 5 + random.below((room - 10) as u32) as i32
        });
        Piece { from, to: from + room, mote }
    }

    /// Whether the game goes on.
    pub fn step(&mut self, random: &mut Random) -> bool {
        self.has_begun |= self.is_rising;
        if !self.has_begun {
            return true;
        }
        self.speed = (self.speed + if self.is_rising { -2 } else { 1 }).clamp(-20, 20);
        self.height += self.speed;
        self.light = self.light.saturating_sub(1);
        self.gone += if self.score < 20 { 1 } else { 2 };
        if self.gone >= PIECE {
            self.gone -= PIECE;
            self.pieces.rotate_left(1);
            self.pieces[PIECES - 1] = self.next(self.pieces[PIECES - 2], random);
        }
        let height = self.height();
        let mut is_free = true;
        for along in [PLACE - 2, PLACE + 2] {
            let piece = &mut self.pieces[((along + self.gone) / PIECE) as usize];
            is_free &= height - 2 >= piece.from && height + 2 < piece.to;
            if piece.mote.is_some_and(|mote| (mote - height).abs() <= 5) {
                piece.mote = None;
                self.score = self.score.saturating_add(1);
                self.light = LIGHT;
            }
        }
        is_free && self.light > 0
    }
}
