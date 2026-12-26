// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, Message, Picture, View};
use oxiflipper_ui::{Arrival, Both, Guest, Language, Rank, Shown};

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
        let heading = Both("Not saved", "Não foi salvo").of(language);
        let body = Both("The last change is lost at turn off", "A última mudança some ao desligar").of(language);
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let action = Some(Action::press(Both("Close", "Fechar").of(language)).harmless());
        let title = Both("Device memory", "Memória").of(language);
        to.view("unkept", &View { action, ..View::new(title, Content::Message(message)) });
    }

    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}
