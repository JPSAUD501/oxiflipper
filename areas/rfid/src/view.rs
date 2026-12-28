// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Content, Detail, Dialing, Icon, Label, Line, List, Message, Name, Picture, Progress, Row, Text, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rfid::Demodulation;
use oxiflipper_tags::{
    self as tags, Menu, Menus, Reading, Tag, commands, it_is, show_found, show_ready, show_saved, show_use, show_ways,
    why,
};
use oxiflipper_ui::{Area, Both, Choice, Language, NewNames, Shown, Sight, Target, words::common};

use crate::{
    Home, InHand, Kind, Listen, Options, Rfid, Unlocked,
    card::{BYTES, LOOKS_WRONG, numbers, wrong},
    folder_of, password_of, recording_menu,
    screen::{Place, Recordings, Screen},
};

const READ_CARD: Both = Both("Read a card", "Ler cartão");
const SAVED_ONES: Both = Both("Saved ones", "Os salvos");
const TOOLS: Both = Both("Card tools", "Mais usos");

const ANYTHING: Both = Both("125 kHz", "125 kHz");
const MOST_125: Both = Both("Most cards", "A maioria");
const INDALA: Both = Both("Indala, Keri", "Indala, Keri");

/// How a reading may listen.
pub(crate) const WAYS: [(Both, Listen); 3] =
    [(ANYTHING, Listen::Turns), (MOST_125, Listen::Only(Demodulation::Ask)), (INDALA, Listen::Only(Demodulation::Psk))];

const LOADING: Both = Both("Loading", "Carregando");
const TYPE: Both = Both("Type", "Tipo");
const CHOOSE: Both = Both("Choose", "Escolher");
const DONE: Both = Both("Done", "Pronto");
const NEXT: Both = Both("Next", "Próximo");
const TYPE_IT: Both = Both("Type it", "Digitar");
const PASSWORD: Both = Both("Password", "Senha");
const TO_BACK: Both = Both("Hold it to the back", "Encoste atrás");
const HOLD_STILL: Both = Both("Hold it still", "Não tire");

const LOCK_WITH: Both = Both("Lock it with", "Travar com");
const NEW: Both = Both("New", "Nova");
const LAST: Both = Both("Last", "Última");
const COPIERS_KNOW: Both = Both("Too common", "Muito comum");

const UNLOCK: Both = Both("Unlock a T5577", "Destravar T5577");
const MAY_LOSE: Both = Both("It may lose its number", "Pode perder o número");
const START: Both = Both("Start", "Começar");
const NO_CARD_THERE: Both = Both("No card there", "Nenhum cartão");
const ANOTHER_CARD: Both = Both("Another card", "É outro cartão");
const AS_IT_WAS: Both = Both("It was left as it is", "Ficou como estava");
const NO_PASSWORD: Both = Both("No password now", "Já está sem senha");
const IS_EMPTY: Both = Both("It is an empty card now", "Agora está vazio");
const NONE_OPENED: Both = Both("None opened it", "Nenhuma abriu");
const IF_YOU_KNOW: Both = Both("Type it if you know it", "Digite se souber");
const ALREADY_OPEN: Both = Both("It was open already", "Já estava aberto");
const COPY_TO_IT: Both = Both("Copy to it", "Copiar nele");
const LAST_CARD: Both = Both("Card not saved", "Cartão não salvo");

