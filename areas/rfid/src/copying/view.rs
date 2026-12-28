// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Content, Detail, Hold, Icon, Line, Message, Name, Picture, Progress, Row, Text, View};
use oxiflipper_tags::{Tag, commands, it_is};
use oxiflipper_ui::{Both, Language, Shown, Sight, words::common};

use super::password_of;
use crate::{
    InHand, Options, Rfid, Unlocked,
    screen::Screen,
    view::{HOLD_STILL, LOADING, TO_BACK, list, message, show_any},
};

const NEXT: Both = Both("Next", "Próximo");
const TYPE_IT: Both = Both("Type it", "Digitar");
const PASSWORD: Both = Both("Password", "Senha");

const LOCK_WITH: Both = Both("Lock it with", "Travar com");
const CHOOSE: Both = Both("Choose", "Escolher");
const NEW: Both = Both("New password", "Senha nova");
const LAST: Both = Both("The last one", "A última");
const COPIERS_KNOW: Both = Both("Too common", "Muito comum");

const UNLOCK: Both = Both("Unlock a T5577", "Destravar T5577");
const MAY_LOSE: Both = Both("It may lose its number", "Pode perder o número");
const START: Both = Both("Start", "Começar");
const NO_CARD_THERE: Both = Both("No card there", "Nenhum cartão");
const TRY_ON_BACK: Both = Both("Hold it to the back and try again", "Encoste atrás e repita");
const ANOTHER_CARD: Both = Both("Another card", "É outro cartão");
const AS_IT_WAS: Both = Both("It was left as it is", "Ficou como estava");
const TRYING: Both = Both("Trying passwords", "Tentando senhas");
const UNLOCKED: Both = Both("Unlocked", "Destravado");
const HAS_NO_NUMBER: Both = Both("It has no number now", "Ficou sem número");
const HAD_NONE: Both = Both("It had no password", "Não tinha senha");
const NOTHING_CHANGED: Both = Both("Nothing was changed", "Nada mudou");
const NONE_OPENED: Both = Both("None opened it", "Nenhuma abriu");
const IF_YOU_KNOW: Both = Both("Type it if you know it", "Digite se souber");
const COPY_TO_IT: Both = Both("Copy to it", "Copiar nele");

/// Which blank has a place for this card. No other one can have a password.
fn takes(area: &Rfid, locks: bool) -> Both {
    let has = |has: fn(&InHand) -> bool| area.hand.card().is_some_and(has);
    let t5577 = locks || has(|hand| hand.card.t5577().is_some());
    match (t5577, !locks && has(|hand| hand.card.em4305().is_some())) {
        (true, true) => Both("T5577 or EM4305. It loses what it has", "T5577 ou EM4305. Ele perde o que tem"),
        (true, false) => Both("T5577 only. It loses what it has", "Só T5577. Ele perde o que tem"),
        (false, _) => Both("EM4305 only. It loses what it has", "Só EM4305. Ele perde o que tem"),
    }
}

pub(crate) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let name = area.hand.name();
    match &area.screen {
        Screen::Locks { selected, offered } => show_locks(*selected, *offered, to, sight),
        Screen::Password { keyboard, .. } => {
            let words = commands(language, NEXT, COPIERS_KNOW);
            to.view("password", &View::new(sight.say(PASSWORD), Content::Keyboard { keyboard, words }));
        }
        Screen::CopyReady { ready, .. } => {
            ready.show(InHand::SORT, takes(area, ready.locks), name.as_str(), to, language)
        }
        Screen::Copying { copying, .. } => copying.show(InHand::SORT, name.as_str(), to, language),
        Screen::UnlockReady { heard, .. } => {
            let named;
            let picture = if heard.is_some() { Picture::Icon(Icon::Lock) } else { Picture::Holding(Hold::Card) };
            let heading = match heard {
                Some(card) => {
                    named = it_is(InHand::SORT, card.protocol().name(), language);
                    named.as_str()
                }
                None => sight.say(TO_BACK),
            };
            let content = Content::Invite(message(picture, heading, sight.say(MAY_LOSE)));
            let action = Some(Action::press(sight.say(START)).commits());
            let more = Some(sight.say(PASSWORD));
            to.view("unlock.ready", &View { action, more, ..View::new(sight.say(UNLOCK), content) });
        }
        Screen::Unlocking { done, total, .. } => {
            let count: Line = match (total, language) {
                (0, _) => Line::of(sight.say(HOLD_STILL)),
                (_, Language::English) => Line::from_format(format_args!("{done} of {total}. Hold it still")),
                (_, Language::Portuguese) => Line::from_format(format_args!("{done} de {total}. Não tire")),
            };
            let percent = (u64::from(*done) * 100 / u64::from((*total).max(1))).min(100) as u8;
            let message = Message {
                progress: Some(Progress::Known(percent)),
                ..message(Picture::Emitting(Icon::Lock), sight.say(TRYING), count.as_str())
            };
            let back = Some(sight.say(common::STOP));
            to.view("unlock", &View { back, ..View::new(sight.say(UNLOCK), Content::Message(message)) });
        }
        Screen::Unlocked(unlocked) => show_unlocked(*unlocked, to, sight),
        _ => show_any(area, to, sight),
    }
}

fn show_locks(selected: usize, offered: Option<u32>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let title = sight.say(LOCK_WITH);
    if offered.is_none() {
        return to.view("lock", &View::new(title, Content::Loading(sight.say(LOADING))));
    }
    let known = Rfid::locks(offered, password_of(sight.options.password.as_str()));
    let choose = Action::press(sight.say(CHOOSE));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match known.iter().flatten().nth(at) {
        Some((password, is_new)) => {
            let digits = Text::<8>::from_format(format_args!("{password:08X}"));
            let words = if *is_new { NEW } else { LAST };
            show(Row::new(sight.say(words), choose).detail(Detail::Text(Name(digits.as_str()).into())));
        }
        None => show(Row::new(sight.say(TYPE_IT), choose).icon(Icon::Pencil)),
    };
    to.view("lock", &View::new(title, list(known.iter().flatten().count() + 1, selected, &row)));
}

fn show_unlocked(unlocked: Unlocked, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let was;
    let (icon, heading, body, action) = match unlocked {
        Unlocked::Opened { password, is_empty } => {
            let body = if is_empty {
                sight.say(HAS_NO_NUMBER)
            } else {
                was = match sight.language() {
                    Language::English => Text::<32>::from_format(format_args!("It was {password:08X}")),
                    Language::Portuguese => Text::from_format(format_args!("A senha era {password:08X}")),
                };
                was.as_str()
            };
            (Icon::Check, UNLOCKED, body, COPY_TO_IT)
        }
        Unlocked::Already => (Icon::Check, HAD_NONE, sight.say(NOTHING_CHANGED), COPY_TO_IT),
        Unlocked::NoneThere => (Icon::Eye, NO_CARD_THERE, sight.say(TRY_ON_BACK), common::TRY_AGAIN),
        Unlocked::Another => (Icon::Card, ANOTHER_CARD, sight.say(AS_IT_WAS), common::TRY_AGAIN),
        Unlocked::NoneOpened => (Icon::Lock, NONE_OPENED, sight.say(IF_YOU_KNOW), TYPE_IT),
    };
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
    let action = Some(Action::press(sight.say(action)));
    to.view("unlock.over", &View { action, ..View::new(sight.say(UNLOCK), content) });
}
