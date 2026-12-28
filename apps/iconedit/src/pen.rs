// SPDX-License-Identifier: GPL-3.0-only

//! The cursor on the picture, and what OK does there.

use oxiflipper_design::{Key, Touch};

use crate::{
    album::{Album, Dot, Size},
    shape,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Dots,
    Line,
    Circle,
    /// Only its outline.
    Box,
    Block,
    /// Makes a block light.
    Erase,
}

impl Tool {
    pub const ALL: [Self; 6] = [Self::Dots, Self::Line, Self::Circle, Self::Box, Self::Block, Self::Erase];

    /// What it leaves where it draws a shape.
    pub const fn is_dark(self) -> bool {
        !matches!(self, Self::Erase)
    }

    pub fn draw(self, one: Dot, other: Dot, each: &mut dyn FnMut(Dot)) {
        match self {
            Self::Dots => each(other),
            Self::Line => shape::line(one, other, each),
            Self::Circle => shape::circle(one, shape::radius(one, other), each),
            Self::Box => shape::outline(one, other, each),
            Self::Block | Self::Erase => shape::block(one, other, each),
        }
    }
}

pub struct Pen {
    pub tool: Tool,
    pub at: Dot,
    /// The first dot of a shape that is not drawn yet.
    pub from: Option<Dot>,
    /// What each dot becomes while OK is down.
    ink: Option<bool>,
    /// How often the arrow that is down said so again.
    repeats: u8,
}

/// Over this many dots the cursor would take long, so after [`PATIENCE`] repeats of an arrow each one is [`STRIDE`].
const FAR: u16 = 32;
const PATIENCE: u8 = 12;
const STRIDE: u8 = 4;

impl Pen {
    /// The cursor begins where that of Momentum's IconEdit does.
    pub const fn new(tool: Tool, size: Size) -> Self {
        const fn start(side: u16) -> i32 {
            match side {
                0..=2 => 0,
                33.. => 15,
                _ => side as i32 / 2 - 1,
            }
        }
        Self { tool, at: (start(size.width), start(size.height)), from: None, ink: None, repeats: 0 }
    }

    pub fn choose(&mut self, tool: Tool) {
        if self.tool != tool {
            (self.tool, self.from) = (tool, None);
        }
    }

    /// Forgets the keys that are down.
    pub fn rest(&mut self) {
        (self.ink, self.repeats) = (None, 0);
    }

    /// Whether the picture changed.
    pub fn touch(&mut self, touch: Touch, album: &mut Album) -> bool {
        match touch {
            Touch::Press(Key::Ok) => self.act(album),
            Touch::Release(Key::Ok) => {
                self.ink = None;
                false
            }
            Touch::Press(key) => {
                self.repeats = 0;
                self.step(key, 1, album)
            }
            Touch::Repeat(key) => {
                self.repeats = self.repeats.saturating_add(1);
                let Size { width, height } = album.size();
                let side = if matches!(key, Key::Left | Key::Right) { width } else { height };
                let count = if side > FAR && self.repeats > PATIENCE { STRIDE } else { 1 };
                self.step(key, count, album)
            }
            Touch::Hold(_) | Touch::Release(_) | Touch::Letter(_) => false,
        }
    }

    fn act(&mut self, album: &mut Album) -> bool {
        if self.tool == Tool::Dots {
            let ink = !album.current().is_dark(self.at);
            album.keep();
            album.set(self.at, ink);
            self.ink = Some(ink);
            return true;
        }
        let Some(from) = self.from.take() else {
            self.from = Some(self.at);
            return false;
        };
        album.keep();
        self.tool.draw(from, self.at, &mut |dot| album.set(dot, self.tool.is_dark()));
        true
    }

    fn step(&mut self, key: Key, count: u8, album: &mut Album) -> bool {
        let (x, y) = match key {
            Key::Left => (-1, 0),
            Key::Right => (1, 0),
            Key::Up => (0, -1),
            Key::Down => (0, 1),
            Key::Ok | Key::Back => return false,
        };
        let mut has_drawn = false;
        for _ in 0..count {
            let next = (self.at.0 + x, self.at.1 + y);
            if !album.size().has(next) {
                break;
            }
            self.at = next;
            if let Some(ink) = self.ink {
                album.set(next, ink);
                has_drawn = true;
            }
        }
        has_drawn
    }
}