const RECORDINGS: Both = Both("Recordings", "Gravações");
const RECORD: Both = Both("Record", "Gravar");
const TEN_SECONDS: Both = Both("It takes 10 seconds", "Leva 10 segundos");
const FIRST_OF_2: Both = Both("1 of 2", "1 de 2");
const SECOND_OF_2: Both = Both("2 of 2", "2 de 2");
const RECORDED: Both = Both("Recorded", "Gravado");
const NOT_RECORDED: Both = Both("Not recorded", "Não gravou");
const TOO_SLOW: Both = Both("The SD card is too slow", "O cartão SD é lento");
const WHICH_CARD: Both = Both("Which card?", "Qual cartão?");
const LOOKING: Both = Both("Looking", "Procurando");
const NOTHING_FOUND: Both = Both("Nothing found", "Nada encontrado");
const CAN_BE_SENT: Both = Both("It can still be sent", "Dá para enviar mesmo assim");
const SENDING: Both = Both("Sending", "Enviando");
const TO_READER: Both = Both("Hold it to the reader", "Encoste no leitor");
const SKIPS: Both = Both("It skips", "Está falhando");
const WORKING: Both = Both("Working", "Agindo");

fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

/// The name of what this is about, or that of the area.
fn title<'a>(name: &'a Line, sight: &Sight<'_, Options>) -> Label<'a> {
    if name.as_str().is_empty() { sight.say(Rfid::CARD.title).into() } else { Name(name.as_str()).into() }
}

type Rows<'a> = dyn Fn(usize, &mut dyn FnMut(Row<'_>)) + 'a;

