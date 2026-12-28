// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{
    Action, Content, Detail, Dialing, Hold, Icon, Label, Line, List, Message, Name, Picture, Progress, Row, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::{commands, why};
use oxiflipper_ui::{Both, Choice, Language, Shown, Sight, Target, words::common};

use super::{number_rows, recording_menu};
use crate::{
    Kind, Options, Rfid,
    card::{BYTES, LOOKS_WRONG, bytes, numbers, stem, wrong},
    screen::{Place, Recordings, Screen},
    view::{DONE, HOLD_STILL, LOADING, SENDING, TO_BACK, TO_READER, WORKING, list, message, show_any},
};

const TYPE: Both = Both("Type", "Tipo");
const NEW: Both = Both("New", "Novo");
const CHOOSE: Both = Both("Choose", "Escolher");

const RECORDINGS: Both = Both("Recordings", "Gravações");
const RECORD: Both = Both("Record", "Gravar");
const TEN_SECONDS: Both = Both("It takes 10 seconds", "Leva 10 segundos");
const FIRST_OF_2: Both = Both("Part 1 of 2", "Parte 1 de 2");
const SECOND_OF_2: Both = Both("Part 2 of 2", "Parte 2 de 2");
const RECORDED: Both = Both("Recorded", "Gravado");
const NOT_RECORDED: Both = Both("Not recorded", "Não gravou");
const TOO_SLOW: Both = Both("The SD card is too slow", "O cartão SD é lento");
const WHICH_CARD: Both = Both("Which card?", "Qual cartão?");
const LOOKING: Both = Both("Looking", "Procurando");
const NOTHING_FOUND: Both = Both("Nothing found", "Nada encontrado");
const CAN_BE_SENT: Both = Both("It can still be sent", "Dá para enviar mesmo assim");
const SKIPS: Both = Both("It skips", "Está falhando");

pub(crate) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let name = area.hand.name();
    match &area.screen {
        Screen::At(place) => show_place(area, *place, name.as_str(), to, sight),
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
        Screen::Bytes { keyboard, of } => {
            let words = commands(language, DONE, LOOKS_WRONG);
            let number = of.and_then(|at| numbers(&area.draft?).nth(at));
            let (name, title) = number.map_or(("bytes", BYTES), |number| ("number", number.words));
            to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
        }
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
            let content =
                Content::Message(message(Picture::Holding(Hold::Reader), sight.say(heading), sight.say(body)));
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
            let action = Some(Action::press(sight.say(common::SEND)).sends().commits());
            to.view("no.card", &View { action, ..View::new(Name(name.as_str()), Content::Message(message)) });
        }
        Screen::Kinds { .. } => {
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(WORKING), ""));
            to.view("kinds", &View::new(sight.say(TYPE), content));
        }
        _ => show_any(area, to, sight),
    }
}

fn show_place(area: &Rfid, place: Place, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let is_favorite = area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
    match place {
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
            to.view("add.type", &View::new(sight.say(NEW), list(Kind::ALL.len(), selected, &row)));
        }
        Place::RecordReady => {
            let content =
                Content::Invite(message(Picture::Hold(Hold::Card), sight.say(TO_BACK), sight.say(TEN_SECONDS)));
            let action = Some(Action::press(sight.say(RECORD)).commits());
            to.view("record.ready", &View { action, ..View::new(sight.say(RECORD), content) });
        }
        Place::Recording(selected) => {
            if let Some(recording) = area.hand.recording() {
                recording_menu(recording).show("recording", name, selected, is_favorite, to, language);
            }
        }
        _ => {}
    }
}

fn show_numbers(area: &Rfid, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let Some(draft) = area.draft else { return };
    let change = Action::press(sight.say(common::CHANGE));
    let count = number_rows(&draft);
    let done = Action::press(sight.say(DONE));
    let done = if area.is_saved() { done.commits() } else { done };
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        if at + 1 == count {
            return show(Row::of(done));
        }
        let mut numbers = numbers(&draft);
        if let Some(number) = numbers.nth(at) {
            let value = number.shown();
            return show(Row::new(sight.say(number.words), change).detail(Detail::Text(Name(value.as_str()).into())));
        }
        if at + 2 + usize::from(wrong(&draft).is_some()) == count {
            let bytes = bytes(&draft);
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
                show(Row::new(Name(stem(recording.path.as_str())), open).icon(Icon::File));
            }
            None => show(Row::fact("…", "")),
        },
    };
    to.view("recordings", &View::new(title, list(recordings.rows(), recordings.selected, &row)));
}
