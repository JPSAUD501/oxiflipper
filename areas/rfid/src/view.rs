// SPDX-License-Identifier: GPL-3.0-only

//! What more than one part shows.

use oxiflipper_design::{Content, Hold, Icon, Label, Line, List, Message, Name, Picture, Row, View};
use oxiflipper_ui::{Area, Both, Shown, Sight, words::common};

use crate::{Options, Rfid, Work, screen::Screen};

pub(crate) const LOADING: Both = Both("Loading", "Carregando");
pub(crate) const TO_BACK: Both = Both("Hold it to the back", "Encoste atrás");
pub(crate) const HOLD_STILL: Both = Both("Hold it still", "Não tire");
pub(crate) const DONE: Both = Both("Done", "Pronto");
pub(crate) const SENDING: Both = Both("Sending", "Enviando");
pub(crate) const TO_READER: Both = Both("Its back to the reader", "Costas no leitor");
pub(crate) const WORKING: Both = Both("Working", "Agindo");

/// What a program does with the card, in the words that the person knows from doing it.
const fn acts(work: &Work) -> (Picture<'static>, Both, Both) {
    let hears = Picture::Receiving(Icon::Card);
    match work {
        Work::Use { .. } => (Picture::Holding(Hold::Reader), Both("On", "Ativo"), TO_READER),
        Work::Send { .. } => (Picture::Holding(Hold::Reader), SENDING, TO_READER),
        Work::Listen { .. } => (hears, Both("Reading", "Lendo"), HOLD_STILL),
        Work::Record { .. } => (hears, Both("Recording", "Gravando"), HOLD_STILL),
        Work::Copy { .. } => (Picture::Emitting(Icon::Card), Both("Copying", "Copiando"), HOLD_STILL),
        Work::Unlock { .. } => (Picture::Emitting(Icon::Lock), Both("Trying passwords", "Tentando senhas"), HOLD_STILL),
        Work::Analyze { .. } => (Picture::Icon(Icon::Eye), Both("Looking", "Procurando"), Both("", "")),
        Work::Save { .. } | Work::Edit { .. } => (Picture::Icon(Icon::Card), Both("Saving", "Salvando"), Both("", "")),
        _ => (Picture::Icon(Icon::Card), WORKING, Both("", "")),
    }
}

pub(crate) fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

/// The name of what this is about, or that of the area.
fn title<'a>(name: &'a Line, sight: &Sight<'_, Options>) -> Label<'a> {
    if name.as_str().is_empty() { sight.say(Rfid::CARD.title).into() } else { Name(name.as_str()).into() }
}

pub(crate) type Rows<'a> = dyn Fn(usize, &mut dyn FnMut(Row<'_>)) + 'a;

/// A list of a few rows of ours, each of which opens something.
pub(crate) fn list<'a>(count: usize, selected: usize, row: &'a Rows<'a>) -> Content<'a> {
    Content::List(List { count, selected, row, empty: None })
}

pub(crate) fn show_any(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let name = area.hand.name();
    match &area.screen {
        Screen::Opening { .. } => {
            to.view(area.opens_as(), &View::new(Name(name.as_str()), Content::Loading(sight.say(common::OPENING))));
        }
        Screen::Running { work, done } => {
            let content = if *done && area.has_failed() {
                Content::Message(message(Picture::Icon(Icon::Warning), sight.say(common::FAILED), ""))
            } else if *done {
                Content::Message(message(Picture::Icon(Icon::Check), sight.say(DONE), ""))
            } else {
                let (picture, heading, body) = acts(work);
                Content::Message(message(picture, sight.say(heading), sight.say(body)))
            };
            let back = (!*done).then(|| sight.say(common::STOP));
            to.view("running", &View { back, ..View::new(sight.say(Rfid::CARD.title), content) });
        }
        Screen::Broken { broken, details: None, .. } => broken.show(title(&name, sight), to, language),
        Screen::Broken { broken, details: Some(scroll), .. } => {
            broken.show_details(title(&name, sight), scroll, to, language);
        }
        _ => {}
    }
}

impl Rfid {
    /// While the file is read, the screen has the name of the one that is to come.
    fn opens_as(&self) -> &'static str {
        match self.screen {
            Screen::Opening { then: crate::Then::Copy } => "copy.opening",
            _ => "opening",
        }
    }
}
