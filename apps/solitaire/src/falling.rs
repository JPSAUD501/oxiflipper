// SPDX-License-Identifier: GPL-3.0-only

//! The end of a game that was solved: the cards jump off their piles one by one, and each leaves its picture wherever
//! it was. How they move is from Momentum's app.

use oxiflipper_cards::{Card, Face, dots};
use oxiflipper_design::{Area, Canvas, HEIGHT, Ink, WIDTH};
use oxiflipper_kit::Random;

use crate::{board::Board, game::HOMES};

/// The most that a card goes down in one step.
const FASTEST: i32 = 10;

pub struct Falling {
    /// A picture of its own, because the cards from before stay on it. One bit per dot, row by row, as it is held.
    bits: [u8; WIDTH * HEIGHT / 8],
    is_tall: bool,
    /// What is still on the piles.
    homes: [Option<Card>; HOMES],
    /// The pile that the next card is from.
    next: usize,
    card: Option<Jump>,
}

struct Jump {
    card: Card,
    area: Area,
    /// Dots per step, to the right.
    aside: i32,
    /// The same, up.
    up: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fell {
    Further,
    /// It came down on the edge of the display.
    Bounced,
    /// There are no more cards.
    Over,
}

impl Falling {
    pub const NOTHING: Self = Self { bits: [0; _], is_tall: false, homes: [None; HOMES], next: 0, card: None };

    pub fn begin(&mut self, homes: [Option<Card>; HOMES], is_tall: bool) {
        *self = Self { homes, ..Self::NOTHING };
        self.hold(is_tall);
    }

    /// The display is held in this way now. The cards that fell are gone when it is another one.
    fn hold(&mut self, is_tall: bool) {
        (self.bits, self.is_tall, self.card) = ([0; _], is_tall, None);
        let board = Board::new(is_tall);
        for home in 0..HOMES {
            if let Some(card) = self.homes[home] {
                self.put(card, board.home(home));
            }
        }
    }

    fn put(&mut self, card: Card, area: Area) {
        let board = Board::new(self.is_tall);
        dots(area, Face::Up(card), board.look, &mut |x, y, is_dark| {
            if (0..board.width).contains(&x) && (0..board.height).contains(&y) {
                let at = (y * board.width + x) as usize;
                let bit = 0x80 >> (at % 8);
                self.bits[at / 8] = if is_dark { self.bits[at / 8] | bit } else { self.bits[at / 8] & !bit };
            }
        });
    }

    pub fn step(&mut self, is_tall: bool, random: &mut Random) -> Fell {
        if is_tall != self.is_tall {
            self.hold(is_tall);
        }
        let board = Board::new(is_tall);
        let Some(jump) = &mut self.card else {
            let home = self.next;
            let Some(card) = self.homes[home] else { return Fell::Over };
            let under = oxiflipper_cards::Rank::ALL.into_iter().find(|rank| rank.next() == Some(card.rank));
            self.homes[home] = under.map(|rank| Card::new(rank, card.suit));
            self.next = (home + 1) % HOMES;
            let mut speed = || 1 + random.below(3) as i32;
            let (aside, up) = (speed(), speed());
            let aside = if random.below(2) == 0 { aside } else { -aside };
            self.card = Some(Jump { card, area: Area { height: board.whole(), ..board.home(home) }, aside, up });
            return Fell::Further;
        };
        jump.area.x += jump.aside;
        jump.area.y -= jump.up;
        let floor = board.height - jump.area.height;
        let has_bounced = jump.area.y > floor;
        if has_bounced {
            (jump.area.y, jump.up) = (floor, jump.up * -4 / 5);
        } else {
            jump.up = (jump.up - 1).max(-FASTEST);
        }
        let (card, area) = (jump.card, jump.area);
        if area.right() < 0 || area.x > board.width {
            self.card = None;
        }
        self.put(card, area);
        if has_bounced { Fell::Bounced } else { Fell::Further }
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let width = Board::new(self.is_tall).width as usize;
        for (at, bits) in self.bits.iter().enumerate().filter(|(_, bits)| **bits != 0) {
            for bit in (0..8).filter(|bit| bits & (0x80 >> bit) != 0) {
                let at = at * 8 + bit;
                canvas.dot((at % width) as i32, (at / width) as i32, Ink::Dark);
            }
        }
    }
}
