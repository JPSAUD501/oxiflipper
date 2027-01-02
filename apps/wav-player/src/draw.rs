// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Icon, Ink, Name, Weight};
use oxiflipper_player::{Mark, bar, level, mark, time};

use crate::volume::Volume;

/// How many dots of the wave there are.
pub const TRACE: usize = 128;

pub struct Player<'a> {
    pub name: &'a str,
    /// The wave that is next, before it is made louder.
    pub trace: &'a [i8; TRACE],
    pub mark: Mark,
    /// In samples.
    pub at: u32,
    pub length: u32,
    pub rate: u32,
    pub volume: Volume,
}

impl Player<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if canvas.is_portrait() { self.draw_upright(canvas) } else { self.draw_wide(canvas) }
    }

    fn draw_wide(&self, canvas: &mut Canvas<'_>) {
        canvas.write_lines(Name(self.name), Area::new(0, 0, 116, 10), Align::Left, Weight::Bold);
        self.draw_wave(canvas, Area::new(0, 12, 116, 29));
        bar(canvas, Area::new(0, 43, 116, 8), self.at, self.length);
        self.draw_times(canvas, 54, 116);
        mark(canvas, 54, 54, self.mark);
        self.draw_volume_icon(canvas, 119, 0);
        level(canvas, Area::new(120, 11, 7, 53), self.volume.steps(), Volume::MOST);
    }

    fn draw_upright(&self, canvas: &mut Canvas<'_>) {
        canvas.write_lines(Name(self.name), Area::new(0, 1, 64, 20), Align::Center, Weight::Bold);
        self.draw_wave(canvas, Area::new(0, 25, 64, 41));
        bar(canvas, Area::new(0, 70, 64, 8), self.at, self.length);
        self.draw_times(canvas, 81, 64);
        mark(canvas, 28, 96, self.mark);
        self.draw_volume_icon(canvas, 0, 115);
        level(canvas, Area::new(12, 116, 52, 7), self.volume.steps(), Volume::MOST);
    }

    fn draw_volume_icon(&self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        let icon = if self.volume.steps() == 0 { Icon::Mute } else { Icon::Sound };
        canvas.draw(&icon.drawing(), x, y);
    }

    fn draw_times(&self, canvas: &mut Canvas<'_>, y: i32, right: i32) {
        canvas.write(time(self.at / self.rate).as_str(), 0, y, Align::Left, Weight::Regular);
        canvas.write(time(self.length / self.rate).as_str(), right, y, Align::Right, Weight::Regular);
    }

    fn draw_wave(&self, canvas: &mut Canvas<'_>, area: Area) {
        let middle = area.height / 2;
        let mut canvas = canvas.part(area);
        let height = |sample: i8| middle - i32::from(sample) * middle / 127;
        let mut last = height(self.trace[0]);
        for (x, sample) in (0..area.width).zip(self.trace) {
            let y = height(*sample);
            let (top, bottom) = (y.min(last), y.max(last));
            canvas.fill(Area::new(x, top, 1, bottom - top + 1), Ink::Dark);
            last = y;
        }
    }
}
