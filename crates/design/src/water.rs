// SPDX-License-Identifier: GPL-3.0-only

//! The sea that the dolphin lives in: its waves, what a splash does to it, and the leap over it. All of it goes by the
//! time, so a picture that comes late is only farther on.

use core::ops::Range;

use crate::{
    canvas::{Area, Canvas},
    frame::Ink,
    puppet::{FINE, Pose, Puppet, WAY, degrees, sin},
};

/// How far something is on its way at this time, from 0 to [`WAY`].
pub(crate) fn passed(time: u32, from: u32, to: u32) -> i32 {
    (time.clamp(from, to) - from) as i32 * WAY / (to - from).max(1) as i32
}

/// The same for what begins and ends softly.
pub(crate) fn eased(time: u32, from: u32, to: u32) -> i32 {
    let far = passed(time, from, to);
    far * far / WAY * (3 * WAY - 2 * far) / WAY
}

/// A place between two, by how far it is.
pub(crate) const fn mix(from: i32, to: i32, far: i32) -> i32 {
    from + (to - from) * far / WAY
}

/// The surface of the water, with less and less of it below.
#[derive(Clone, Copy)]
pub(crate) struct Water {
    pub row: i32,
    pub time: u32,
    /// Something went in or out here, at this time. A swell goes out from it on both sides.
    pub splashes: [Option<(i32, u32)>; 2],
}

/// How far a swell goes in a second, how wide it is on each side of its top, and how long until nothing is left of it.
const SWELL_PACE: i32 = 78;
const SWELL_WIDE: i32 = 9;
const SWELL_LASTS: i32 = 1_100;

/// How each drop of a splash leaves the water, in dots in a second: aside, and up.
const DROPS: [(i32, i32); 7] = [(-9, 118), (12, 104), (-27, 92), (30, 86), (-46, 62), (50, 58), (4, 74)];
/// How fast they fall again, in dots in a second, each second.
const FALLS: i32 = 420;

/// The marks under the surface: how far down, how long, and how far apart.
const MARKS: [(i32, i32, i32); 4] = [(4, 6, 19), (7, 4, 25), (10, 3, 31), (14, 2, 37)];

impl Water {
    pub const fn calm(row: i32, time: u32) -> Self {
        Self { row, time, splashes: [None; 2] }
    }

    /// How far over its row the surface is in this column, in dots.
    pub fn swells(&self, x: i32) -> i32 {
        let time = self.time as i32;
        // One wave is 24 dots long, and goes 11 dots in a second.
        let calm = FINE * 3 / 4 * sin((x * 15 + time / 6) * FINE) / 1024;
        let raised = self.splashes.iter().flatten().map(|(from, at)| {
            let since = time - *at as i32;
            if !(0..SWELL_LASTS).contains(&since) {
                return 0;
            }
            let off = (x - from).abs() * 8 - since * SWELL_PACE * 8 / 1000;
            let wide = SWELL_WIDE * 8;
            let near = (wide * wide - off * off).max(0) * FINE / (wide * wide);
            4 * near * (SWELL_LASTS - since) / SWELL_LASTS
        });
        (calm + raised.sum::<i32>() + FINE / 2).div_euclid(FINE)
    }

    /// In these columns. Whatever is drawn already is under the water as far as it is below the surface.
    pub fn draw(&self, canvas: &mut Canvas<'_>, columns: Range<i32>) {
        let height = canvas.height();
        for x in columns.start.max(0)..columns.end.min(canvas.width()) {
            let surface = self.row - self.swells(x);
            canvas.fill(Area::new(x, surface, 1, height - surface), Ink::Clear);
            // The line has no gap where it is steep.
            let before = self.row - self.swells(x - 1);
            canvas.fill(Area::new(x, surface.min(before + 1), 1, (before - surface).abs().max(1)), Ink::Dark);
            for (under, long, apart) in MARKS {
                let along = x + self.time as i32 / 180 + 5 * under;
                if along.rem_euclid(apart) < long {
                    canvas.dot(x, surface + under, Ink::Dark);
                }
            }
        }
        for (x, at) in self.splashes.iter().flatten() {
            splash(canvas, *x, self.row, self.time as i32 - *at as i32);
        }
    }
}

