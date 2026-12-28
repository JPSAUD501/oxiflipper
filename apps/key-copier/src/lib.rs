// SPDX-License-Identifier: GPL-3.0-only

//! Measures a metal key. It lies on the display, over an outline in its real size, and the person changes the cuts of
//! the outline until they are those of the key. The files are those of Momentum's Key Copier.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod file;
mod icon;
mod words;

pub mod formats;
pub mod key;
pub mod outline;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key as Button, Line, List, Message, Name, Page, Picture, Question, Row,
    Scroll, Touch, Turn, View, is_same_name, leap, step,
};
use oxiflipper_files::{Error, Fault as Wrong};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Fault, Group, Language, License, Origin, Over, Scene, Step, Trouble,
    With, file_named, name_of,
};

use file::{ENDS, line};
use formats::FORMATS;
use key::{Key, Refusal};
use words::{WORDS, Words};

pub struct KeyCopier {
    /// The key that is being measured. There is none on the first screen.
    work: Option<Work>,
    screen: Screen,
    home: usize,
}

struct Work {
    key: Key,
    /// The cut that is selected.
    cut: usize,
    /// The one beside it that keeps it from going further.
    refused_by: Option<usize>,
    /// What it is on the card, with its folder. None is a new one.
    file: Option<Line>,
    has_changed: bool,
}

enum Screen {
    Home,
    Formats {
        selected: usize,
    },
    Measure,
    HowTo(Scroll),
    Video,
    Saved,
    /// The person goes back from a key that was not saved. The answers are [`ANSWERS`].
    Sure {
        selected: usize,
    },
    Problem(Fault),
}

#[derive(Clone, Copy)]
enum Home {
    New,
    Open,
    HowTo,
    Video,
}

const HOME: [Home; 4] = [Home::New, Home::Open, Home::HowTo, Home::Video];

#[derive(Clone, Copy)]
enum Sure {
    GoOn,
    Save,
    Leave,
}

const ANSWERS: [Sure; 3] = [Sure::GoOn, Sure::Save, Sure::Leave];

impl Work {
    fn new(key: Key, file: Option<Line>) -> Self {
        Self { key, cut: 0, refused_by: None, file, has_changed: false }
    }

    fn name(&self) -> &str {
        self.file.as_ref().map_or("", |file| name_of(file.as_str(), ENDS))
    }

    fn ask_name(&self, words: &'static Words, with: &mut With<'_>) -> Change {
        let name = if self.file.is_some() { line(self.name()) } else { with.new_name(self.key.format().name) };
        Change::Ask(Ask::Name { title: words.save, ends: ENDS, name, own: self.file.clone() })
    }

    /// With another name it is another file, as in Momentum, and the one that was opened stays as it was.
    fn save(&mut self, name: &str, with: &mut With<'_>) -> Result<(), Trouble> {
        let file = file_named(name, ENDS, self.file.as_ref())?;
        let over = match &mut self.file {
            Some(old) if is_same_name(old.as_str(), file.as_str()) => {
                if *old != file {
                    with.files.rename(old.as_str(), file.as_str())?;
                    *old = file.clone();
                }
                Over::Itself
            }
            _ => Over::Nothing,
        };
        file::save(with.files, file.as_str(), over, &self.key)?;
        (self.file, self.has_changed) = (Some(file), false);
        Ok(())
    }

    /// The cuts are side by side, so the arrows along the key choose one, whichever way it is held.
    fn touch(&mut self, button: Button, turn: Turn) {
        let (before, after, deeper, less) = match turn {
            Turn::Portrait => (Button::Up, Button::Down, Button::Left, Button::Right),
            Turn::Landscape | Turn::LeftHanded => (Button::Left, Button::Right, Button::Down, Button::Up),
        };
        let last = self.key.cuts().len() - 1;
        if button == before && self.cut > 0 {
            (self.cut, self.refused_by) = (self.cut - 1, None);
        } else if button == after && self.cut < last {
            (self.cut, self.refused_by) = (self.cut + 1, None);
        } else if button == deeper || button == less {
            match self.key.cut(self.cut, button == deeper) {
                Ok(()) => (self.has_changed, self.refused_by) = (true, None),
                Err(Refusal::Neighbor(neighbor)) => self.refused_by = Some(neighbor),
                Err(Refusal::End) => self.refused_by = None,
            }
        }
    }
}

