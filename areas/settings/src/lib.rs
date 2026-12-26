// SPDX-License-Identifier: GPL-3.0-only

//! How the device works, and what it is. What only one area needs is a setting of that area.

#![no_std]
#![forbid(unsafe_code)]

mod unkept;

use oxiflipper_design::{Action, Content, Detail, Icon, Key, List, Message, Picture, Row, Touch, View, step};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, Change, Entry, Language, NoOptions, NoWork, Shown, Sight, Spot, Step, To,
    words::{self, LANGUAGE, common},
};

pub use unkept::UNKEPT;

const SETTINGS: Both = Both("Settings", "Ajustes");
const ABOUT: Both = Both("About", "Sobre");
const ABOUT_BODY: Both = Both("Unofficial and free, under GPL 3.0", "Não oficial e livre, sob GPL 3.0");
const VERSION: &str = concat!("Version ", env!("CARGO_PKG_VERSION"));
const VERSION_IN_PORTUGUESE: &str = concat!("Versão ", env!("CARGO_PKG_VERSION"));

pub struct Settings(Screen);

#[derive(Clone, Copy)]
enum Screen {
    Rows { selected: Setting },
    Language { selected: Language },
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    Language,
    Grip,
    About,
}

impl Setting {
    const ALL: [Self; 3] = [Self::Language, Self::Grip, Self::About];
}

impl Area for Settings {
    const CARD: Card = Card {
        name: "settings",
        title: SETTINGS,
        icon: Icon::Settings,
        is_in_menu: true,
        entries: &[Entry { name: "language", words: LANGUAGE }, Entry { name: "about", words: ABOUT }],
        files: &[],
        operations: &[],
        guests: &[&UNKEPT],
    };
    type Options = NoOptions;
    type Work = NoWork;
    type Found = NoWork;
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        Some(Self(match to {
            To::Screen(At { entry: "", row, .. }) => Screen::Rows {
                selected: row.and_then(|row| Setting::ALL.get(row).copied()).unwrap_or(Setting::Language),
            },
            To::Screen(At { entry: "language", .. }) => Screen::Language { selected: around.settings().language },
            To::Screen(At { entry: "about", .. }) => Screen::About,
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(_) => return None,
        }))
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match self.0 {
            Screen::Rows { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let open = |words| Row::new(sight.say(words), Action::press(sight.say(common::OPEN)));
                    show(match Setting::ALL[at] {
                        Setting::Language => open(LANGUAGE).detail(Detail::More),
                        Setting::Grip => {
                            let now = sight.say(words::turn(sight.settings.turn));
                            Row::new(sight.say(words::GRIP), Action::press(sight.say(common::CHANGE)))
                                .detail(Detail::Choice(now.into()))
                        }
                        Setting::About => open(ABOUT).detail(Detail::More),
                    });
                };
                let selected = place(&Setting::ALL, selected);
                let list = List { count: Setting::ALL.len(), selected, row: &row, empty: None };
                to.view("", &View::new(sight.say(SETTINGS), Content::List(list)));
            }
            Screen::Language { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let language = Language::ALL[at];
                    let row = Row::new(language.name(), Action::press(sight.say(common::USE)));
                    show(row.detail(Detail::Chosen(language == sight.language())));
                };
                let selected = place(&Language::ALL, selected);
                let list = List { count: Language::ALL.len(), selected, row: &row, empty: None };
                to.view("language", &View::new(sight.say(LANGUAGE), Content::List(list)));
            }
            Screen::About => {
                let heading = sight.say(Both(VERSION, VERSION_IN_PORTUGUESE));
                let message =
                    Message { picture: Picture::Dolphin, heading, body: sight.say(ABOUT_BODY), progress: None };
                to.view("about", &View::new(sight.say(ABOUT), Content::Message(message)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        self.0 = match self.0 {
            Screen::Rows { selected: Setting::Language } if is_ok => {
                Screen::Language { selected: around.settings().language }
            }
            Screen::Rows { selected: Setting::About } if is_ok => Screen::About,
            Screen::Rows { selected: Setting::Grip } if is_ok => {
                around.change_device().turn_with(Key::Ok);
                return Change::Moved.into();
            }
            Screen::Rows { .. } if is_back => return Step::Leave,
            Screen::Rows { selected } => {
                // Only as the key goes down. One that stays down would turn the picture round and round.
                if let (Setting::Grip, Touch::Press(key @ (Key::Left | Key::Right))) = (selected, touch) {
                    around.change_device().turn_with(key);
                } else {
                    self.0 = Screen::Rows { selected: step_in(&Setting::ALL, selected, touch) };
                }
                return Change::Moved.into();
            }
            Screen::Language { selected } if is_ok => {
                around.change_device().language = selected;
                self.0 = Screen::Rows { selected: Setting::Language };
                return Change::Returned.into();
            }
            Screen::Language { .. } | Screen::About if is_back => {
                let is_about = matches!(self.0, Screen::About);
                self.0 = Screen::Rows { selected: if is_about { Setting::About } else { Setting::Language } };
                return Change::Returned.into();
            }
            Screen::Language { selected } => {
                self.0 = Screen::Language { selected: step_in(&Language::ALL, selected, touch) };
                return Change::Moved.into();
            }
            Screen::About => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn fold(&self) -> Option<Spot> {
        Some(match self.0 {
            Screen::Rows { selected } => Spot::new("settings").on_row(place(&Setting::ALL, selected)),
            Screen::Language { .. } => Spot::new("settings.language"),
            Screen::About => Spot::new("settings.about"),
        })
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        give("", Self(Screen::Rows { selected: Setting::Language }));
        give("", Self(Screen::Language { selected: Language::English }));
        give("", Self(Screen::About));
    }
}

fn place<T: PartialEq>(all: &[T], one: T) -> usize {
    all.iter().position(|other| *other == one).unwrap_or(0)
}

fn step_in<T: Copy + PartialEq>(all: &[T], from: T, touch: Touch) -> T {
    all[step(place(all, from), all.len(), touch)]
}
