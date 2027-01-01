// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Content, Hold, Icon, Message, Name, Picture, Progress, Row, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::why;
use oxiflipper_ui::{Both, Shown, Sight, Target, words::common};

use super::recording_menu;
use crate::{
    Options, Rfid,
    card::stem,
    screen::{Place, Recordings, Screen},
    view::{HOLD_STILL, LOADING, SENDING, TO_BACK, TO_READER, list, message, show_any},
};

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
    let name = area.hand.name();
    match &area.screen {
        Screen::At(Place::RecordReady) => {
            let content =
                Content::Invite(message(Picture::Hold(Hold::Card), sight.say(TO_BACK), sight.say(TEN_SECONDS)));
            let action = Some(Action::press(sight.say(RECORD)).commits());
            to.view("record.ready", &View { action, ..View::new(sight.say(RECORD), content) });
        }
        Screen::At(Place::Recording(selected)) => {
            let is_favorite =
                area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
            if let Some(recording) = area.hand.recording() {
                recording_menu(recording).show(
                    "recording",
                    name.as_str(),
                    *selected,
                    is_favorite,
                    to,
                    sight.language(),
                );
            }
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
        _ => show_any(area, to, sight),
    }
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
