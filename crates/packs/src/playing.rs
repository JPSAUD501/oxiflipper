// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Place;
use oxiflipper_stays::Stays;

use crate::{Animation, Bubble};

/// What the person chose for all animations.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Pace {
    /// In percent of the speed that the animation has.
    pub speed: u16,
    pub stay: Stay,
}

/// When one animation gives its place to the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Stay {
    /// The time that the file of the animation has.
    AsItSays,
    /// Up to [`MOST_SECONDS`](Self::MOST_SECONDS).
    Seconds(u32),
    Forever,
}

/// What changed on the display.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Nothing,
    /// There may be another picture, and the bubble may be [over](Playing::is_over).
    Step,
    /// The other part of the animation plays now, with its own [set of bubbles](Playing::bubbles).
    Part,
}

/// An animation while it plays. The time is in milliseconds from anywhere, and may start again from zero.
///
/// Whoever draws has the picture and the bubble of the card in memory, and asks here which ones they are.
#[derive(Clone, Debug)]
pub struct Playing {
    animation: Animation,
    /// The first step of the active part is the one after the last of the passive part, and each of its cycles goes on
    /// counting.
    step: u16,
    bubbles: Option<Place>,
    each: u32,
    next_at: u32,
    rests_until: Option<u32>,
    ends_at: Option<u32>,
    paused_at: Option<u32>,
}

/// Where an animation is, for the next time that it plays: see [`Playing::stand`]. All times are in milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Stood {
    pub step: u16,
    /// Until the active part can play again.
    pub rests_for: u32,
    /// Until another animation takes its place.
    pub ends_in: Option<u32>,
}

impl Stay {
    /// A day, which is the longest that a person can choose in Momentum too. More counts as this.
    pub const MOST_SECONDS: u32 = 24 * 60 * 60;
}

impl Playing {
    /// Starts with the passive part. `chance` chooses the bubbles.
    pub fn new(animation: Animation, pace: Pace, chance: u8, now: u32) -> Self {
        let mut playing = Self {
            animation,
            step: 0,
            bubbles: None,
            each: 0,
            next_at: now,
            rests_until: None,
            ends_at: None,
            paused_at: None,
        };
        playing.set_pace(pace, now);
        playing.choose_bubbles(false, chance);
        playing
    }

    /// The person chose another one. It goes on from the same step, and its time begins again.
    pub fn set_pace(&mut self, pace: Pace, now: u32) {
        let speed = u32::from(self.animation.per_second) * u32::from(pace.speed) / 100;
        self.each = 1000 / speed.clamp(1, 1000);
        let seconds = match pace.stay {
            Stay::AsItSays => self.animation.seconds.into(),
            Stay::Seconds(seconds) => seconds.min(Stay::MOST_SECONDS),
            Stay::Forever => 0,
        };
        self.ends_at = (seconds > 0).then(|| now.wrapping_add(seconds * 1000));
        self.next_at = now.wrapping_add(self.each);
    }

    pub fn stood(&self, now: u32) -> Stood {
        let left = |until: u32| if has_come(until, now) { 0 } else { until.wrapping_sub(now) };
        Stood { step: self.step, rests_for: self.rests_until.map_or(0, left), ends_in: self.ends_at.map(left) }
    }

    /// Goes on from where the same animation was, when all of it had to go meanwhile. `chance` chooses the bubbles.
    pub fn stand(&mut self, stood: Stood, chance: u8, now: u32) {
        let steps = u16::from(self.animation.passive())
            + u16::from(self.animation.active()) * u16::from(self.animation.cycles.max(1));
        self.step = if stood.step < steps { stood.step } else { 0 };
        self.rests_until = (stood.rests_for > 0).then(|| now.wrapping_add(stood.rests_for));
        let ends_at = stood.ends_in.map(|left| now.wrapping_add(left));
        // The person may have chosen a shorter time since.
        self.ends_at = self.ends_at.map(|own| ends_at.filter(|end| has_come(*end, own)).unwrap_or(own));
        self.choose_bubbles(self.is_active(), chance);
    }

    pub const fn animation(&self) -> &Animation {
        &self.animation
    }

    /// The number of the picture that shows.
    pub fn picture(&self) -> u8 {
        self.picture_at(self.step)
    }

    /// The picture after it, if nobody presses a key, so that it can be read in time.
    pub fn next_picture(&self) -> u8 {
        self.picture_at(self.next_step())
    }

