// SPDX-License-Identifier: GPL-3.0-only

//! Shows a text as a QR code, from a file or typed here. Its files are those of Momentum's QR Code app.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod file;
mod icon;
mod shape;
mod words;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Touch, View, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, Origin, Scene, Step, With, try_again,
};
use oxiflipper_kit::{License, Trouble, file_named, name_of};
use oxiflipper_qr::Code;

use file::{ENDS, Problem, Text};
use shape::{Part, Shape, Wish};
use words::{WORDS, Words};

pub struct QrCode {
    screen: Screen,
    shown: Option<Shown>,
    /// The name that it did not get, because the card said no.
    asked: Line,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home {
        selected: usize,
    },
    Code,
    Details {
        selected: usize,
    },
    /// Whether to lose a code that was not saved.
    Sure {
        selected: usize,
    },
    Problem(Problem),
    /// The code was not saved. It is still there.
    NotSaved(Trouble),
}

/// The code, and all that it is made from.
struct Shown {
    /// None until it is saved.
    name: Option<Line>,
    text: Text,
    shape: Shape,
    code: Code,
}

#[derive(Clone, Copy)]
enum Detailed {
    Part(Part),
    Save,
}

const PARTS: [Detailed; 4] =
    [Detailed::Part(Part::Mode), Detailed::Part(Part::Version), Detailed::Part(Part::Level), Detailed::Save];

const SAVED: usize = 0;
const NEW: usize = 1;

impl Shown {
    fn new(name: Option<Line>, text: Text, wish: Wish) -> Result<Self, Problem> {
        let shape = Shape::of(text.bytes(), wish).ok_or(Problem::TooLong)?;
        let code = shape.code(text.bytes()).ok_or(Problem::TooLong)?;
        Ok(Self { name, text, shape, code })
    }

    /// The last row is only there while there is something to save.
    fn rows(&self) -> &'static [Detailed] {
        if self.name.is_none() { &PARTS } else { &PARTS[..3] }
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

impl QrCode {
    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        let name = line(name_of(file, ENDS));
        let shown = file::read(with.files, file).and_then(|(text, wish)| Shown::new(Some(name), text, wish));
        self.screen = match shown {
            Ok(shown) => {
                self.shown = Some(shown);
                Screen::Code
            }
            Err(problem) => Screen::Problem(problem),
        };
        Change::Opened
    }

    fn save(&mut self, name: &str, with: &mut With<'_>) -> Change {
        let Some(shown) = &mut self.shown else { return Change::Stay };
        let saved = file_named(name, ENDS, None).and_then(|file| file::save(with.files, file.as_str(), &shown.text));
        self.screen = match saved {
            Ok(()) => {
                shown.name = Some(line(name));
                Screen::Code
            }
            Err(trouble) => {
                self.asked = line(name);
                Screen::NotSaved(trouble)
            }
        };
        Change::Opened
    }

    fn details<'a>(&self, shown: &'a Shown, selected: usize, words: &'a Words, show: &mut dyn FnMut(&View<'_>)) {
        let rows = shown.rows();
        let Shape { mode, version, level } = shown.shape;
        let version = Line::from_format(format_args!("{version}"));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, value) = match rows[at] {
                Detailed::Part(Part::Mode) => (words.mode, words.modes[mode as usize]),
                Detailed::Part(Part::Version) => (words.version, version.as_str()),
                Detailed::Part(Part::Level) => (words.level, words.levels[level as usize]),
                Detailed::Save => return show(Row::of(Action::press(words.save))),
            };
            show(Row::new(name, Action::press(words.change)).detail(Detail::Choice(value.into())));
        };
        let list = Content::Menu(List { count: rows.len(), selected, row: &row, empty: None });
        match &shown.name {
            Some(name) => show(&View::new(Name(name.as_str()), list)),
            None => show(&View::new(words.new, list)),
        }
    }
}

const fn message<'a>(heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None }
}

