// SPDX-License-Identifier: GPL-3.0-only

//! The first screen of the device, and the menu. Until there are favorites to open on, it is the name of the firmware and
//! the way to the areas.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Action, Content, Detail, Icon, Key, List, Message, Picture, Row, Touch, View, step, within};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, Change, Entry, NoOptions, NoWork, Route, Shown, Sight, Step, To, words::common,
};

const TAGLINE: Both = Both("Just starting", "Só começando");
const MENU: Both = Both("Menu", "Menu");

#[derive(Default)]
pub struct Home(Screen);

#[derive(Clone, Copy, Default)]
enum Screen {
    #[default]
    Dolphin,
    Menu {
        selected: usize,
    },
}

impl Area for Home {
    const CARD: Card = Card {
        name: "home",
        title: Both("Home", "Início"),
        icon: Icon::House,
        is_in_menu: false,
        entries: &[Entry { name: "menu", words: MENU }],
        files: &[],
        operations: &[],
        guests: &[],
    };
    type Options = NoOptions;
    type Work = NoWork;
    type Found = NoWork;
    type Held = ();

    fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        match to {
            To::Screen(At { entry: "", .. }) => Some(Self::default()),
            To::Screen(At { entry: "menu", row, .. }) => Some(Self(Screen::Menu { selected: row.unwrap_or(0) })),
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(_) => None,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match self.0 {
            Screen::Dolphin => {
                let body = sight.say(TAGLINE);
                let message = Message { picture: Picture::Dolphin, heading: "Oxiflipper", body, progress: None };
                let action = Some(Action::press(sight.say(MENU)));
                to.view("dolphin", &View { action, ..View::new("", Content::Message(message)) });
            }
            Screen::Menu { selected } => {
                let open = Action::press(sight.say(common::OPEN));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if let Some(card) = sight.menu().nth(at) {
                        show(Row::new(sight.say(card.title), open).icon(card.icon).detail(Detail::More));
                    }
                };
                let list = List { count: sight.menu().count(), selected, row: &row, empty: None };
                to.view("menu", &View::new(sight.say(MENU), Content::List(list)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let count = around.menu().count();
        match self.0 {
            Screen::Dolphin if is_ok => {
                self.0 = Screen::Menu { selected: 0 };
                Change::Opened.into()
            }
            Screen::Dolphin => Change::Stay.into(),
            Screen::Menu { selected } if is_ok => {
                let card = around.menu().nth(within(selected, count));
                card.map_or(Change::Stay.into(), |card| Step::Go(Route::to(card.name)))
            }
            Screen::Menu { .. } if touch == Touch::Press(Key::Back) => {
                self.0 = Screen::Dolphin;
                Change::Returned.into()
            }
            Screen::Menu { selected } => {
                self.0 = Screen::Menu { selected: step(selected, count, touch) };
                Change::Moved.into()
            }
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        give("", Self::default());
        give("", Self(Screen::Menu { selected: 0 }));
    }
}
