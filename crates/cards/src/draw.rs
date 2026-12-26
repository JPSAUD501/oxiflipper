// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Drawing, Ink};

use crate::{
    Card,
    glyphs::{large_rank, large_suit, rank, suit, thin_suit},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Up(Card),
    Down,
}

/// How the rank and the suit are laid out, which decides what is still read when another card covers most of this one.
/// The area gives the size. The red suits are only a line and the black ones are full, so the color of a card is seen
/// before its suit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// Side by side at the top, for cards that cover each other from above.
    Wide,
    /// The rank over the suit, for a display that is held in portrait or for many cards in a row.
    Tall,
    /// As large as five of them in a row can be. The left half has the rank.
    Large,
}

impl Look {
    /// The width of a card that has just its rank, its suit and the air around them. Two that are side by side can
    /// share the line between them.
    pub const fn width(self) -> i32 {
        match self {
            Self::Wide => 19,
            Self::Tall => 10,
            Self::Large => 24,
        }
    }

    /// The same for its height. One dot less is what has to stay in sight of a [`Look::Wide`] or a [`Look::Tall`]
    /// under the next one.
    pub const fn height(self) -> i32 {
        match self {
            Self::Wide => 11,
            Self::Tall => 18,
            Self::Large => 30,
        }
    }
}

/// Covers what is there already, as a card does.
pub fn draw(canvas: &mut Canvas<'_>, area: Area, face: Face, look: Look) {
    dots(area, face, look, &mut |x, y, is_dark| canvas.dot(x, y, if is_dark { Ink::Dark } else { Ink::Clear }));
}

/// Where a card can go and none is: a dotted line around it.
pub fn draw_place(canvas: &mut Canvas<'_>, area: Area) {
    for x in (area.x + 2..area.right() - 1).step_by(2) {
        canvas.dot(x, area.y, Ink::Dark);
        canvas.dot(x, area.bottom() - 1, Ink::Dark);
    }
    for y in (area.y + 2..area.bottom() - 1).step_by(2) {
        canvas.dot(area.x, y, Ink::Dark);
        canvas.dot(area.right() - 1, y, Ink::Dark);
    }
}

/// Every dot of a card, dark or clear, for what keeps a picture of its own. The four corners are not part of it.
pub fn dots(area: Area, face: Face, look: Look, dot: &mut dyn FnMut(i32, i32, bool)) {
    let (right, bottom) = (area.width - 1, area.height - 1);
    for y in 0..area.height {
        for x in 0..area.width {
            let (at_side, at_end) = (x == 0 || x == right, y == 0 || y == bottom);
            if !(at_side && at_end) {
                let has_pattern = face == Face::Down && x > 1 && y > 1 && x < right - 1 && y < bottom - 1;
                dot(area.x + x, area.y + y, at_side || at_end || has_pattern && (x + y) % 2 == 0);
            }
        }
    }
    let Face::Up(card) = face else { return };
    let mut put = |drawing: &Drawing, x: i32, y: i32| {
        // A card that is not all there has only the beginning of them.
        for (x, y) in drawing.dots().map(|(column, row)| (x + column, y + row)) {
            if (1..right).contains(&x) && (1..bottom).contains(&y) {
                dot(area.x + x, area.y + y, true);
            }
        }
    };
    match look {
        Look::Wide => {
            let (rank, suit) = (rank(card.rank), suit(card.suit));
            put(rank, 2 + (6 - rank.width()) / 2, 2);
            put(suit, 10, 2);
            // A second time at the other end, when there is room for it.
            let second = area.height - 2 - suit.height();
            if second > 2 + suit.height() {
                put(suit, 2, second);
                put(rank, area.width - 8 + (7 - rank.width()) / 2, second);
            }
        }
        Look::Tall => {
            put(rank(card.rank), 2, 2);
            put(thin_suit(card.suit), 2, 10);
        }
        Look::Large => {
            let (rank, large) = (large_rank(card.rank), large_suit(card.suit));
            put(rank, 3, 3);
            // Under the rank, and not beside it.
            let has_room = area.height >= 6 + rank.height() + large.height();
            let suit = if has_room { large } else { suit(card.suit) };
            put(suit, area.width - 3 - suit.width(), area.height - 3 - suit.height());
        }
    }
}
