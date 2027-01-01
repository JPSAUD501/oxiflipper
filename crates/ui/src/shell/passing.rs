// SPDX-License-Identifier: GPL-3.0-only

//! Which way one picture becomes the next. Only the display knows of it: what the keys do, what a program reads and what
//! every test of a screen looks at is the picture at rest, from the first step on.

use oxiflipper_design::{FRAME, Frame, From, Key, Motion, Passage, Past, STEP, Turn, Way, Went};

use super::{BLINK, LIT, Scene, Shell};
use crate::{
    app::{App, Change},
    beside::Beside,
    lock::Locked,
};

/// How often a picture on which nothing moves is looked at again, in milliseconds. It has the time and the battery on it,
/// and nobody tells the shell of those. A clock with seconds shows each of them.
pub(super) const REST: u32 = 800;

/// Whose the picture is, from what is under the others to what is over them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Area,
    /// A mod that opens, or did not.
    Opening,
    Panel,
    Guest,
    Lock,
    LockPanel,
    Passcode,
    /// The start, before the first screen.
    Start,
    /// What nothing leads to or away from: the picture closes by itself, or all is being deleted.
    Alone,
}

/// The way from the picture before to the one that is there.
pub(super) struct Passing {
    passage: Option<Passage>,
    /// Those of the picture that is there.
    layer: Layer,
    turn: Turn,
    /// The key that is being followed.
    pub key: Option<Key>,
    /// How the app got to a screen that no picture shows yet.
    went: Option<Went>,
    /// What went on in the area as something came over it. What had ended there does not end again under the panel.
    covered: Past,
}

impl Passing {
    pub const fn new(turn: Turn) -> Self {
        Self { passage: None, layer: Layer::Area, turn, key: None, went: None, covered: Past::NOTHING }
    }

    /// Another screen is there: this is [`Change::Returned`] when it is one from before.
    pub const fn goes(&mut self, change: Change) {
        self.went = Some(match (change, self.key) {
            (Change::Returned, _) | (_, Some(Key::Back)) => Went::Back,
            (_, Some(Key::Down)) => Went::Down,
            (_, Some(_)) => Went::Ok,
            (_, None) => Went::ByItself,
        });
    }
}

impl<A: App> Shell<A> {
    fn layer(&self) -> Layer {
        match (self.scene, &self.locked) {
            (Some((Scene::Start, _)), _) => Layer::Start,
            (Some(_), _) => Layer::Alone,
            _ if self.guests.is_on() && !self.is_covered() => Layer::Guest,
            (None, Some(locked)) if locked.is_erasing() => Layer::Alone,
            (None, Some(locked)) if locked.has_panel() => Layer::LockPanel,
            (None, Some(locked)) if Locked::is_asking(locked) => Layer::Passcode,
            (None, Some(_)) => Layer::Lock,
            (None, None) if self.panel.is_some() => Layer::Panel,
            // A program that has the display.
            (None, None) if self.lent.is_some() => Layer::Guest,
            (None, None) if self.opening.is_some() => Layer::Opening,
            (None, None) => Layer::Area,
        }
    }

    /// The person is done with the device, so its light goes off once the cover is down. What lights it from here on keeps
    /// it as always, and one that is off already stays so.
    pub(super) fn darken_behind_the_cover(&mut self) {
        let comes_down = self.settings.display.motion == Motion::Full && self.settings.lock_shows.slides;
        let left = if comes_down { Way::Shut.lasts() } else { 0 };
        self.lit = self.lit.filter(|_| self.is_awake()).map(|_| self.now.wrapping_sub(LIT - left));
    }

    /// What the picture before this one showed of the same thing.
    pub(super) fn past(&self) -> Past {
        let is_uncovered = self.passing.layer != Layer::Area && self.layer() == Layer::Area;
        if is_uncovered { self.passing.covered } else { self.shown.as_ref().map(Frame::past).unwrap_or_default() }
    }

    /// The picture that is there took the place of `before`, or is still the same one when there is none.
    /// Its place is used for another picture then, because one more would be 1 KB of the stack.
    pub(super) fn passes(&mut self, before: Option<&mut Frame>) {
        let (layer, turn, went) = (self.layer(), self.settings.turn, self.passing.went.take());
        let from = core::mem::replace(&mut self.passing.layer, layer);
        let held = core::mem::replace(&mut self.passing.turn, turn);
        if let Some(before) = before.as_deref().filter(|_| from == Layer::Area && layer != Layer::Area) {
            self.passing.covered = before.past();
        }
        let (Some(before), Some(after)) = (before, &self.shown) else { return };
        // Who sends has to see it at once, and an alarm does not come slowly.
        let is_sending = layer == Layer::Area && self.app.nature().is_sending();
        let is_urgent = is_sending || layer == Layer::Guest && self.is_ringing();
        if self.settings.display.motion == Motion::Less || is_urgent && (went.is_some() || from != layer) {
            self.passing.passage = None;
            return;
        }
        // Where it only says something else, the way that it is on leads there.
        let way = if held != turn { Some(Way::turn(held, turn)) } else { way(from, layer, went, before, after) };
        // Something on the new picture may bring it in, or the person wants the cover to be simply there.
        let is_there =
            after.comes_in() || matches!(way, Some(Way::Shut | Way::Lift)) && !self.settings.lock_shows.slides;
        if is_there {
            self.passing.passage = None;
            return;
        }
        let Some(way) = way else { return };
        self.set_out(before, way);
        let (Some(passage), Some(after)) = (&self.passing.passage, &self.shown) else { return };
        // First the picture comes, and then what moves on it.
        let time = passage.left(self.now);
        let keeps_scene = passage.keeps_scene(after);
        let goes_along = passage.goes_along();
        if !goes_along && self.trail.get_mut().hold(time) {
            self.draw_moving(before);
            core::mem::swap(self.shown.get_or_insert_with(Frame::new), before);
        }
        if let Some(shown) = self.shown.as_mut().filter(|_| !keeps_scene) {
            shown.wait_with_end(self.now, time);
        }
    }

