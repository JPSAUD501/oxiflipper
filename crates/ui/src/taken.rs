// SPDX-License-Identifier: GPL-3.0-only

//! Something that the device has one of is taken, and the one question about it. Whoever asks it says which thing it is,
//! because "In use" alone does not tell a person what they would stop.

use oxiflipper_design::{Action, Content, Icon, Line, Name, Question, View};

use crate::{
    shown::Shown,
    words::{Both, Language},
};

/// What there is one of, so that only one at a time has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shared {
    Cable,
    Bluetooth,
    Nfc,
    Pins,
    SubGhz,
}

/// It, and what the person calls whoever has it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Taken {
    pub what: Shared,
    pub by: Line,
}

/// Whoever is asked to give it up, and what the answers are about.
#[derive(Clone, Copy)]
pub struct Take<'a> {
    pub by: &'a str,
    pub selected: usize,
    /// The yes goes on with something that is sent at once.
    pub sends: bool,
}

const LEAVE_IT: Both = Both("Leave it", "Deixar");
const USE_HERE: Both = Both("Use here", "Usar aqui");
const STOPS_IT: Both = Both("It stops if you use it here", "Usar aqui faz ele parar");

impl Shared {
    pub const fn is_in_use(self) -> Both {
        match self {
            Self::Cable => Both("The cable is in use", "Cabo em uso"),
            Self::Bluetooth => Both("Bluetooth is in use", "Bluetooth em uso"),
            Self::Nfc => Both("NFC is in use", "NFC em uso"),
            Self::Pins => Both("The pins are in use", "Pinos em uso"),
            Self::SubGhz => Both("The radio is in use", "Rádio em uso"),
        }
    }

    pub const fn icon(self) -> Icon {
        match self {
            Self::Cable => Icon::Usb,
            Self::Bluetooth => Icon::Bluetooth,
            Self::Nfc => Icon::Badge,
            Self::Pins => Icon::Pins,
            Self::SubGhz => Icon::Radio,
        }
    }

    /// Asks whether to take it. The first answer leaves it, and the second one is the yes.
    pub fn ask(self, name: &'static str, take: Take<'_>, to: &mut Shown<'_>, language: Language) {
        let Take { by, selected, sends } = take;
        let say = |words: Both| words.of(language);
        let yes = Action::press(say(USE_HERE));
        let answers = &[Action::press(say(LEAVE_IT)), if sends { yes.sends() } else { yes }];
        let question = Question { icon: self.icon(), thing: Name(by), words: say(STOPS_IT), by: "", answers, selected };
        to.view(name, &View::new(say(self.is_in_use()), Content::Question(question)));
    }
}
