// SPDX-License-Identifier: GPL-3.0-only

//! One leap out of the water and into it again, for the scenes that are over soon.

use super::{
    Dolphin, Eye, sine,
    water::{Splash, nearest},
};

#[derive(Clone, Copy)]
pub(crate) struct Leap {
    /// Where its middle is as it begins and as it ends. From right to left it faces left.
    pub from: f32,
    pub to: f32,
    /// The row of the water, and how far over it its middle gets.
    pub row: i32,
    pub height: f32,
    pub size: f32,
    /// When it begins, and how long it takes, in milliseconds.
    pub at: u32,
    pub takes: u32,
    /// How hard it goes through the water, out of it and in again: see [`Splash::strength`].
    pub hits: [u8; 2],
}

impl Leap {
    /// How far under the water its middle is when nothing of it can be seen.
    fn deep(&self) -> f32 {
        self.size / 2.0
    }

    /// Where its middle is, `part` of the way from 0 to 1.
    fn middle(&self, part: f32) -> (f32, f32) {
        let rise = self.height + self.deep();
        (self.from + (self.to - self.from) * part, self.row as f32 + self.deep() - rise * 4.0 * part * (1.0 - part))
    }

    /// How it is at this time, if it is not under the water for good. It points where it goes, and bends the other way as it
    /// goes in.
    pub fn dolphin(&self, time: u32) -> Option<Dolphin> {
        let since = time.checked_sub(self.at).filter(|since| *since < self.takes)?;
        let part = since as f32 / self.takes as f32;
        let (x, y) = self.middle(part);
        // As steep as its way is at both ends, but it never stands on its beak.
        let steep = 4.0 * (self.height + self.deep()) / (self.to - self.from).abs().max(1.0);
        let most = (30.0 + 26.0 * steep).min(68.0);
        Some(Dolphin {
            heading: most * (1.0 - 2.0 * part),
            bend: 48.0,
            tail: 20.0 * sine(part * 1.5 + 0.25),
            fin: 25.0,
            width: if self.to < self.from { -1.0 } else { 1.0 },
            eye: Eye::GLAD,
            ..Dolphin::new(x, y, self.size)
        })
    }

    /// The row that its middle is in when it is in this column, and when that is.
    pub fn over(&self, column: f32) -> (f32, u32) {
        let part = ((column - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        (self.middle(part).1, self.at + (part * self.takes as f32) as u32)
    }

    /// Where and when it goes through the surface, out of it and in again.
    pub fn splashes(&self) -> [Splash; 2] {
        // The part of its way at which its middle is about as high as the water.
        let out = self.deep() / (self.height + self.deep()) / 3.2;
        [(out, self.hits[0]), (1.0 - out, self.hits[1])].map(|(part, strength)| Splash {
            at: self.at + (part * self.takes as f32) as u32,
            x: nearest(self.middle(part).0) as i16,
            over: 0,
            strength,
        })
    }
}
