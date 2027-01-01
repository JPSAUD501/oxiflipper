// SPDX-License-Identifier: GPL-3.0-only

//! What is on the display before the device starts again, and when it did not.

use oxiflipper_design::{Action, Content, Message, Page, Picture, Scroll, Turn, View};
use oxiflipper_ports::machine::Start;
use oxiflipper_ui::{Shown, Sight, keys, options::NoOptions};

use crate::always::*;

/// What comes, before the display goes dark.
pub(crate) fn show_recovery(scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let turn = sight.settings.turn;
    let action = Some(Action::hold(sight.say(RESTART)));
    let page = Content::Page(Page::new(sight.say(keys::in_the_recovery(turn)), scroll));
    let title = sight.say(if turn == Turn::Portrait { RECOVERY_SHORT } else { RECOVERY });
    to.view("recovery", &View { action, ..View::new(title, page) });
}

pub(crate) fn show_restarting(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    to.view("restarting", &View::new("", Content::Loading(sight.say(RESTARTING))));
}

pub(crate) fn show_failed(start: Start, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let turn = sight.settings.turn;
    let picture = keys::held_to_restart(turn);
    let (heading, body) = (sight.say(NOT_RESTARTED), sight.say(keys::hold_to_restart(turn)));
    let message = Message { picture: Picture::Large(&picture), heading, body, progress: None };
    let title = if start == Start::Again { BATTERY } else { RECOVERY };
    to.view("restart.failed", &View::new(sight.say(title), Content::Message(message)));
}
