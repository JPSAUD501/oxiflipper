// SPDX-License-Identifier: GPL-3.0-only

//! How often a picture is drawn again. Whoever draws something that moves says so with [`Canvas::moves`], and the shell
//! draws the next picture when it is due, and none when nothing moves.

use crate::{
    canvas::Canvas,
    signal::{Light, Pattern},
};

impl Canvas<'_> {
    /// What is drawn here is another picture so many milliseconds from now: `motion::FRAME` while something goes across
    /// the display, `motion::STEP` for a slow scene, or longer where something rests in between. Of all that move on one
    /// picture the soonest counts. Say it for each picture, and not for the last one: that is where the motion ends.
    ///
    /// Where nobody says it, the shell looks every [`STEP`](crate::motion::STEP) for as long as the pictures go on
    /// changing.
    pub fn moves(&mut self, again_in: u32) {
        self.whole().move_in(again_in);
    }
}

impl Pattern {
    /// In how many milliseconds the light may change, this long after the pattern started. One that is over has nothing
    /// left to change.
    pub fn changes_in(&self, age: u32) -> Option<u32> {
        let (Light::Once(rhythm) | Light::Repeating(rhythm)) = self.light else {
            return Some(self.length() - age % self.length());
        };
        let mut left = if self.lasts() { age.checked_rem(self.length())? } else { age };
        rhythm.iter().find_map(|part| {
            let rest = u32::from(*part).checked_sub(left).filter(|rest| *rest > 0);
            left = left.saturating_sub((*part).into());
            rest
        })
    }
}