/// A list of a few rows of ours, each of which opens something.
fn list<'a>(count: usize, selected: usize, row: &'a Rows<'a>) -> Content<'a> {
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
        Screen::Opening { .. } => {
            to.view(area.opens_as(), &View::new(Name(name.as_str()), Content::Loading(sight.say(common::OPENING))));
        }
        Screen::Use { reader, .. } => show_use(*reader, name.as_str(), to, language),
        Screen::Details { scroll, .. } => {
            if let Some(hand) = area.hand.card() {
                hand.facts(language).show(name.as_str(), folder_of(hand), scroll, to, language);
            }
        }
        Screen::Locks { selected, offered } => show_locks(*selected, *offered, to, sight),
        Screen::Password { keyboard, .. } => {
            let words = commands(language, NEXT, COPIERS_KNOW);
            to.view("password", &View::new(sight.say(PASSWORD), Content::Keyboard { keyboard, words }));
        }
        Screen::CopyReady { ready, .. } => ready.show(InHand::SORT, name.as_str(), to, language),
        Screen::Copying { copying, .. } => copying.show(InHand::SORT, name.as_str(), to, language),
        Screen::Numbers { selected, .. } => show_numbers(area, *selected, to, sight),
        Screen::Dial { dial, at } => {
            let Some(number) = area.draft.and_then(|draft| numbers(&draft).nth(*at)) else { return };
            // "At most" is too wide beside a twelve-digit largest, so the note is as short as the Portuguese one.
            let note: Line = match language {
                Language::English => Line::from_format(format_args!("Max {}", number.most)),
                Language::Portuguese => Line::from_format(format_args!("Até {}", number.most)),
            };
            let fits = dial.text().parse().is_ok_and(|value: u64| value <= number.most);
            let action = fits.then(|| Action::press(sight.say(DONE)));
            let content = Content::Dial(Dialing { dial, unit: "", note: note.as_str() });
            to.view("number", &View { action, ..View::new(sight.say(number.words), content) });
        }
        Screen::Bytes { keyboard, at } => {
            let words = commands(language, DONE, LOOKS_WRONG);
            let number = at.and_then(|at| area.draft.and_then(|draft| numbers(&draft).nth(at)));
            let (id, title) = number.map_or(("bytes", BYTES), |number| ("number", number.words));
            to.view(id, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
        }
        Screen::UnlockReady { heard, .. } => {
            let named;
            let heading = match heard {
                Some(card) => {
                    named = it_is(InHand::SORT, card.protocol().name(), language);
                    named.as_str()
                }
                None => sight.say(TO_BACK),
            };
            let content = Content::Invite(message(Picture::Icon(Icon::Lock), heading, sight.say(MAY_LOSE)));
            let action = Some(Action::press(sight.say(START)).commits());
            let more = Some(sight.say(PASSWORD));
            to.view("unlock.ready", &View { action, more, ..View::new(sight.say(UNLOCK), content) });
        }
        Screen::Unlocking { done, total, .. } => {
            let count: Line = match (total, language) {
                (0, _) => Line::default(),
                (_, Language::English) => Line::from_format(format_args!("{done} of {total}")),
                (_, Language::Portuguese) => Line::from_format(format_args!("{done} de {total}")),
            };
            let percent = (u64::from(*done) * 100 / u64::from((*total).max(1))).min(100) as u8;
            let message = Message {
                progress: Some(Progress::Known(percent)),
                ..message(Picture::Emitting(Icon::Lock), sight.say(HOLD_STILL), count.as_str())
            };
            let back = Some(sight.say(common::STOP));
            to.view("unlock", &View { back, ..View::new(sight.say(UNLOCK), Content::Message(message)) });
        }
        Screen::Unlocked(unlocked) => show_unlocked(*unlocked, to, sight),
        Screen::Recordings(recordings) => show_recordings(recordings, to, sight),
        Screen::Record { percent, .. } => {
            let half = if *percent < 50 { FIRST_OF_2 } else { SECOND_OF_2 };
            let message = Message {
                progress: Some(Progress::Known(*percent)),
                ..message(Picture::Receiving(Icon::Card), sight.say(HOLD_STILL), sight.say(half))
            };
            let back = Some(sight.say(common::STOP));
            to.view("record", &View { back, ..View::new(sight.say(RECORD), Content::Message(message)) });
        }
        Screen::Recorded { problem: None } => {
            let content = Content::Message(message(Picture::Icon(Icon::Check), sight.say(RECORDED), ""));
            to.view("recorded", &View::new(Name(name.as_str()), content));
        }
        Screen::Recorded { problem: Some(code) } => {
            let body = if *code == ProblemCode::TooLong { TOO_SLOW } else { why(*code) };
            let icon = Picture::Icon(Icon::Warning);
            let content = Content::Message(message(icon, sight.say(NOT_RECORDED), sight.say(body)));
            let action = Some(Action::press(sight.say(common::TRY_AGAIN)).commits());
            to.view("not.recorded", &View { action, ..View::new(sight.say(RECORD), content) });
        }
        Screen::Sending { skips, .. } => {
            let (heading, body) = if *skips { (SKIPS, TOO_SLOW) } else { (SENDING, TO_READER) };
            let content = Content::Message(message(Picture::Emitting(Icon::Card), sight.say(heading), sight.say(body)));
            let back = Some(sight.say(common::STOP));
            to.view("send", &View { back, ..View::new(Name(name.as_str()), content) });
        }
        Screen::Analyzing => {
            let message = Message {
                progress: Some(Progress::Unknown),
                ..message(Picture::Icon(Icon::Eye), sight.say(LOOKING), "")
            };
            let back = Some(sight.say(common::STOP));
            to.view("analyze", &View { back, ..View::new(sight.say(WHICH_CARD), Content::Message(message)) });
        }
        Screen::NoCard => {
            let message = message(Picture::Icon(Icon::Eye), sight.say(NOTHING_FOUND), sight.say(CAN_BE_SENT));
            to.view("no.card", &View::new(sight.say(WHICH_CARD), Content::Message(message)));
        }
        Screen::Running { work, done } => {
            let sending = matches!(work, crate::Work::Use { .. } | crate::Work::Send { .. });
            let content = if *done && area.has_failed() {
                Content::Message(message(Picture::Icon(Icon::Warning), sight.say(common::FAILED), ""))
            } else if *done {
                Content::Message(message(Picture::Icon(Icon::Check), sight.say(DONE), ""))
            } else if sending {
                Content::Message(message(Picture::Emitting(Icon::Card), sight.say(SENDING), sight.say(TO_READER)))
            } else {
                Content::Message(message(Picture::Receiving(Icon::Card), sight.say(WORKING), ""))
            };
            let back = (!*done).then(|| sight.say(common::STOP));
            to.view("running", &View { back, ..View::new(sight.say(Rfid::CARD.title), content) });
        }
        Screen::Kinds { .. } => {
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(WORKING), ""));
            to.view("kinds", &View::new(sight.say(TYPE), content));
        }
        Screen::Broken { broken, details: None } => broken.show(title(&name, sight), to, language),
        Screen::Broken { broken, details: Some(scroll) } => {
            broken.show_details(title(&name, sight), scroll, to, language);
        }
    }
}

