// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_design::{Action, Detail, Icon, Name, Row, View};
use oxiflipper_rfid::Demodulation;
use oxiflipper_tags::{self as tags, Menu, Menus, Reading, Tag, show_found, show_ways};
use oxiflipper_ui::{Area, Both, Shown, Sight, words::common};

use super::lists::{show_kinds, show_list};
use crate::{
    Draft, Home, InHand, Listen, Options, Rfid,
    screen::{Place, Screen},
    view::{list, show_any},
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

pub(super) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    match &area.screen {
        Screen::At(place) => show_place(area, *place, to, sight),
        Screen::Read { hearing } => {
            Reading { sort: InHand::SORT, hearing: *hearing, has_pins: false }.show(to, language)
        }
        Screen::Ways { selected } => {
            let ways = WAYS.map(|(words, listen)| tags::Way { words, is_used: listen == area.listen });
            show_ways(&ways, *selected, to, language);
        }
        Screen::Kinds { .. } => show_kinds(to, sight),
        _ => show_any(area, to, sight),
    }
}

fn show_place(area: &Rfid, place: Place, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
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
        Place::More(selected) => {
            let Some(hand) = area.hand.card() else { return };
            // It has no file, so it is no favorite.
            Menus::of(hand, Menu::Found).show("more", hand.name().as_str(), selected, false, to, language);
        }
        _ => show_list(place, to, sight),
    }
}
