// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Found, Icon, Message, Name, Picture, View};
use oxiflipper_ui::{Both, Language, Shown, Stays, words::common};

use crate::{HOLD_STILL, SAVE, Tag};

const CARD_READ: Both = Both("Card read", "Cartão lido");
const KEY_READ: Both = Both("Key read", "Chave lida");
const MORE: Both = Both("More", "Mais");
const PRESS_OK: Both = Both("Press OK", "Aperte OK");
const THEN_HOLD: Both = Both("Then hold it to the reader", "E encoste no leitor");
const ON: Both = Both("On", "Ativo");
const TO_READER: Both = Both("Hold it to the reader", "Encoste no leitor");
const READER_HERE: Both = Both("A reader is here", "Tem um leitor");
const READER_READ: Both = Both("It was read", "O leitor leu");
const TAKE_IT_OFF: Both = Both("Take it off once it opens", "Tire quando abrir");

/// What came out of a reading. The rows are Save, Use and More, in this order.
pub fn show_found<T: Tag>(tag: &T, selected: usize, to: &mut Shown<'_>, language: Language) {
    let title = tag.title();
    let actions = [
        Action::press(SAVE.of(language)),
        Action::press(common::USE.of(language)).sends(),
        Action::press(MORE.of(language)),
    ];
    let found = Found { icon: tag.icon(), thing: Name(title.as_str()), actions: &actions, selected };
    to.view("found", &View::new(T::SORT.say(CARD_READ, KEY_READ).of(language), Content::Found(found)));
}

/// What a saved one opens to. Only OK sends it, and Down leads to its details.
pub fn show_ready(icon: Icon, name: &str, to: &mut Shown<'_>, language: Language) {
    let message = Message {
        picture: Picture::Icon(icon),
        heading: PRESS_OK.of(language),
        body: THEN_HOLD.of(language),
        progress: None,
    };
    let action = Some(Action::press(common::USE.of(language)).sends());
    let more = Some(common::DETAILS.of(language));
    to.view("ready", &View { more, action, ..View::new(Name(name), Content::Invite(message)) });
}

/// Whether a reader is there while the device is the card. What the reader does then only it knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Reader {
    #[default]
    Unknown,
    /// Its field is felt.
    Near,
    /// It asked for the number, and got it.
    Asked,
}

/// The device is the card now, until Back. No other key ends it, or a thumb that slips would close the gate.
pub fn show_use(reader: Reader, name: &str, to: &mut Shown<'_>, language: Language) {
    let (icon, heading, body) = match reader {
        Reader::Unknown => (Icon::Badge, ON, TO_READER),
        Reader::Near => (Icon::Badge, READER_HERE, HOLD_STILL),
        // Nobody but the person knows whether it opened.
        Reader::Asked => (Icon::Check, READER_READ, TAKE_IT_OFF),
    };
    let message = Message {
        picture: Picture::Emitting(icon),
        heading: heading.of(language),
        body: body.of(language),
        progress: None,
    };
    let back = Some(common::STOP.of(language));
    to.view("use", &View { back, ..View::new(Name(name), Content::Message(message)) });
}