    /// Where the first bubble of this part is, when it has any.
    pub const fn bubbles(&self) -> Option<Place> {
        self.bubbles
    }

    pub fn shows(&self, bubble: &Bubble) -> bool {
        (u16::from(bubble.first)..=u16::from(bubble.last)).contains(&self.step)
    }

    /// Whether the next bubble of the set takes the place of this one. That only happens in the active part.
    pub fn is_over(&self, bubble: &Bubble) -> bool {
        self.is_active() && self.step > u16::from(bubble.last)
    }

    /// When [`tick`](Self::tick) has something to do. None while it is paused.
    pub fn next_at(&self) -> Option<u32> {
        self.paused_at.is_none().then_some(self.next_at)
    }

    pub fn tick(&mut self, now: u32, chance: u8) -> Turn {
        if self.paused_at.is_some() || !has_come(self.next_at, now) {
            return Turn::Nothing;
        }
        self.end_rest(now);
        self.next_at = self.next_at.wrapping_add(self.each);
        // Steps that nobody saw are not made up for.
        if has_come(self.next_at, now) {
            self.next_at = now.wrapping_add(self.each);
        }
        let was_active = self.is_active();
        self.step = self.next_step();
        if !(was_active && self.step == 0) {
            return Turn::Step;
        }
        self.rests_until = Some(now.wrapping_add(u32::from(self.animation.rest) * 1000));
        self.choose_bubbles(false, chance);
        Turn::Part
    }

    /// The person pressed a key, whichever it was. The active part plays, unless it is playing or its rest is not over.
    pub fn press(&mut self, now: u32, chance: u8) -> Turn {
        self.end_rest(now);
        let is_resting = self.rests_until.is_some();
        if self.paused_at.is_some() || self.is_active() || self.animation.active() == 0 || is_resting {
            return Turn::Nothing;
        }
        self.step = self.animation.passive().into();
        self.next_at = now.wrapping_add(self.each);
        self.choose_bubbles(true, chance);
        Turn::Part
    }

    /// When another animation takes its place. None when never, and while it is paused.
    pub fn ends_at(&self) -> Option<u32> {
        self.ends_at.filter(|_| self.paused_at.is_none())
    }

    /// Whether it is time for another animation. A pause does not count.
    pub fn has_ended(&self, now: u32) -> bool {
        self.ends_at.is_some_and(|end| has_come(end, self.paused_at.unwrap_or(now)))
    }

    /// Stands still on its picture, while something else is open.
    pub fn pause(&mut self, now: u32) {
        self.paused_at.get_or_insert(now);
    }

    /// Goes on from there.
    pub fn resume(&mut self, now: u32) {
        let Some(paused_at) = self.paused_at.take() else { return };
        let pause = now.wrapping_sub(paused_at);
        self.next_at = self.next_at.wrapping_add(pause);
        self.ends_at = self.ends_at.map(|end| end.wrapping_add(pause));
    }

    fn end_rest(&mut self, now: u32) {
        self.rests_until = self.rests_until.filter(|until| !has_come(*until, now));
    }

    fn is_active(&self) -> bool {
        self.step >= self.animation.passive().into()
    }

    fn next_step(&self) -> u16 {
        let (passive, active) = (u16::from(self.animation.passive()), u16::from(self.animation.active()));
        let next = self.step + 1;
        let end = if self.is_active() { passive + active * u16::from(self.animation.cycles.max(1)) } else { passive };
        if next < end { next } else { 0 }
    }

    fn picture_at(&self, step: u16) -> u8 {
        let (passive, active) = (u16::from(self.animation.passive()), u16::from(self.animation.active()));
        let step = match step.checked_sub(passive) {
            Some(beyond) => passive + beyond % active.max(1),
            None => step,
        };
        self.animation.picture(step.into())
    }

    fn choose_bubbles(&mut self, is_active: bool, chance: u8) {
        let mut sets = self.animation.sets(is_active);
        let count = sets.clone().count();
        self.bubbles = usize::from(chance).checked_rem(count).and_then(|at| sets.nth(at));
    }
}

/// Whether a time is not ahead of now. It goes wrong for what is more than 24 days away, and nothing here is.
fn has_come(time: u32, now: u32) -> bool {
    now.wrapping_sub(time) < 1 << 31
}
