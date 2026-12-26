// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, LINE, Weight};

use crate::{
    game::{Game, SIDE, Way},
    words::{Words, best, clock, count},
};

/// A tile on its way into the gap.
#[derive(Clone, Copy)]
pub struct Slide {
    /// Where it is going.
    pub to: usize,
    pub way: Way,
    /// How much of the way is done, in parts of [`Slide::STEPS`].
    pub step: u32,
}

impl Slide {
    pub const STEPS: u32 = 4;
    /// Milliseconds for each.
    pub const PACE: u32 = 50;
}

pub struct Picture<'a> {
    pub game: &'a Game,
    pub slide: Option<Slide>,
    pub best: Option<u16>,
    pub words: &'a Words,
}

impl Picture<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let (moves, time) = (count(self.game.moves), clock(self.game.seconds()));
        let best = best(self.best);
        let facts = [(self.words.moves, moves), (self.words.time, time), (self.words.best, best)];
        if canvas.is_portrait() {
            // The best is not about this game, so it is on the other side of the board.
            for ((name, value), y) in facts.iter().zip([5, 5 + LINE, 111]) {
                // An hour, or a thousand moves, needs thin digits. With more than that the number is alone.
                let room = 61 - 3 - 3 - Weight::Regular.width(name);
                let weight =
                    [Weight::Bold, Weight::Regular].into_iter().find(|weight| weight.width(value.as_str()) <= room);
                canvas.write(value.as_str(), 61, y, Align::Right, weight.unwrap_or(Weight::Bold));
                if weight.is_some() {
                    canvas.write(name, 3, y, Align::Left, Weight::Regular);
                }
            }
            self.draw_board(&mut canvas.part(Area::new(0, 32, 64, 64)), 16);
        } else {
            for ((name, value), y) in facts.iter().zip([2, 23, 44]) {
                canvas.write(name, 126, y, Align::Right, Weight::Regular);
                canvas.write(value.as_str(), 126, y + LINE, Align::Right, Weight::Bold);
            }
            self.draw_board(&mut canvas.part(Area::new(0, 0, 80, 64)), 20);
        }
    }

    /// `across` is from one tile to the next. Down it is as much as four of them have.
    fn draw_board(&self, canvas: &mut Canvas<'_>, across: i32) {
        let down = canvas.height() / SIDE as i32;
        for (place, tile) in self.game.board.tiles().iter().enumerate().filter(|(_, tile)| **tile > 0) {
            let (column, row) = ((place % SIDE) as i32, (place / SIDE) as i32);
            let (back_across, back_down) = match self.slide {
                Some(slide) if slide.to == place => slide.back(across, down),
                _ => (0, 0),
            };
            let area = Area::new(column * across + back_across, row * down + back_down, across - 1, down - 1);
            canvas.outline(area);
            let number = count((*tile).into());
            let left = area.x + (area.width - Weight::Bold.width(number.as_str())) / 2;
            canvas.write(number.as_str(), left, area.y + (area.height - 7) / 2, Align::Left, Weight::Bold);
        }
    }
}

impl Slide {
    /// How far it still is from its place.
    fn back(self, across: i32, down: i32) -> (i32, i32) {
        let left = |whole: i32| whole * Self::STEPS.saturating_sub(self.step) as i32 / Self::STEPS as i32;
        match self.way {
            Way::Up => (0, left(down)),
            Way::Down => (0, -left(down)),
            Way::Left => (left(across), 0),
            Way::Right => (-left(across), 0),
        }
    }
}
