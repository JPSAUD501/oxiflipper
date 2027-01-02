// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Icon, Ink, Name, Weight};
use oxiflipper_player::{Mark, bar, level, mark, time};

use crate::reel::{LOUDEST, Video};

pub struct Player<'a> {
    pub name: &'a str,
    pub video: &'a Video,
    pub bits: &'a [u8],
    pub at: u32,
    pub mark: Mark,
    pub volume: u8,
    /// What lies over the picture, where the picture has the whole display.
    pub shows_place: bool,
    pub shows_volume: bool,
    /// In portrait, whether a wide picture has the whole display and lies along it.
    pub is_whole: bool,
    /// How to come to that.
    pub hint: &'static str,
}

impl Player<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        match (canvas.is_portrait(), self.is_whole) {
            (true, false) => self.draw_upright(canvas),
            (true, true) => self.draw_wide(&mut canvas.landscape()),
            (false, _) => self.draw_wide(canvas),
        }
    }

    fn draw_wide(&self, canvas: &mut Canvas<'_>) {
        self.draw_picture(canvas, canvas.area(), 1);
        if self.shows_place {
            canvas.fill(Area::new(0, 53, 128, 11), Ink::Clear);
            mark(canvas, 0, 54, self.mark);
            let now = time(self.video.seconds(self.at));
            canvas.write(now.as_str(), 12, 55, Align::Left, Weight::Regular);
            let left = 15 + Weight::Regular.width(now.as_str());
            bar(canvas, Area::new(left, 55, 127 - left, 8), self.at, self.last());
        }
        if self.shows_volume {
            canvas.fill(Area::new(117, 0, 11, 53), Ink::Clear);
            self.draw_volume_icon(canvas, 118, 0);
            level(canvas, Area::new(119, 11, 7, 41), self.volume, LOUDEST);
        }
    }

    fn draw_upright(&self, canvas: &mut Canvas<'_>) {
        canvas.write_lines(Name(self.name), Area::new(0, 1, 64, 20), Align::Center, Weight::Bold);
        let is_wide = self.video.is_wide();
        let halves = if is_wide { 2 } else { 1 };
        self.draw_picture(canvas, Area::new(0, 23, 64, if is_wide { 32 } else { 64 }), halves);
        let top = if is_wide { 59 } else { 90 };
        if is_wide {
            canvas.write_lines(self.hint, Area::new(0, 86, 64, 20), Align::Center, Weight::Regular);
        }
        bar(canvas, Area::new(0, top, 64, 8), self.at, self.last());
        let y = top + 10;
        canvas.write(time(self.video.seconds(self.at)).as_str(), 0, y, Align::Left, Weight::Regular);
        canvas.write(time(self.video.seconds(self.last())).as_str(), 64, y, Align::Right, Weight::Regular);
        mark(canvas, 28, y - 1, self.mark);
        self.draw_volume_icon(canvas, 0, 115);
        level(canvas, Area::new(12, 116, 52, 7), self.volume, LOUDEST);
    }

    fn last(&self) -> u32 {
        self.video.frames - 1
    }

    fn draw_volume_icon(&self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        let icon = if self.volume == 0 { Icon::Mute } else { Icon::Sound };
        canvas.draw(&icon.drawing(), x, y);
    }

    /// In the middle of the area. `halves` dots of the video, each way, make one of the display.
    fn draw_picture(&self, canvas: &mut Canvas<'_>, area: Area, halves: i32) {
        let place = area.center(i32::from(self.video.width) / halves, i32::from(self.video.height) / halves);
        for y in 0..place.height {
            for x in 0..place.width {
                let dots = (0..halves * halves).filter(|dot| {
                    let (dx, dy) = (dot % halves, dot / halves);
                    self.video.is_dark(self.bits, x * halves + dx, y * halves + dy)
                });
                if dots.count() as i32 * 2 >= halves * halves {
                    canvas.dot(place.x + x, place.y + y, Ink::Dark);
                }
            }
        }
    }
}
