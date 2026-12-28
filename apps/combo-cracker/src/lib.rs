// SPDX-License-Identifier: GPL-3.0-only

//! Works out the combination of a padlock from what its dial does while the shackle is pulled. On most locks three
//! things that the person feels leave sixteen codes, and one more leaves eight.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
mod words;

pub mod lock;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Page, Picture, Row, Scroll, Touch, View, step,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

use lock::{Code, Dial, HALVES, Lock, NUMBERS};
use words::WORDS;

pub struct ComboCracker {
    lock: Lock,
    dial: Dial,
    screen: Screen,
}

enum Screen {
    Felt {
        selected: usize,
    },
    HowTo(Scroll),
    /// The person finds out which of the third numbers it is.
    Thirds {
        selected: usize,
    },
    Codes {
        /// None is that nobody knows which it is.
        third: Option<u8>,
        selected: usize,
    },
    /// How to dial one of them.
    Dialing {
        third: Option<u8>,
        selected: usize,
        code: Code,
        scroll: Scroll,
    },
    NoneOpened {
        third: Option<u8>,
    },
    /// No code goes with what was felt.
    NoCode,
}

/// The rows of the first screen, in order.
#[derive(Clone, Copy)]
enum Felt {
    Groove(usize),
    Resistance,
    Dial,
    HowTo,
    Find,
}

const FELT: [Felt; 6] = [Felt::Groove(0), Felt::Groove(1), Felt::Resistance, Felt::Dial, Felt::HowTo, Felt::Find];
const RESISTANCE: usize = 2;
const FIND: usize = 5;

/// The number that a key leads to. An arrow stops at the ends of the dial, as in Momentum, and OK goes round.
fn turn(number: u8, count: u8, touch: Touch) -> u8 {
    match touch {
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => number.saturating_sub(1),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => (number + 1).min(count - 1),
        _ => (number + 1) % count,
    }
}

impl ComboCracker {
    fn code(&self, [first, second, third]: Code, language: Language) -> Line {
        let [first, second, third] = [first, second, third].map(|number| self.dial.number(number));
        language.number(format_args!("{} - {} - {}", first.as_str(), second.as_str(), third.as_str()))
    }

    fn touch_felt(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right) | Touch::Repeat(Key::Left | Key::Right));
        match FELT.get(selected) {
            Some(Felt::Groove(at)) if is_ok || is_sideways => {
                self.lock.grooves[*at] = turn(self.lock.grooves[*at], NUMBERS, touch);
            }
            Some(Felt::Resistance) if is_ok || is_sideways => {
                self.lock.resistance = turn(self.lock.resistance, HALVES, touch);
            }
            Some(Felt::Dial) if is_ok || is_sideways => {
                self.dial = if self.dial == Dial::Numbers { Dial::Letters } else { Dial::Numbers };
            }
            Some(Felt::HowTo) if is_ok => {
                self.screen = Screen::HowTo(Scroll::default());
                return Change::Opened;
            }
            Some(Felt::Find) if is_ok => {
                let has_code = self.lock.thirds().next().is_some();
                self.screen = if has_code { Screen::Thirds { selected: 0 } } else { Screen::NoCode };
                return Change::Opened;
            }
            _ => self.screen = Screen::Felt { selected: step(selected, FELT.len(), touch) },
        }
        Change::Moved
    }

    fn show_felt(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let set = |name, value: &Line, show: &mut dyn FnMut(Row<'_>)| {
                let row = Row::new(name, Action::press(words.change));
                show(row.detail(Detail::Choice(language.number(value.as_str()).as_str().into())));
            };
            match FELT[at] {
                Felt::Groove(at) => set(words.grooves[at], &self.dial.number(self.lock.grooves[at]), show),
                Felt::Resistance => set(words.resistance, &self.dial.half(self.lock.resistance), show),
                Felt::Dial => {
                    let row = Row::new(words.dial, Action::press(words.change));
                    show(row.detail(Detail::Choice(words.dials[self.dial as usize].into())));
                }
                Felt::HowTo => show(Row::new(words.help, Action::press(words.read)).icon(Icon::Info)),
                Felt::Find => show(Row::of(Action::press(words.find)).icon(Icon::Lock)),
            }
        };
        let list = List { count: FELT.len(), selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_thirds(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let third = self.lock.thirds().nth(at).map(|third| language.number(self.dial.number(third).as_str()));
            let name = third.as_ref().map_or(words.cannot_tell, Line::as_str);
            show(Row::new(name, Action::press(words.choose)));
        };
        let list = List { count: self.lock.thirds().count() + 1, selected, row: &row, empty: None };
        show(&View::new(words.which_third, Content::List(list)));
    }

    fn show_codes(&self, third: Option<u8>, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let count = self.lock.codes(third).count();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.lock.codes(third).nth(at) {
            Some(code) => show(Row::new(self.code(code, language).as_str(), Action::press(words.dial_it))),
            None => show(Row::new(words.none_opened, Action::press(words.see))),
        };
        let title = Line::from_format(format_args!("{count} {}", words.codes));
        let list = List { count: count + 1, selected, row: &row, empty: None };
        show(&View::new(title.as_str(), Content::List(list)));
    }
}