/// The drops of something that went through the surface, this long after it.
pub(crate) fn splash(canvas: &mut Canvas<'_>, x: i32, row: i32, since: i32) {
    if !(0..700).contains(&since) {
        return;
    }
    for (aside, up) in DROPS {
        let height = up * since / 1000 - FALLS * since / 1000 * since / 2000;
        if height > 0 {
            // They are large as they leave, and small as they fall.
            let size = if since < 160 { 2 } else { 1 };
            canvas.fill(Area::new(x + aside * since / 1000, row - height - 1, size, size), Ink::Dark);
        }
    }
}

/// One leap out of the water and into it again.
#[derive(Clone, Copy)]
pub(crate) struct Leap {
    /// Where its middle is as it begins and as it ends. From right to left it faces left.
    pub from: i32,
    pub to: i32,
    /// The row of the water, and how far over it its middle gets.
    pub row: i32,
    pub height: i32,
    /// See [`Puppet::size`].
    pub size: i32,
    /// When it begins, and how long it takes.
    pub at: u32,
    pub takes: u32,
}

impl Leap {
    /// How far under the water its middle is when nothing of it can be seen.
    const fn deep(&self) -> i32 {
        self.size * 5 / 8
    }

    /// Where its middle is, in [`FINE`] parts.
    fn middle(&self, far: i32) -> (i32, i32) {
        let rise = 4 * far * (WAY - far) / WAY * (self.height + self.deep()) / (WAY / FINE);
        (mix(self.from * FINE, self.to * FINE, far), (self.row + self.deep()) * FINE - rise)
    }

    /// The column that its middle is in at this time.
    pub fn column(&self, time: u32) -> i32 {
        self.middle(passed(time, self.at, self.at + self.takes)).0 / FINE
    }

    /// The row that its middle is in when it is in this column, and when that is.
    pub fn over(&self, column: i32) -> (i32, u32) {
        let far = ((column - self.from) * WAY / (self.to - self.from)).clamp(0, WAY);
        (self.middle(far).1 / FINE, self.at + self.takes * far as u32 / WAY as u32)
    }

    /// How it is at this time, if it is not under the water for good.
    pub fn puppet(&self, time: u32) -> Option<Puppet> {
        let since = time.checked_sub(self.at).filter(|since| *since < self.takes)?;
        let far = passed(since, 0, self.takes);
        let (x, y) = self.middle(far);
        let steep = 4 * (self.height + self.deep()) * (WAY - 2 * far) / WAY;
        let across = if self.to < self.from { -FINE } else { FINE };
        // Its tail beats once on the way up, and hangs over the top.
        let tail = 16 * sin(far * 360 / WAY * FINE) / (1024 / FINE);
        let pose = Pose::at(0, 0, 0).bent(48).fin(55);
        let heading = degrees(steep, (self.to - self.from).abs());
        Some(Puppet { x, y, heading, tail, across, ..Puppet::new(pose, self.size) })
    }

    /// Where and when it goes through the surface, out of it and in again.
    pub fn splashes(&self) -> [Option<(i32, u32)>; 2] {
        // Its middle is as far under as the half of it that is ahead, or behind. A square root in whole numbers, once.
        let whole = self.height + self.deep();
        let far =
            |deep: i32| WAY / 2 - ((WAY / 2 * (WAY / 2)) as u32 / whole as u32 * (whole - deep) as u32).isqrt() as i32;
        let out = far(self.deep() * 5 / 8);
        [out, WAY - out].map(|far| Some((self.middle(far).0 / FINE, self.at + self.takes * far as u32 / WAY as u32)))
    }
}
