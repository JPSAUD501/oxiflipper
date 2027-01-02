// SPDX-License-Identifier: GPL-3.0-only

//! Where a favorite, a row of the menu and an arrow lead. Each area goes there in its own way.

use oxiflipper_design::{Line, Text};
use oxiflipper_shortcuts::{Action as Does, find, label};
use oxiflipper_ui::{
    Around, CardProblem, CardTrouble, Change, Language, NoOptions, Route, SdCard, Spot, Step, Target, Title, Wish,
};

use crate::{tabs::Tab, words::ON_THE_CARD};

pub const TURN_OFF_PAGE: &str = "settings.battery.off";

#[allow(clippy::large_enum_variant, reason = "there is one of it at a time, and no heap to put the path in")]
pub enum Leads {
    Tab(Tab),
    Clock,
    Passport,
    /// To another area, which may not open.
    Out(Route),
    /// Nothing opens: it was done at once, or the card is out.
    Done(Step),
    /// This device does not have it.
    Nowhere,
}

pub fn leads(target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Leads {
    let is_out = around.card() == Some(SdCard::Missing);
    Leads::Out(match target {
        Target::Action(name) => return act(name.as_str(), around),
        Target::Place(name) => match (Tab::find(name.as_str()), find(name.as_str())) {
            (Some(tab), _) => return Leads::Tab(tab),
            (None, Some(place)) if around.has(place.screen) => Route::to(place.screen),
            _ => return Leads::Nowhere,
        },
        _ if is_out => {
            return Leads::Done(trouble_with(target, CardProblem::Unusable.into(), around.settings().language));
        }
        Target::Thing(path) | Target::File(path) => Route::File(path.clone()),
        Target::Folder(path) => Route::Spot(Spot::new("files").about(path.clone())),
        Target::Mod(name) => Route::Spot(Spot::new("mods.open").about(Text::of(name.as_str()))),
    })
}

fn act(name: &str, around: &mut Around<'_, '_, NoOptions>) -> Leads {
    let wish = match Does::find(name) {
        None => return Leads::Nowhere,
        Some(Does::Clock) => return Leads::Clock,
        Some(Does::Dolphin) => return Leads::Passport,
        Some(Does::DarkDisplay) => {
            let display = &mut around.change_device().display;
            display.dark = !display.dark;
            return Leads::Done(Change::Moved.into());
        }
        Some(does @ (Does::ThisFlipper | Does::TurnOff | Does::DeleteAll)) => {
            return match page_of(does).filter(|page| around.has(page)) {
                Some(page) => Leads::Out(Route::to(page)),
                None => Leads::Nowhere,
            };
        }
        Some(Does::Shortcuts) => Wish::Panel,
        Some(Does::Lock) => Wish::Lock,
        Some(Does::LockKeys) => Wish::LockKeys,
        Some(Does::LockAndTurnOff) => Wish::LockAndTurnOff,
    };
    around.asks(wish);
    Leads::Done(Change::Stay.into())
}

/// The page that an action opens, which this device may not have.
pub const fn page_of(does: Does) -> Option<&'static str> {
    match does {
        Does::ThisFlipper => Some("settings.about"),
        Does::TurnOff => Some(TURN_OFF_PAGE),
        Does::DeleteAll => Some("settings.wipe"),
        Does::Shortcuts
        | Does::Lock
        | Does::LockKeys
        | Does::LockAndTurnOff
        | Does::Clock
        | Does::Dolphin
        | Does::DarkDisplay => None,
    }
}

/// What a held key does at once, because nothing asks after it.
pub fn held_wish(does: Does, has_page: bool) -> Option<Wish> {
    match does {
        Does::LockAndTurnOff => Some(Wish::LockAndTurnOff),
        Does::TurnOff if !has_page => Some(Wish::TurnOff),
        _ => None,
    }
}

/// The thing is there, and the card that has it is not. The person is where they were once it is back.
pub fn trouble_with(target: &Target, trouble: CardTrouble, language: Language) -> Step {
    let name = Line::of(label(target, language).text());
    Step::Card(trouble.titled(Title::Theirs(name)).saying(const { ON_THE_CARD.both() }))
}