impl App for ComboCracker {
    const ABOUT: About = About {
        id: "combo_cracker",
        name: Both { english: "Combo Cracker", portuguese: "Abrir cadeado" },
        purpose: Both {
            english: "Finds the combination of a padlock by feel",
            portuguese: "Acha o segredo de um cadeado pelo tato",
        },
        group: Group::Tools,
        folder: "combo_cracker",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/combo_cracker",
            authors: "CharlesTheGreat77, TAxelAnderson, henrygab",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "a dial with letters", card: Card::Out, steps: &[DOWN, DOWN, DOWN, OK] },
        Scene { name: "how to do it", card: Card::Out, steps: &[UP, UP, OK] },
        Scene { name: "the two third numbers", card: Card::Out, steps: &[UP, OK] },
        Scene { name: "the codes", card: Card::Out, steps: &[UP, OK, OK] },
        Scene { name: "how to dial one", card: Card::Out, steps: &[UP, OK, OK, DOWN, OK] },
        Scene { name: "the codes of both third numbers", card: Card::Out, steps: &[UP, OK, UP, OK] },
        Scene { name: "none of them opened it", card: Card::Out, steps: &[UP, OK, OK, UP, OK] },
        Scene { name: "grooves with four third numbers", card: Card::Out, steps: &[DOWN, OK, UP, UP, OK] },
        Scene { name: "grooves without a code", card: Card::Out, steps: &[RIGHT, UP, OK] },
        Scene {
            name: "a code with letters",
            card: Card::Out,
            steps: &[DOWN, DOWN, DOWN, OK, DOWN, DOWN, OK, OK, DOWN, OK],
        },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self {
            // Where Momentum's app begins as well.
            lock: Lock { grooves: [1, 8], resistance: 40 },
            dial: Dial::Numbers,
            screen: Screen::Felt { selected: 0 },
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut tell = |heading, body| {
            let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
            let action = Some(Action::press(words.change));
            show(&View { action, ..View::new(words.title, Content::Message(message)) });
        };
        match &self.screen {
            Screen::Felt { selected } => self.show_felt(*selected, language, show),
            Screen::HowTo(scroll) => {
                show(&View::new(words.help, Content::Page(Page::new(words.how_to, scroll))));
            }
            Screen::Thirds { selected } => self.show_thirds(*selected, language, show),
            Screen::Codes { third, selected } => self.show_codes(*third, *selected, language, show),
            Screen::Dialing { code, scroll, .. } => {
                let [first, second, third] = code.map(|number| language.number(self.dial.number(number).as_str()));
                let [to_first, to_second, to_third, end] = words.steps;
                let text = Line::from_format(format_args!(
                    "{to_first}{}{to_second}{}{to_third}{}{end}",
                    first.as_str(),
                    second.as_str(),
                    third.as_str()
                ));
                let page = Page::new(text.as_str(), scroll);
                show(&View::new(self.code(*code, language).as_str(), Content::Page(page)));
            }
            Screen::NoneOpened { .. } => tell(words.measure_again, words.measure_again_body),
            Screen::NoCode => tell(words.no_code, words.no_code_body),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Felt { selected } => {
                let selected = *selected;
                self.touch_felt(selected, touch, is_ok)
            }
            Screen::HowTo(scroll) | Screen::Dialing { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Thirds { selected } if is_ok => {
                self.screen = Screen::Codes { third: self.lock.thirds().nth(*selected), selected: 0 };
                Change::Opened
            }
            Screen::Thirds { selected } => {
                *selected = step(*selected, self.lock.thirds().count() + 1, touch);
                Change::Moved
            }
            Screen::Codes { third, selected } if is_ok => {
                let (third, selected) = (*third, *selected);
                self.screen = match self.lock.codes(third).nth(selected) {
                    Some(code) => Screen::Dialing { third, selected, code, scroll: Scroll::default() },
                    None => Screen::NoneOpened { third },
                };
                Change::Opened
            }
            Screen::Codes { third, selected } => {
                *selected = step(*selected, self.lock.codes(*third).count() + 1, touch);
                Change::Moved
            }
            Screen::NoneOpened { .. } if is_ok => {
                self.screen = Screen::Felt { selected: RESISTANCE };
                Change::Returned
            }
            Screen::NoCode if is_ok => {
                self.screen = Screen::Felt { selected: 0 };
                Change::Returned
            }
            Screen::NoneOpened { .. } | Screen::NoCode => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Felt { .. } => return None,
            Screen::HowTo(_) => Screen::Felt { selected: FIND - 1 },
            Screen::Thirds { .. } | Screen::NoCode => Screen::Felt { selected: FIND },
            Screen::Codes { third, .. } => {
                let at = self.lock.thirds().position(|one| Some(one) == third);
                Screen::Thirds { selected: at.unwrap_or_else(|| self.lock.thirds().count()) }
            }
            Screen::Dialing { third, selected, .. } => Screen::Codes { third, selected },
            Screen::NoneOpened { third } => Screen::Codes { third, selected: self.lock.codes(third).count() },
        };
        Some(Change::Returned)
    }

    /// Both hands are on the lock, and there is always something here to look at.
    fn keeps_light(&self) -> bool {
        true
    }
}

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const OK: Step = Step::Press(Key::Ok);