    /// Apart, so that the room for a second picture is not on the stack while one is drawn.
    #[inline(never)]
    fn set_out(&mut self, before: &Frame, way: Way) {
        let (passage, turn, now) = (&mut self.passing.passage, self.settings.turn, self.now);
        match passage {
            Some(passage) => passage.turn_to(before, way, turn, now),
            None => *passage = Some(Passage::new(before.clone(), way, turn, now)),
        }
    }

    /// Whether the way to the picture that is there has another step to show.
    pub(super) fn is_step_due(&self) -> bool {
        self.passing.passage.as_ref().is_some_and(|passage| passage.next_in(self.now) == 0)
    }

    /// The picture for the display, when there is another one than it has.
    pub(super) fn passing_picture(&mut self) -> Option<&Frame> {
        let is_new = core::mem::take(&mut self.is_new);
        let shown = self.shown.as_ref()?;
        let passage = &mut self.passing.passage;
        if passage.as_ref().is_some_and(|passage| passage.is_over(self.now)) {
            *passage = None;
            return Some(shown);
        }
        match passage {
            Some(passage) => (is_new || passage.next_in(self.now) == 0).then(|| passage.step(shown, self.now)),
            None => is_new.then_some(shown),
        }
    }

    /// In how many milliseconds the picture may be another one without a key, an event or a change of what is told here:
    /// at the next step of a way to it, of what a key moved, or of what goes on. Without one nothing moves, and nobody has
    /// to draw.
    pub fn next_picture(&self) -> Option<u32> {
        let passage = self.passing.passage.as_ref().map(|passage| passage.next_in(self.now));
        let drawing = self.next_drawing().map(|every| every.saturating_sub(self.now.wrapping_sub(self.drawn)));
        let refuses = self.locked.as_ref().and_then(|locked| locked.refuses_for(self.now));
        [passage, drawing, refuses].iter().flatten().min().copied()
    }

    /// The same for what is drawn once the passage is over, counted from when it was drawn last.
    fn next_drawing(&self) -> Option<u32> {
        let is_filling = self.fingers.keys.is_down();
        let (marks, _) = self.marks();
        // What is sent has a time that it has to keep, and a picture has not.
        let is_sending = self.app.nature().is_sending();
        let step = if self.settings.display.motion == Motion::Full && !is_sending { FRAME } else { STEP };
        let is_moving = self.trail.borrow().is_moving()
            || is_filling
            // They come as soon as they may.
            || marks.contains(&true)
            // The mark of a held key blinks after a tap.
            || self.tapped.is_some_and(|tapped| self.now.wrapping_sub(tapped) < 5 * BLINK);
        let moves = self.shown.as_ref().and_then(Frame::next_in).map(|every| every.max(step));
        let waits = self.is_stale.then_some(STEP);
        // Another picture may be ready behind the words of the lock.
        let behind = self.goes_on(Beside::Lock).then_some(STEP);
        let counts = self.guests.next_count(self.drawn);
        let next = [moves, is_moving.then_some(step), waits, behind, counts].iter().flatten().min().copied();
        // Nobody sees each step of it in the dark.
        let is_dark = !self.is_awake() && !is_filling && self.scene.is_none();
        next.map(|every| if is_dark { REST } else { every })
    }

    /// How long after the last picture another one is drawn in any case.
    pub(super) fn period(&self) -> u32 {
        self.next_drawing().unwrap_or(REST).min(REST)
    }

    pub(super) fn is_picture_due(&self) -> bool {
        self.now.wrapping_sub(self.drawn) >= self.period()
    }
}

fn way(from: Layer, to: Layer, went: Option<Went>, before: &Frame, after: &Frame) -> Option<Way> {
    use Layer::{Alone, Area, Guest, Lock, LockPanel, Opening, Panel, Passcode, Start};
    Some(match (from, to) {
        (Area, Area) | (Opening, Opening) => return Way::between(before, after, went),
        (Alone, _) | (_, Alone | Start) => return None,
        (Start, _) => Way::Tide,
        (Guest, Guest) => return went.map(|_| Way::Change),
        (Lock, Lock) | (Panel, Panel) | (LockPanel, LockPanel) | (Passcode, Passcode) => return None,
        (_, Guest) | (Lock | LockPanel, Passcode) => Way::Over(From::Below),
        (Guest, _) | (Passcode, Lock) => Way::Away(From::Below),
        (_, Panel) | (Lock | Passcode, LockPanel) => Way::Over(From::Above),
        (LockPanel, Lock) => Way::Away(From::Above),
        (_, Lock | LockPanel | Passcode) => Way::Shut,
        (Lock | LockPanel | Passcode, _) => Way::Lift,
        // A row of it opened something.
        (Panel, _) if went == Some(Went::Ok) => Way::Into,
        (Panel, _) => Way::Away(From::Above),
        (Area, Opening) => Way::Into,
        (Opening, Area) if went == Some(Went::Back) => Way::Back,
        (Opening, Area) => Way::Change,
    })
}
