// SPDX-License-Identifier: GPL-3.0-only

//! What a computer types goes into the keyboard that is on the screen. The areas know nothing of it: they give their
//! keyboard each touch, and this is one.

use oxiflipper_design::{Content, Keyboard, Touch, Typed, View};

use super::{Does, Shell};
use crate::{
    app::App,
    shown::{Eye, Seen},
    work::By,
};

/// Looks for a keyboard, and whether what is in it can be saved.
struct Finder {
    can_save: Option<bool>,
}

impl Eye for Finder {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        if let Seen::View(View { content: Content::Keyboard { keyboard, .. }, .. }) = seen {
            self.can_save = Some(Keyboard::can_save(keyboard));
        }
    }
}

impl<A: App> Shell<A> {
    /// Whoever sits at a computer typed this. It says whether a keyboard is on the screen, and so took it, also when the
    /// text is full or cannot have that letter. When there is none, the key of the computer may stand for one of the
    /// device.
    ///
    /// It is as good as a finger: it lights the display, and puts off the lock and the turning off. Only Back is
    /// stronger. What still comes from a program that it stopped goes nowhere.
    pub fn types(&mut self, typed: Typed, now: u32) -> bool {
        self.now = now;
        let is_refused = self.refused.is_some();
        if !is_refused {
            (self.used, self.lit) = (now, Some(now));
        }
        let mut finder = Finder { can_save: None };
        self.see(&mut finder);
        let Some(can_save) = finder.can_save else { return false };
        let is_save = typed == Typed::Save;
        if !is_refused && (can_save || !is_save) {
            // Nothing that a finger was about to do was for this text.
            self.settle();
            self.fingers.forget();
            self.act(Touch::Type(typed), Does { is_ok: is_save, sends: false, commits: is_save }, By::Person);
        }
        true
    }
}
