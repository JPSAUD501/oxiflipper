// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of this part looks like.

use oxiflipper_tags::{Menu, Menus, Tag, show_ready, show_use};
use oxiflipper_ui::{Shown, Sight, Target};

use crate::{
    InHand, Options, Rfid, folder_of,
    screen::{Place, Screen},
    view::show_any,
};

pub(super) fn show(area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    let name = area.hand.name();
    match &area.screen {
        Screen::At(Place::Ready) => show_ready(InHand::SORT, name.as_str(), to, language),
        Screen::At(Place::Edit(selected)) => {
            let Some(hand) = area.hand.card() else { return };
            let is_favorite =
                area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
            Menus::of(hand, Menu::Saved).show("edit", name.as_str(), *selected, is_favorite, to, language);
        }
        Screen::Use { reader, .. } => show_use(InHand::SORT, *reader, name.as_str(), to, language),
        Screen::Details { scroll, .. } => {
            if let Some(hand) = area.hand.card() {
                hand.facts(language).show(name.as_str(), folder_of(hand), scroll, to, language);
            }
        }
        _ => show_any(area, to, sight),
    }
}