fn show_place(area: &Rfid, place: Place, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let is_favorite = area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
    match place {
        Place::Home(selected) => {
            let open = Action::press(sight.say(common::OPEN));
            let waiting = area.hand.card().filter(|hand| hand.path.is_none());
            let waiting_name = waiting.map(|hand| hand.name());
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let (words, icon) = match Home::ALL.get(at) {
                    Some(Home::Read) => (READ_CARD, Icon::Read),
                    Some(Home::Saved) => (SAVED_ONES, Icon::Folder),
                    Some(Home::Tools) => (TOOLS, Icon::Tools),
                    // The card that waits, not saved, opens again from here.
                    None => {
                        if let Some(name) = &waiting_name {
                            let detail = Detail::Text(sight.say(LAST_CARD).into());
                            show(Row::new(Name(name.as_str()), open).icon(Icon::Card).detail(detail));
                        }
                        return;
                    }
                };
                show(Row::new(sight.say(words), open).icon(icon));
            };
            let content = list(area.home_rows(), selected, &row);
            to.view("home", &View::new(sight.say(Rfid::CARD.title), content));
        }
        Place::Found(selected) => {
            if let Some(hand) = area.hand.card() {
                show_found(hand, selected, to, language);
            }
        }
        Place::Ready => show_ready(Icon::Card, name, to, language),
        Place::More(selected) | Place::Edit(selected) => {
            let Some(hand) = area.hand.card() else { return };
            let (view, menu) = match place {
                Place::More(_) => ("more", Menu::Found),
                _ => ("edit", Menu::Saved),
            };
            Menus::of(hand, menu).show(view, name, selected, is_favorite, to, language);
        }
        Place::Doors(doors, selected) => doors.show(sight.menu(), selected, to, language),
        Place::Types(selected) => {
            let choose = Action::press(sight.say(CHOOSE));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(Kind(kind)) = Kind::ALL.get(at) else { return };
                let row = Row::new(kind.name(), choose);
                show(match kind.manufacturer().filter(|maker| *maker != kind.name()) {
                    Some(maker) => row.detail(Detail::Text(Name(maker).into())),
                    None => row,
                });
            };
            to.view("add.type", &View::new(sight.say(TYPE), list(Kind::ALL.len(), selected, &row)));
        }
        Place::RecordReady => {
            let content =
                Content::Invite(message(Picture::Icon(Icon::Card), sight.say(TO_BACK), sight.say(TEN_SECONDS)));
            let action = Some(Action::press(sight.say(RECORD)).commits());
            to.view("record.ready", &View { action, ..View::new(sight.say(RECORD), content) });
        }
        Place::Recording(selected) => {
            if let Some(recording) = area.hand.recording() {
                recording_menu(recording).show("recording", name, selected, is_favorite, to, language);
            }
        }
        // Those that have more on them are screens of their own.
        Place::Read
        | Place::Naming
        | Place::Details
        | Place::Locks
        | Place::CopyReady
        | Place::Numbers(_)
        | Place::UnlockReady
        | Place::Recordings(_) => {}
    }
}

