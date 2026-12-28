// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Content, Detail, Icon, Name, Row, Text, View};
use oxiflipper_tags::Tag;
use oxiflipper_ui::{Both, Shown, Sight};

use crate::{
    InHand, Options, Rfid,
    password::{self, password_of},
    screen::Screen,
    view::{LOADING, list, show_any},
};

const TYPE_IT: Both = Both("Type it", "Digitar");

const LOCK_WITH: Both = Both("Lock it with", "Travar com");
const CHOOSE: Both = Both("Choose", "Escolher");
const NEW: Both = Both("New password", "Senha nova");
const LAST: Both = Both("The last one", "A última");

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
        Screen::Password { keyboard, .. } => password::show(keyboard, to, sight),
        Screen::CopyReady { ready, .. } => {
            ready.show(InHand::SORT, takes(area, ready.locks), name.as_str(), to, language)
        }
        Screen::Copying { copying, .. } => copying.show(InHand::SORT, name.as_str(), to, language),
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
