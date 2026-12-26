// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Detail, Icon, List, Message, Picture, Row, View};
use oxiflipper_ui::{Both, Language, Shown, Stays, words::common};

use crate::{HOLD_STILL, Sort};

const READ_CARD: Both = Both("Read a card", "Ler cartão");
const READ_KEY: Both = Both("Read a contact key", "Ler chave de contato");
const TO_BACK: Both = Both("Hold it to the back", "Encoste atrás");
const TO_PINS: Both = Both("Hold it to the pins", "Encoste nos pinos");
const KEYS_ON_PINS: Both = Both("Contact keys go on the pins", "Chave vai nos pinos");
const ON_THE_BACK: Both = Both("On the back", "Atrás do aparelho");
const READING: Both = Both("Reading", "Lendo");
const SOMETHING: Both = Both("Something is there", "Tem algo aí");
const TURN_IT: Both = Both("Turn it or move it a bit", "Vire ou mexa um pouco");
const TYPE: Both = Both("Type", "Tipo");
const CHOOSE: Both = Both("Choose", "Escolher");

/// It listens until something answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    pub sort: Sort,
    pub hearing: Hearing,
    /// Whether the pins are listened to at the same time, so that a contact key is read here too.
    pub has_pins: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Hearing {
    #[default]
    Nothing,
    /// For a while already, and it is nothing that is known.
    Something,
    /// It is almost read.
    Begins,
}

impl Reading {
    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let (heading, body) = match self.hearing {
            Hearing::Begins => (HOLD_STILL, READING),
            Hearing::Something => (SOMETHING, TURN_IT),
            Hearing::Nothing => match self.sort {
                Sort::Card if self.has_pins => (TO_BACK, KEYS_ON_PINS),
                Sort::Card => (TO_BACK, Both("", "")),
                Sort::Key => (TO_PINS, ON_THE_BACK),
            },
        };
        let icon = if self.sort == Sort::Card { Icon::Card } else { Icon::Key };
        let message = Message {
            picture: Picture::Receiving(icon),
            heading: heading.of(language),
            body: body.of(language),
            progress: None,
        };
        let title = self.sort.say(READ_CARD, READ_KEY).of(language);
        let back = Some(common::STOP.of(language));
        let more = Some(TYPE.of(language));
        to.view("read", &View { back, more, ..View::new(title, Content::Message(message)) });
    }
}

/// One way to listen, for this reading only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Way {
    pub words: Both,
    pub is_used: bool,
}

pub fn show_ways(ways: &[Way], selected: usize, to: &mut Shown<'_>, language: Language) {
    let choose = Action::press(CHOOSE.of(language));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if let Some(way) = ways.get(at) {
            show(Row::new(way.words.of(language), choose).detail(Detail::Chosen(way.is_used)));
        }
    };
    let list = List { count: ways.len(), selected, row: &row, empty: None };
    to.view("read.kind", &View::new(TYPE.of(language), Content::List(list)));
}
