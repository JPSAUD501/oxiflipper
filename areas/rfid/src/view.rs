// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like, but for those of the other part.

use oxiflipper_design::{Action, Content, Detail, Hold, Icon, Label, Line, List, Message, Name, Picture, Row, View};
use oxiflipper_rfid::Demodulation;
use oxiflipper_tags::{
    self as tags, Menu, Menus, Reading, Tag, show_found, show_ready, show_saved, show_use, show_ways,
};
use oxiflipper_ui::{Area, Both, NewNames, Shown, Sight, Target, words::common};

use crate::{
    Draft, Home, InHand, Listen, Options, Rfid, Work, folder_of,
    screen::{Place, Screen},
};

const READ_CARD: Both = Both("Read a card", "Ler cartão");
const SAVED_ONES: Both = Both("Saved ones", "Os salvos");
const UNSAVED: Both = Both("Unsaved", "Não salvo");
const NEW: Both = Both("New", "Novo");
const UNLOCK: Both = Both("Unlock", "Destravar");
const RECORDINGS: Both = Both("Recordings", "Gravações");

const ANYTHING: Both = Both("Any card", "Todos");
const MOST_125: Both = Both("EM/HID/FDX", "EM/HID/FDX");
const INDALA: Both = Both("Indala/Keri", "Indala/Keri");

/// How a reading may listen.
pub(crate) const WAYS: [(Both, Listen); 3] =
    [(ANYTHING, Listen::Turns), (MOST_125, Listen::Only(Demodulation::Ask)), (INDALA, Listen::Only(Demodulation::Psk))];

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

pub(crate) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let name = area.hand.name();
    match &area.screen {
        Screen::At(place) => show_place(area, *place, name.as_str(), to, sight),
        Screen::Read { hearing } => {
            Reading { sort: InHand::SORT, hearing: *hearing, has_pins: false }.show(to, language)
        }
        Screen::Ways { selected } => {
            let ways = WAYS.map(|(words, listen)| tags::Way { words, is_used: listen == area.listen });
            show_ways(&ways, *selected, to, language);
        }
        Screen::Naming { naming, .. } => naming.show(&area.wanted(NewNames::of(sight.settings)), to),
        Screen::Saved { name, problem } => show_saved(name.as_str(), *problem, to, language),
        Screen::Use { reader, .. } => show_use(InHand::SORT, *reader, name.as_str(), to, language),
        Screen::Details { scroll, .. } => {
            if let Some(hand) = area.hand.card() {
                hand.facts(language).show(name.as_str(), folder_of(hand), scroll, to, language);
            }
        }
        _ => show_any(area, to, sight),
    }
}

/// What is no more of one part than of the other.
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

fn show_place(area: &Rfid, place: Place, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let is_favorite = area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
    match place {
        Place::Home(selected) => {
            let open = Action::press(sight.say(common::OPEN));
            let kind = area.waiting.draft().map(|Draft { card, .. }| InHand::new(card).kind()).unwrap_or_default();
            let rows = Home::rows(area.waits());
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(row) = rows.get(at) else { return };
                let (words, icon) = match row {
                    Home::Waiting => (UNSAVED, Icon::Card),
                    Home::Read => (READ_CARD, Icon::Read),
                    Home::Saved => (SAVED_ONES, Icon::Folder),
                    Home::New => (NEW, Icon::Plus),
                    Home::Unlock => (UNLOCK, Icon::Lock),
                    Home::Recordings => (RECORDINGS, Icon::File),
                };
                let detail = match row {
                    Home::Waiting => Detail::Text(Name(kind.as_str()).into()),
                    _ => Detail::None,
                };
                show(Row::new(sight.say(words), open).icon(icon).detail(detail));
            };
            let content = list(rows.len(), selected.at(area.waits()), &row);
            to.view("home", &View::new(sight.say(Rfid::CARD.title), content));
        }
        Place::Found(selected) => {
            if let Some(hand) = area.hand.card() {
                show_found(hand, selected, to, language);
            }
        }
        Place::Ready => show_ready(InHand::SORT, name, to, language),
        Place::More(selected) | Place::Edit(selected) => {
            let Some(hand) = area.hand.card() else { return };
            let (view, menu) = match place {
                Place::More(_) => ("more", Menu::Found),
                _ => ("edit", Menu::Saved),
            };
            Menus::of(hand, menu).show(view, name, selected, is_favorite, to, language);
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