impl KeyCopier {
    fn begin(&mut self, work: Work) -> Change {
        (self.work, self.screen) = (Some(work), Screen::Measure);
        Change::Opened
    }

    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        match file::read(with.files, file) {
            // The one that was chosen elsewhere is only read, so a save of it is a new file.
            Ok(key) => self.begin(Work::new(key, (!file.starts_with('/')).then(|| line(file)))),
            Err(fault) => {
                self.screen = Screen::Problem(fault);
                Change::Opened
            }
        }
    }

    fn go_home(&mut self) -> Change {
        (self.work, self.screen) = (None, Screen::Home);
        Change::Returned
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        self.screen = match HOME.get(self.home).filter(|_| is_ok) {
            Some(Home::New) => Screen::Formats { selected: 0 },
            Some(Home::Open) => {
                return Change::Ask(Ask::File { title: words.open, ends: ENDS, empty: words.none_yet });
            }
            Some(Home::HowTo) => Screen::HowTo(Scroll::default()),
            Some(Home::Video) => Screen::Video,
            None => {
                self.home = step(self.home, HOME.len(), touch);
                return Change::Moved;
            }
        };
        Change::Opened
    }

    fn touch_work(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let Some(work) = &mut self.work else { return Change::Stay };
        match (&mut self.screen, touch) {
            (Screen::Measure, Touch::Press(Button::Ok)) => work.ask_name(words, with),
            (Screen::Measure, Touch::Press(button) | Touch::Repeat(button)) => {
                work.touch(button, with.turn);
                Change::Moved
            }
            (Screen::Sure { selected }, _) if is_ok => match ANSWERS[*selected] {
                Sure::GoOn => {
                    self.screen = Screen::Measure;
                    Change::Returned
                }
                Sure::Save => {
                    self.screen = Screen::Measure;
                    work.ask_name(words, with)
                }
                Sure::Leave => self.go_home(),
            },
            (Screen::Sure { selected }, _) => {
                *selected = step(*selected, ANSWERS.len(), touch);
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn show_work(&self, work: &Work, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (format, pattern) = (work.key.format(), work.key.pattern());
        let pattern = pattern.as_str();
        match &self.screen {
            Screen::Saved => {
                let body = Line::from_format(format_args!("{} {pattern}", format.name));
                show(&View::new(words.title, Content::Message(message(Icon::Check, words.saved, body.as_str()))));
            }
            Screen::Sure { selected } => {
                let name = if work.name().is_empty() { words.new } else { work.name() };
                let answers = ANSWERS.map(|answer| {
                    Action::press(match answer {
                        Sure::GoOn => words.go_on,
                        Sure::Save => words.save,
                        Sure::Leave => words.leave,
                    })
                });
                let question = Question {
                    icon: Icon::Key,
                    thing: Name(name),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                show(&View::new(words.lose_it, Content::Question(question)));
            }
            _ => {
                // An agent reads the title, and nothing else of a drawing.
                let title = Line::from_format(format_args!(
                    "{} {}: {pattern}, {} {}",
                    format.maker,
                    format.name,
                    words.cut,
                    work.cut + 1
                ));
                let picture = |canvas: &mut Canvas<'_>| {
                    draw::measure(&work.key, work.cut, work.refused_by, words, canvas);
                };
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
        }
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match HOME[at] {
                Home::New => Row::new(words.new, Action::press(words.begin)).icon(Icon::Plus),
                Home::Open => Row::of(Action::press(words.open)).icon(Icon::Folder),
                Home::HowTo => Row::new(words.help, Action::press(words.read)).icon(Icon::Info),
                Home::Video => Row::new(words.video, Action::press(words.see)).icon(Icon::Play),
            });
        };
        let list = List { count: HOME.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }
}

fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl App for KeyCopier {
    const ABOUT: About = About {
        id: "key_copier",
        name: Both { english: "Key Copier", portuguese: "Copiar chave" },
        purpose: Both {
            english: "Measures the cuts of a metal key",
            portuguese: "Mede os cortes de uma chave de metal",
        },
        group: Group::Tools,
        folder: "key_copier",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/key_copier",
            authors: "Torron (zinongli), HonestLocksmith, Offreds, lightos, RIcePatrol",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: EXAMPLES, steps: &[] },
        Scene { name: "the formats", card: EXAMPLES, steps: &[OK, RIGHT] },
        Scene { name: "a new key", card: EXAMPLES, steps: &[OK, OK] },
        Scene { name: "a measured key", card: EXAMPLES, steps: &[DOWN, OK, DOWN, OK] },
        Scene { name: "ten depths on both sides of a car key", card: EXAMPLES, steps: &[DOWN, OK, OK] },
        Scene { name: "the key with the deepest cuts", card: DEEP, steps: &[DOWN, OK, OK] },
        Scene { name: "a cut that its neighbor stops", card: REFUSED, steps: &[DOWN, OK, OK, RIGHT, RIGHT, UP] },
        Scene { name: "a name for it", card: EXAMPLES, steps: &[OK, OK, OK] },
        Scene { name: "saved", card: EXAMPLES, steps: &[DOWN, OK, DOWN, OK, OK, Step::Type("Garage")] },
        Scene {
            name: "back from a key that was not saved",
            card: EXAMPLES,
            steps: &[OK, OK, DOWN, LEFT, Step::Press(Button::Back)],
        },
        Scene { name: "how to measure", card: EXAMPLES, steps: &[UP, UP, OK] },
        Scene { name: "the video", card: EXAMPLES, steps: &[UP, OK] },
        Scene {
            name: "a format that is not known",
            card: Card::In(&[("Old.keycopy", "Format Name: BE2\nBitting Pattern: 1-2-3\n")]),
            steps: &[DOWN, OK, OK],
        },
        Scene {
            name: "a cut is missing",
            card: Card::In(&[("Old.keycopy", "Format Name: KW1\nBitting Pattern: 1-2-3\n")]),
            steps: &[DOWN, OK, OK],
        },
        Scene { name: "none yet", card: Card::In(&[]), steps: &[DOWN, OK] },
        Scene { name: "no card", card: Card::Out, steps: &[OK, OK, OK, Step::Type("Home")] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self { work: None, screen: Screen::Home, home: 0 };
        if let Some(file) = file {
            app.load(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match (&self.screen, &self.work) {
            (Screen::Measure | Screen::Saved | Screen::Sure { .. }, Some(work)) => self.show_work(work, words, show),
            // The others of these are never there without a key.
            (Screen::Home | Screen::Measure | Screen::Saved | Screen::Sure { .. }, _) => self.show_home(words, show),
            (Screen::Formats { selected }, _) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let row = Row::new(FORMATS[at].maker, Action::press(words.choose));
                    show(row.detail(Detail::Text(FORMATS[at].name.into())));
                };
                let list = List { count: FORMATS.len(), selected: *selected, row: &row, empty: None };
                show(&View::new(words.new, Content::List(list)));
            }
            (Screen::HowTo(scroll), _) => {
                show(&View::new(words.help, Content::Page(Page::new(words.how_to, scroll))));
            }
            (Screen::Video, _) => {
                let title = Line::from_format(format_args!("{}: {}", words.video, draw::VIDEO));
                let picture = |canvas: &mut Canvas<'_>| draw::video(words, canvas);
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            (Screen::Problem(Fault::Content(Error { fault: Wrong::Unknown, .. })), _) => {
                let message = message(Icon::Warning, words.unknown, words.unknown_body);
                show(&View::new(words.title, Content::Message(message)));
            }
            (Screen::Problem(fault), _) => {
                show(&View::new(words.title, Content::Message(fault.message(language))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, WORDS.of(with.language)),
            Screen::Formats { selected } if is_ok => {
                let key = Key::new(&FORMATS[*selected]);
                self.begin(Work::new(key, None))
            }
            Screen::Formats { selected } => {
                *selected = leap(*selected, FORMATS.len(), touch);
                Change::Moved
            }
            Screen::Measure | Screen::Sure { .. } => self.touch_work(touch, is_ok, with),
            Screen::HowTo(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Saved if matches!(touch, Touch::Press(_)) => self.go_home(),
            Screen::Saved | Screen::Video | Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Home => return None,
            Screen::Measure if self.work.as_ref().is_some_and(|work| work.has_changed) => {
                self.screen = Screen::Sure { selected: 0 };
                return Some(Change::Opened);
            }
            // Of a save that failed the key is still there.
            Screen::Sure { .. } | Screen::Problem(_) if self.work.is_some() => self.screen = Screen::Measure,
            _ => return Some(self.go_home()),
        }
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match (answer, &mut self.work) {
            (Answer::File(file), _) => self.load(file.as_str(), with),
            (Answer::Name(name), Some(work)) => {
                self.screen = match work.save(name, with) {
                    Ok(()) => Screen::Saved,
                    Err(trouble) => Screen::Problem(trouble.into()),
                };
                Change::Opened
            }
            _ => Change::Returned,
        }
    }

    /// The light shows where the metal is, and a phone reads the code by it.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Measure | Screen::Video)
    }
}

const UP: Step = Step::Press(Button::Up);
const DOWN: Step = Step::Press(Button::Down);
const LEFT: Step = Step::Press(Button::Left);
const RIGHT: Step = Step::Press(Button::Right);
const OK: Step = Step::Press(Button::Ok);

const EXAMPLES: Card = Card::In(&[
    ("Car.keycopy", "Format Name: B102\nBitting Pattern: 1-2-3-4-4-3-2-1-2-3\n"),
    ("House.keycopy", "Format Name: SC4\nBitting Pattern: 2-5-7-5-4-1\n"),
]);
const DEEP: Card = Card::In(&[("Office.keycopy", "Format Name: CO88\nBitting Pattern: 10-3-10-8-9-10\n")]);
const REFUSED: Card = Card::In(&[("Shed.keycopy", "Format Name: KW1\nBitting Pattern: 3-6-2-5-1\n")]);
