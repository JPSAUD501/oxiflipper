// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Content, Hold, Icon, Line, Message, Picture, Progress, Text, View};
use oxiflipper_tags::{Tag, it_is};
use oxiflipper_ui::{Both, Language, Shown, Sight, words::common};

use crate::{
    InHand, Options, Rfid, Unlocked,
    password::{self, PASSWORD},
    screen::Screen,
    view::{HOLD_STILL, TO_BACK, message, show_any},
};

const TYPE_IT: Both = Both("Type it", "Digitar");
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

pub(super) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    match &area.screen {
        Screen::Password { keyboard, .. } => password::show(keyboard, to, sight),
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