fn show_locks(selected: usize, offered: Option<u32>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let title = sight.say(LOCK_WITH);
    if offered.is_none() {
        return to.view("lock", &View::new(title, Content::Loading(sight.say(LOADING))));
    }
    let known = Rfid::locks(offered, password_of(sight.options.password.as_str()));
    let next = Action::press(sight.say(NEXT));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match known.iter().flatten().nth(at) {
        Some((password, is_new)) => {
            let digits = Text::<8>::from_format(format_args!("{password:08X}"));
            let words = if *is_new { NEW } else { LAST };
            show(Row::new(Name(digits.as_str()), next).detail(Detail::Text(sight.say(words).into())));
        }
        None => show(Row::new(sight.say(TYPE_IT), next).icon(Icon::Pencil)),
    };
    to.view("lock", &View::new(title, list(known.iter().flatten().count() + 1, selected, &row)));
}

fn show_numbers(area: &Rfid, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let Some(draft) = area.draft else { return };
    let change = Action::press(sight.say(common::CHANGE));
    let count = crate::number_rows(&draft);
    let done = Action::press(sight.say(DONE));
    let done = if area.is_saved() { done.commits() } else { done };
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if at + 1 == count {
            return show(Row::of(done));
        }
        let mut numbers = numbers(&draft);
        if let Some(number) = numbers.nth(at) {
            let value = number.text();
            return show(Row::new(sight.say(number.words), change).detail(Detail::Text(Name(value.as_str()).into())));
        }
        if at + 2 + usize::from(wrong(&draft).is_some()) == count {
            let bytes = crate::card::hex(draft.data());
            return show(Row::new(sight.say(BYTES), change).detail(Detail::Text(Name(bytes.as_str()).into())));
        }
        let what = wrong(&draft).map_or("", |what| sight.say(what));
        show(Row::fact(sight.say(LOOKS_WRONG), what));
    };
    let name = area.hand.name();
    let title: Label<'_> = match area.is_saved() {
        true => Name(name.as_str()).into(),
        false => draft.protocol().name().into(),
    };
    let list = List { count, selected, row: &row, empty: None };
    // Done writes the file in the title.
    let content = if area.is_saved() { Content::Menu(list) } else { Content::List(list) };
    to.view("numbers", &View::new(title, content));
}

fn show_unlocked(unlocked: Unlocked, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let was;
    let (icon, heading, body, action) = match unlocked {
        Unlocked::Opened { password, is_empty } => {
            let body = if is_empty {
                sight.say(IS_EMPTY)
            } else {
                was = match sight.language() {
                    Language::English => Text::<24>::from_format(format_args!("It was {password:08X}")),
                    Language::Portuguese => Text::from_format(format_args!("Era {password:08X}")),
                };
                was.as_str()
            };
            (Icon::Check, NO_PASSWORD, body, COPY_TO_IT)
        }
        Unlocked::Already => (Icon::Check, NO_PASSWORD, sight.say(ALREADY_OPEN), COPY_TO_IT),
        Unlocked::NoneThere => (Icon::Eye, NO_CARD_THERE, sight.say(TO_BACK), common::TRY_AGAIN),
        Unlocked::Another => (Icon::Card, ANOTHER_CARD, sight.say(AS_IT_WAS), common::TRY_AGAIN),
        Unlocked::NoneOpened => (Icon::Lock, NONE_OPENED, sight.say(IF_YOU_KNOW), TYPE_IT),
    };
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
    let action = Some(Action::press(sight.say(action)));
    to.view("unlock.over", &View { action, ..View::new(sight.say(UNLOCK), content) });
}

fn show_recordings(recordings: &Recordings, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let title = sight.say(RECORDINGS);
    if recordings.window.count().is_none() && !recordings.is_stopped {
        return to.view("recordings", &View::new(title, Content::Loading(sight.say(LOADING))));
    }
    let open = Action::press(sight.say(common::OPEN));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at.checked_sub(1) {
        None => show(Row::new(sight.say(RECORD), open).icon(Icon::Plus)),
        Some(at) => match recordings.window.get(at) {
            Some(recording) => {
                show(Row::new(Name(crate::card::stem(recording.path.as_str())), open).icon(Icon::File));
            }
            None => show(Row::fact("…", "")),
        },
    };
    to.view("recordings", &View::new(title, list(recordings.rows(), recordings.selected, &row)));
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
