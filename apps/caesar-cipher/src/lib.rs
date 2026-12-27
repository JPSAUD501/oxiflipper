// SPDX-License-Identifier: GPL-3.0-only

//! Shows a text with each of the 25 shifts of the Caesar cipher. One of them turns a text back that somebody else has
//! shifted.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
mod words;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Row, Scroll, Text, Touch, View, leap,
    step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With,
};

use words::WORDS;

pub const LETTERS: u8 = 26;
/// Zero would be the text itself.
const SHIFTS: usize = LETTERS as usize - 1;

pub struct CaesarCipher {
    /// As it was typed. Nothing was while it is empty.
    text: Line,
    screen: Screen,
}

enum Screen {
    /// The text, and then what to do with it.
    Home {
        selected: usize,
    },
    Shifts {
        selected: usize,
    },
    Whole {
        /// Its place in the list, which begins with a shift of one.
        selected: usize,
        scroll: Scroll,
    },
}

/// The text in capitals, with each letter this many places further on, and round from Z to A. What is no letter stays.
pub fn shift(text: &str, by: u8) -> Line {
    let mut shifted = Line::default();
    for letter in text.chars() {
        let letter = match plain(letter) {
            letter @ 'A'..='Z' => char::from(b'A' + (letter as u8 - b'A' + by % LETTERS) % LETTERS),
            letter => letter,
        };
        // It is never longer than the text.
        shifted.push(letter);
    }
    shifted
}

/// The letter of the alphabet that this one is, without its accent.
const fn plain(letter: char) -> char {
    match letter {
        'ã' | 'á' | 'â' | 'à' | 'ä' | 'Ã' | 'Á' | 'Â' | 'À' | 'Ä' => 'A',
        'ç' | 'Ç' => 'C',
        'é' | 'ê' | 'è' | 'ë' | 'É' | 'Ê' | 'È' | 'Ë' => 'E',
        'í' | 'î' | 'ì' | 'ï' | 'Í' | 'Î' | 'Ì' | 'Ï' => 'I',
        'ñ' | 'Ñ' => 'N',
        'õ' | 'ó' | 'ô' | 'ò' | 'ö' | 'Õ' | 'Ó' | 'Ô' | 'Ò' | 'Ö' => 'O',
        'ú' | 'ü' | 'ù' | 'û' | 'Ú' | 'Ü' | 'Ù' | 'Û' => 'U',
        letter => letter.to_ascii_uppercase(),
    }
}

/// A row of the list has the shift of the place after it.
const fn shift_of(selected: usize) -> u8 {
    selected as u8 + 1
}

impl CaesarCipher {
    fn ask(&self, language: Language) -> Change {
        Change::Ask(Ask::Text { title: WORDS.of(language).text, longest: Ask::LONGEST, text: self.text.clone() })
    }
}

impl App for CaesarCipher {
    const ABOUT: About = About {
        id: "caesar_cipher",
        name: Both { english: "Caesar Cipher", portuguese: "Cifra de César" },
        purpose: Both {
            english: "Shows a text with each shift of the alphabet",
            portuguese: "Mostra um texto com cada avanço do alfabeto",
        },
        group: Group::Tools,
        folder: "caesar_cipher",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/caesarcipher",
            authors: "panki27",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "the shifts of a text", card: Card::In(&[]), steps: SHORT },
        Scene {
            name: "the one that turns it back",
            card: Card::In(&[]),
            steps: &[
                Step::Press(Key::Ok),
                Step::Type("WKH NHB LV XQGHU WKH PDW"),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a short text with accents",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Type("Não é amanhã"), Step::Press(Key::Ok)],
        },
        Scene { name: "back from the shifts", card: Card::In(&[]), steps: BACK },
        Scene {
            name: "one of them",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Type(LONGEST), Step::Press(Key::Right), Step::Press(Key::Ok)],
        },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { text: Line::default(), screen: Screen::Home { selected: 0 } }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let text = self.text.as_str();
        match &self.screen {
            Screen::Home { .. } if text.is_empty() => {
                let picture = Picture::Icon(Icon::Keyboard);
                let message =
                    Message { picture, heading: words.type_a_text, body: words.type_a_text_body, progress: None };
                let action = Some(Action::press(words.write));
                show(&View { action, ..View::new(words.title, Content::Message(message)) });
            }
            Screen::Home { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match at {
                        0 => Row::new(words.text, Action::press(words.write)).detail(Detail::Text(Name(text).into())),
                        _ => Row::new(words.shifts, Action::press(words.see)).detail(Detail::More),
                    });
                };
                let list = List { count: 2, selected: *selected, row: &row, empty: None };
                show(&View::new(words.title, Content::List(list)));
            }
            Screen::Shifts { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let by = Line::from_format(format_args!("{}", shift_of(at)));
                    let text = shift(text, shift_of(at));
                    let row = Row::new(Name(text.as_str()), Action::press(words.read));
                    show(row.detail(Detail::Text(by.as_str().into())));
                };
                let list = List { count: SHIFTS, selected: *selected, row: &row, empty: None };
                show(&View::new(words.shifts, Content::List(list)));
            }
            Screen::Whole { selected, scroll } => {
                let by = shift_of(*selected);
                let title = Line::from_format(format_args!("{} {by}", words.shift));
                let [before, after] = words.way_back;
                let text = shift(text, by);
                let end = format_args!("{before}{}{after}", LETTERS - by);
                let text = Text::<{ 2 * Ask::LONGEST }>::from_format(format_args!("{}\n\n{end}", text.as_str()));
                show(&View::new(title.as_str(), Content::Page(Page::new(text.as_str(), scroll))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_empty = self.text.as_str().is_empty();
        match &mut self.screen {
            Screen::Home { selected } if is_ok && (is_empty || *selected == 0) => return self.ask(with.language),
            Screen::Home { .. } if is_ok => {
                self.screen = Screen::Shifts { selected: 0 };
                return Change::Opened;
            }
            Screen::Home { .. } if is_empty => return Change::Stay,
            Screen::Home { selected } => *selected = step(*selected, 2, touch),
            Screen::Shifts { selected } if is_ok => {
                self.screen = Screen::Whole { selected: *selected, scroll: Scroll::default() };
                return Change::Opened;
            }
            Screen::Shifts { selected } => *selected = leap(*selected, SHIFTS, touch),
            Screen::Whole { scroll, .. } => {
                scroll.touch(touch);
                return Change::Stay;
            }
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Home { .. } => return None,
            Screen::Shifts { .. } => Screen::Home { selected: 0 },
            Screen::Whole { selected, .. } => Screen::Shifts { selected },
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        let Answer::Text(text) = answer else { return Change::Returned };
        self.text = Line::from_format(format_args!("{text}"));
        self.screen = Screen::Shifts { selected: 0 };
        Change::Opened
    }
}

/// 255 letters, as many as the keyboard lets a text have.
const LONGEST: &str = "The gate in front of the house opens at seven, and the dog is in the garden until then. The key of \
    the shed hangs behind the door of the kitchen. If it rains, please close the two windows upstairs. A neighbor \
    has another key, and she is at home most days.";
const SHORT: &[Step] = &[Step::Press(Key::Ok), Step::Type("At noon")];
const BACK: &[Step] = &[Step::Press(Key::Ok), Step::Type("Meet me at 7"), Step::Press(Key::Back)];