impl App for QrCode {
    const ABOUT: About = About {
        id: "qrcode",
        name: Both { english: "QR Code", portuguese: "QR Code" },
        purpose: Both { english: "Shows a text as a QR code", portuguese: "Mostra um texto como QR code" },
        group: Group::Tools,
        folder: "qrcode",
        old_folder: Some("qrcodes"),
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/qrcode",
            authors: "Bob Matcuk",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: EXAMPLES, steps: &[] },
        Scene { name: "the saved codes", card: EXAMPLES, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a small code",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "a large code", card: EXAMPLES, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "its details",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Right)],
        },
        Scene {
            name: "a text to type",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "its name",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Type("Hello")],
        },
        Scene {
            name: "a new code",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("https://flipperzero.one"),
                Step::Press(Key::Back),
            ],
        },
        Scene {
            name: "a new code that was not saved",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("Hello"),
                Step::Press(Key::Back),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
            ],
        },
        Scene {
            name: "leaving a code that was not saved",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("Hello"),
                Step::Press(Key::Back),
                Step::Press(Key::Back),
            ],
        },
        Scene { name: "no codes yet", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a code that is not saved",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("https://example.org"),
                Step::Type("Garden"),
            ],
        },
        Scene {
            name: "no card to save to",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("Hello"),
                Step::PullCard,
                Step::Type("Greeting"),
            ],
        },
        Scene {
            name: "another kind of file",
            card: Card::In(&[("Gate.qrcode", "Filetype: Flipper SubGhz Key File\nVersion: 1\n")]),
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a text that is too long",
            card: Card::In(&[("Book.qrcode", TOO_LONG)]),
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            screen: Screen::Home { selected: SAVED },
            shown: None,
            asked: Line::default(),
            has_no_home: file.is_some(),
        };
        if let Some(file) = file {
            app.load(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match (self.screen, &self.shown) {
            (Screen::Home { selected }, _) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match at {
                        SAVED => Row::new(words.saved, Action::press(words.open)).icon(Icon::Folder),
                        _ => Row::new(words.new, Action::press(words.write)).icon(Icon::Plus),
                    });
                };
                show(&View::new(words.title, Content::List(List { count: 2, selected, row: &row, empty: None })));
            }
            (Screen::Code, Some(shown)) => {
                let name = shown.name.as_ref().map_or(words.new, Line::as_str);
                show(&View::new(
                    Name(name),
                    Content::Drawing(&|canvas| shown.code.draw(name, shown.text.as_str(), canvas)),
                ));
            }
            (Screen::Details { selected }, Some(shown)) => self.details(shown, selected, words, show),
            (Screen::Sure { selected }, Some(shown)) => {
                let answers = [Action::press(words.go_on), Action::press(words.leave)];
                let question = Question {
                    icon: Icon::Pencil,
                    thing: Name(shown.text.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected,
                };
                show(&View::new(words.leave_it, Content::Question(question)));
            }
            (Screen::Problem(Problem::TooLong) | Screen::Code | Screen::Details { .. } | Screen::Sure { .. }, _) => {
                show(&View::new(words.title, Content::Message(message(words.too_long, words.too_long_body))));
            }
            (Screen::Problem(Problem::File(fault)), _) => {
                show(&View::new(words.title, Content::Message(fault.message(language))));
            }
            (Screen::NotSaved(trouble), _) => {
                let view = View::new(Name(self.asked.as_str()), Content::Message(trouble.message(language)));
                show(&View { action: Some(try_again(language)), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match (&mut self.screen, &mut self.shown) {
            (Screen::Home { selected: SAVED }, _) if is_ok => {
                Change::Ask(Ask::File { title: words.saved, ends: ENDS, empty: words.none_yet })
            }
            (Screen::Home { .. }, _) if is_ok => {
                Change::Ask(Ask::Text { title: words.text, longest: Ask::LONGEST, text: Line::default() })
            }
            (Screen::Home { selected }, _) => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            (screen @ Screen::Code, Some(_)) if matches!(touch, Touch::Press(Key::Right | Key::Ok)) => {
                *screen = Screen::Details { selected: 0 };
                Change::Opened
            }
            (Screen::Sure { selected }, _) if is_ok => {
                self.screen = if *selected == 0 { Screen::Code } else { Screen::Home { selected: NEW } };
                Change::Returned
            }
            (Screen::Sure { selected }, _) => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            (Screen::NotSaved(_), _) if is_ok => {
                let name = self.asked.clone();
                self.save(name.as_str(), with)
            }
            (Screen::Details { selected }, Some(shown)) => {
                let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
                match shown.rows().get(*selected) {
                    Some(Detailed::Save) if is_ok => {
                        let name = with.new_name(words.title);
                        Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: None })
                    }
                    Some(Detailed::Part(part)) if is_ok || is_sideways => {
                        let text = shown.text.bytes();
                        let shape = shown.shape.step(text, *part, touch == Touch::Press(Key::Left));
                        if let Some(code) = shape.code(text) {
                            (shown.shape, shown.code) = (shape, code);
                        }
                        Change::Moved
                    }
                    _ => {
                        *selected = step(*selected, shown.rows().len(), touch);
                        Change::Moved
                    }
                }
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Details { .. } | Screen::NotSaved(_) | Screen::Sure { .. } => Screen::Code,
            Screen::Code if self.shown.as_ref().is_some_and(|shown| shown.name.is_none()) => {
                self.screen = Screen::Sure { selected: 0 };
                return Some(Change::Opened);
            }
            Screen::Code | Screen::Problem(_) if !self.has_no_home => Screen::Home { selected: SAVED },
            _ => return None,
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(file.as_str(), with),
            Answer::Name(name) => self.save(name, with),
            Answer::Text(text) => match Text::new(text).and_then(|text| Shown::new(None, text, Wish::default())) {
                Ok(shown) => {
                    (self.shown, self.screen) = (Some(shown), Screen::Code);
                    // Without a name it is not saved, and the code is there all the same.
                    let words = WORDS.of(with.language);
                    let name = with.new_name(words.title);
                    Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: None })
                }
                Err(problem) => {
                    self.screen = Screen::Problem(problem);
                    Change::Opened
                }
            },
            _ => Change::Returned,
        }
    }

    /// Whoever reads the code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        self.screen == Screen::Code
    }
}

const EXAMPLES: Card = Card::In(&[
    ("Flipper Zero.qrcode", "Filetype: QRCode\nVersion: 0\nMessage: https://flipperzero.one\n"),
    ("Contact.qrcode", CONTACT),
]);
const CONTACT: &str = "Filetype: QRCode\nVersion: 1\nQRMode: B\nQRVersion: 7\nQRECC: M\nMessage: BEGIN:VCARD\n\
    Message: VERSION:3.0\nMessage: N:Doe;John\nMessage: TEL:+1 555 0100\nMessage: END:VCARD\n";
/// More than the 321 letters that fit.
const TOO_LONG: &str = "Filetype: QRCode\nVersion: 1\n\
    Message: It was a dark and stormy night, and the rain fell in torrents, except at occasional intervals.\n\
    Message: It was a dark and stormy night, and the rain fell in torrents, except at occasional intervals.\n\
    Message: It was a dark and stormy night, and the rain fell in torrents, except at occasional intervals.\n\
    Message: It was a dark and stormy night, and the rain fell in torrents, except at occasional intervals.\n";
