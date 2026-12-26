// SPDX-License-Identifier: GPL-3.0-only

//! The cover on its way over the screen, and off it. It is only a picture: the device is locked, or open, from before its
//! first step, and each key does what it does on the picture that is there after it.

use oxiflipper_design::{
    Canvas, Frame, Moment,
    system::{self, SLIDING, Way},
};

use super::{LIT, Shell};
use crate::{app::App, lock::Locked};

/// Which way it goes, and since when.
pub(super) type Slide = (Way, u32);

impl<A: App> Shell<A> {
    /// It begins, unless the person wants it to be simply there.
    pub(super) fn slide(&mut self, way: Way) {
        self.slide = self.settings.lock_shows.slides.then_some((way, self.now));
    }

    /// The person is done with the device, so its light goes off once the cover is down. What lights it from here on keeps
    /// it as always, and one that is off already stays so.
    pub(super) fn darken_behind_the_cover(&mut self) {
        let left = if self.slide.is_some() { SLIDING } else { 0 };
        self.lit = self.lit.filter(|_| self.is_awake()).map(|_| self.now.wrapping_sub(LIT - left));
    }

    /// Whatever is still to come of it gives way to what the person does.
    pub(super) fn end_slide(&mut self) {
        self.is_stale |= self.slide.take().is_some();
    }

    /// It is over when its time is, or when something else came over it, such as an alarm.
    pub(super) fn tick_slide(&mut self) {
        let Some((way, since)) = self.slide else { return };
        let is_there = match way {
            Way::Down => self.locked.as_ref().is_some_and(Locked::is_closed),
            Way::Up => !self.is_covered(),
        };
        let is_seen = is_there && self.scene.is_none() && !self.guests.is_on();
        if !is_seen || self.now.wrapping_sub(since) >= SLIDING {
            self.end_slide();
        }
    }

    /// The part of the picture before this one that the cover did not get to yet, or did not leave yet. That one is still
    /// on the display, so nothing has to keep it.
    pub(super) fn draw_slide(&self, frame: &mut Frame) {
        if let Some(((way, since), before)) = self.slide.zip(self.shown.as_ref()) {
            let canvas = &mut Canvas::new(frame, self.settings.turn, Moment::default());
            system::slide(canvas, before, way, self.now.wrapping_sub(since));
        }
    }
}
