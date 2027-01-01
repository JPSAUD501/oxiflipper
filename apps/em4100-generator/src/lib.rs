// SPDX-License-Identifier: GPL-3.0-only

//! Makes a list of codes that begin like an EM4100 card, for the RFID Fuzzer.

#![no_std]
#![forbid(unsafe_code)]

mod file;
mod icon;
mod words;

pub mod codes;

use oxiflipper_design::{
    Action, Content, Icon, Key, Line, Message, Name, Picture, Question, Signal, Touch, View, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Fault, Group, Language, License, Origin, Scene};
use oxiflipper_kit::{Right, Rights, Step, Trouble, With, name_of};

use file::{ENDS, Place};
use words::{WORDS, Words};

pub struct Em4100Generator {
    screen: Screen,
    /// The file that was chosen last, so that the list opens on it.
    last: Option<Line>,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap")]
enum Screen {
    Home,
    /// A list from before is there. The answers are those of [`answers`].
    IsThere {
        start: [u8; 2],
        selected: usize,
    },
    Saved {
        file: Line,
    },
    OtherType,
    Problem(Fault),
}

fn answers(words: &Words) -> [Action<'_>; 2] {
    [Action::press(words.keep), Action::press(words.replace)]
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl Em4100Generator {
    fn load(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        self.last = Some(file.clone());
        match file::read(with.files, file.as_str()) {
            Ok(Some(start)) => return self.save(start, Place::Usual, with),
            Ok(None) => self.screen = Screen::OtherType,
            Err(fault) => self.screen = Screen::Problem(fault),
        }
        Change::Opened
    }

    fn save(&mut self, start: [u8; 2], place: Place, with: &mut With<'_>) -> Change {
        self.screen = match file::save(with.files, start, place) {
            Ok(file) => {
                self.screen = Screen::Saved { file };
                return Change::Says(Signal::Done);
            }
            Err(Trouble::Taken) => Screen::IsThere { start, selected: 0 },
            Err(trouble) => Screen::Problem(Fault::Card(trouble)),
        };
        Change::Opened
    }
}

impl App for Em4100Generator {
    const ABOUT: About = About {
        id: "em4100_generator",
        name: Both { english: "EM4100 Generator", portuguese: "Gerador EM4100" },
        purpose: Both {
            english: "Makes a list of codes that begin like a card",
            portuguese: "Cria uma lista de códigos que começam como um cartão",
        },
        group: Group::Rfid,
        folder: "em4100_generator",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/em4100_generator",
            authors: "Milk-Cool",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const RIGHTS: Rights = Rights::NONE.with(Right::Write);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: CARDS, steps: &[] },
        Scene { name: "the cards", card: CARDS, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "the list is saved", card: CARDS, steps: OPEN },
        Scene {
            name: "there is a list from before",
            card: CARDS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "both are kept",
            card: CARDS,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a card of another type",
            card: CARDS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "a file that is no card", card: Card::In(&[("/ext/lfrfid/Notes.rfid", "Hello\n")]), steps: OPEN },
        Scene { name: "no cards", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no SD card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self { screen: Screen::Home, last: None, has_no_home: file.is_some() };
        if let Some(file) = file {
            app.load(&Line::from_format(format_args!("{file}")), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut tell = |message: Message<'_>, action: &str| {
            let action = (!self.has_no_home).then_some(Action::press(action));
            show(&View { action, ..View::new(words.title, Content::Message(message)) });
        };
        match &self.screen {
            Screen::Home => tell(message(Icon::Card, words.heading, words.body), words.choose),
            Screen::IsThere { selected, .. } => {
                let thing = Name(file::LIST);
                let answers = answers(words);
                let question =
                    Question { icon: Icon::Card, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.is_there, Content::Question(question)));
            }
            Screen::Saved { file } => {
                let [before, after] = words.saved_body;
                let name = name_of(file.as_str(), "");
                let body = Line::from_format(format_args!("{before}{name}{after}"));
                tell(message(Icon::Check, words.saved, body.as_str()), words.another);
            }
            Screen::OtherType => {
                tell(message(Icon::Warning, words.other_type, words.other_type_body), words.choose);
            }
            Screen::Problem(fault) => tell(fault.message(language), words.choose),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match &mut self.screen {
            Screen::IsThere { start, selected } if is_ok => {
                let place = if *selected == 0 { Place::Beside } else { Place::Replace };
                let start = *start;
                self.save(start, place, with)
            }
            Screen::IsThere { selected, .. } => {
                *selected = step(*selected, answers(words).len(), touch);
                Change::Moved
            }
            _ if is_ok => {
                let (title, empty, at) = (words.card, words.no_cards, self.last.clone());
                Change::Ask(Ask::Browse { title, ends: &[ENDS], empty, top: "/ext/lfrfid", at })
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        if self.has_no_home || matches!(self.screen, Screen::Home) {
            return None;
        }
        self.screen = Screen::Home;
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(file, with),
            _ => Change::Returned,
        }
    }
}

const OPEN: &[Step] = &[Step::Press(Key::Ok), Step::Press(Key::Ok)];

const CARDS: Card = Card::In(&[
    ("/ext/lfrfid/Gym.rfid", "Filetype: Flipper RFID key\nVersion: 1\nKey type: EM4100\nData: DC 69 66 0F 12\n"),
    ("/ext/lfrfid/Work.rfid", "Filetype: Flipper RFID key\nVersion: 1\nKey type: H10301\nData: 2A 1F 40\n"),
]);
