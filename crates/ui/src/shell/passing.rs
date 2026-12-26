// SPDX-License-Identifier: GPL-3.0-only

//! Which way one picture becomes the next. Only the display knows of it: what the keys do, what a program reads and what
//! every test of a screen looks at is the picture at rest, from the first step on.

use oxiflipper_design::{FRAME, Frame, From, Key, Motion, Passage, Turn, Way, Went};

use super::{PAUSE, Scene, Shell};
use crate::{
    app::{App, Change},
    lock::Locked,
};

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
}

impl Passing {
    pub const fn new(turn: Turn) -> Self {
        Self { passage: None, layer: Layer::Area, turn, key: None, went: None }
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
            (None, None) if self.opening.is_some() => Layer::Opening,
            (None, None) => Layer::Area,
        }
    }

    /// The picture that is there took the place of `before`, or is still the same one when there is none.
    pub(super) fn passes(&mut self, before: Option<Frame>) {
        let (layer, turn, went) = (self.layer(), self.settings.turn, self.passing.went.take());
        let from = core::mem::replace(&mut self.passing.layer, layer);
        let held = core::mem::replace(&mut self.passing.turn, turn);
        let (Some(before), Some(after)) = (before, &self.shown) else { return };
        // Who sends has to see it at once, and an alarm does not come slowly.
        let is_sending = layer == Layer::Area && self.app.nature().is_sending();
        let is_urgent = is_sending || layer == Layer::Guest && self.is_ringing();
        if self.settings.display.motion == Motion::Less || is_urgent && (went.is_some() || from != layer) {
            self.passing.passage = None;
            return;
        }
        let way = if held != turn { Some(Way::turn(held, turn)) } else { way(from, layer, went, &before, after) };
        match (way, &mut self.passing.passage) {
            // It only says something else, and the way that it is on leads there.
            (None, _) => {}
            (Some(way), Some(passage)) => passage.turn_to(&before, way, turn, self.now),
            (Some(way), passage) => *passage = Some(Passage::new(before, way, turn, self.now)),
        }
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
            Some(passage) => (is_new || passage.is_due(self.now)).then(|| passage.step(shown, self.now)),
            None => is_new.then_some(shown),
        }
    }

    /// How soon the picture may be another one without a key, in milliseconds: at the next step of a way to it, or of
    /// what goes on.
    pub fn next_picture(&self) -> u32 {
        if self.passing.passage.is_some() { FRAME } else { self.next_drawing() }
    }

    pub(super) fn next_drawing(&self) -> u32 {
        let is_moving =
            self.shown.as_ref().is_some_and(|shown| shown.next_in() == Some(FRAME)) || self.trail.borrow().is_moving();
        if is_moving { FRAME } else { PAUSE }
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
