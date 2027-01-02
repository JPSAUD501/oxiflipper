// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Message, Picture, View};
use oxiflipper_ui::{Arrival, Guest, Language, Posed, Rank, Shown};

use crate::always::*;

/// The device could not keep something in its own memory: a setting, the passcode or who paired. What it was makes no
/// difference to what the person can do, so there is one for all.
pub static UNKEPT: Unkept = Unkept;

pub struct Unkept;

impl Guest for Unkept {
    fn area(&self) -> &'static str {
        "settings"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn count(&self) -> usize {
        1
    }

    fn show(&self, _: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let heading = NOT_KEPT.of(language);
        let body = LAST_CHANGE_IS_LOST.of(language);
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let action = Some(Action::press(CLOSE.of(language)).harmless());
        let title = MEMORY.of(language);
        to.view("unkept", &View { action, ..View::new(title, Content::Message(message)) });
    }
}

impl Posed for Unkept {
    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}
