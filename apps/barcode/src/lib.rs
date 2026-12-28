// SPDX-License-Identifier: GPL-3.0-only

//! Shows a number or a text as a barcode, and makes new ones. Its files are those of Momentum's Barcode app.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod file;
mod icon;
mod words;

pub mod bars;
pub mod table;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Touch,
    View, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Group, Language, Origin, Scene, Step, With};
use oxiflipper_kit::{Fault, Files, License, Over, Right, Rights, Trouble, file_named, name_of};

use bars::{Bars, Kind, ROOM, Wrong};
use file::ENDS;
use table::Table;
use words::{WORDS, Words};

pub struct Barcode {
    screen: Screen,
    shown: Option<Shown>,
    draft: Draft,
    home: usize,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

enum Screen {
    Home,
    /// What goes in each type.
    Rules(Scroll),
    Code,
    Editor {
        selected: usize,
    },
    /// The answers are [`Doubt::answers`].
    Sure {
        doubt: Doubt,
        selected: usize,
    },
    Deleted,
    Problem {
        problem: Problem,
        is_editing: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Doubt {
    Delete,
    Leave,
}

#[derive(Clone, Copy)]
enum Problem {
    File(Fault),
    OtherKind,
    Data(Kind, Wrong),
    TooWide,
}

/// A code that fits on the display.
struct Shown {
    name: Line,
    kind: Kind,
    data: Line,
    bars: Bars,
}

struct Draft {
    /// What it is on the card, with its folder. None is a new one.
    file: Option<Line>,
    kind: Kind,
    name: Line,
    data: Line,
    has_changed: bool,
}

/// The rows of the first screen, in order.
#[derive(Clone, Copy)]
enum Home {
    Show,
    Edit,
    New,
    Rules,
}

const HOME: [Home; 4] = [Home::Show, Home::Edit, Home::New, Home::Rules];

#[derive(Clone, Copy)]
enum Field {
    Kind,
    Name,
    Data,
    Save,
    Delete,
}

const FIELDS: [Field; 5] = [Field::Kind, Field::Name, Field::Data, Field::Save, Field::Delete];

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

impl Draft {
    fn new() -> Self {
        Self { file: None, kind: Kind::UpcA, name: Line::default(), data: Line::default(), has_changed: false }
    }

    /// Only what is on the card can be deleted.
    fn fields(&self) -> &'static [Field] {
        if self.file.is_some() { &FIELDS } else { &FIELDS[..4] }
    }

    /// With another name it stays in the folder that it is in.
    fn save(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        let file = file_named(self.name.as_str(), ENDS, self.file.as_ref())?;
        let over = if self.file.is_some() { Over::Itself } else { Over::Nothing };
        if let Some(old) = self.file.as_mut().filter(|old| **old != file) {
            // It has its new name before anything is written, so one of them is always whole.
            with.files.rename(old.as_str(), file.as_str())?;
            *old = file.clone();
        }
        file::save(with.files, file.as_str(), over, self.kind, self.data.as_str())?;
        (self.file, self.has_changed) = (Some(file), false);
        Ok(())
    }
}

impl Shown {
    fn new(name: Line, kind: Kind, data: &str, files: &mut dyn Files) -> Result<Self, Problem> {
        let table = Table::on_card(kind, files);
        let data = match kind.complete(data, &table) {
            // As in Momentum, a file with another last digit shows the one that is right.
            Err(Wrong::CheckDigit(_)) => kind.complete(&data[..data.len() - 1], &table),
            data => data,
        };
        let data = data.map_err(|wrong| Problem::Data(kind, wrong))?;
        let bars = Bars::new(kind, data.as_str(), &table);
        if bars.width() > ROOM { Err(Problem::TooWide) } else { Ok(Self { name, kind, data, bars }) }
    }
}

impl Doubt {
    fn answers(self, words: &Words) -> [Action<'_>; 2] {
        match self {
            Self::Delete => [Action::press(words.keep), Action::press(words.delete)],
            Self::Leave => [Action::press(words.go_on), Action::press(words.leave)],
        }
    }
}

impl Barcode {
    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        let saved = file::read(with.files, file).map_err(Problem::File);
        let shown = saved.and_then(|saved| {
            let kind = saved.kind.ok_or(Problem::OtherKind)?;
            Shown::new(line(name_of(file, ENDS)), kind, saved.data.as_str(), with.files)
        });
        self.show_code(shown, false)
    }

    fn show_code(&mut self, shown: Result<Shown, Problem>, is_editing: bool) -> Change {
        self.screen = match shown {
            Ok(shown) => {
                self.shown = Some(shown);
                Screen::Code
            }
            Err(problem) => Screen::Problem { problem, is_editing },
        };
        Change::Opened
    }

    fn edit(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        self.screen = match file::read(with.files, file.as_str()) {
            Ok(saved) => {
                let name = line(name_of(file.as_str(), ENDS));
                // As in Momentum, the first type takes the place of one that is not known.
                let (kind, has_changed) = saved.kind.map_or((Kind::UpcA, true), |kind| (kind, false));
                self.draft = Draft { file: Some(file.clone()), kind, name, data: saved.data, has_changed };
                Screen::Editor { selected: 0 }
            }
            Err(fault) => Screen::Problem { problem: Problem::File(fault), is_editing: false },
        };
        Change::Opened
    }

    fn save(&mut self, with: &mut With<'_>) -> Change {
        let draft = &mut self.draft;
        let words = WORDS.of(with.language);
        // What is missing is asked for, and then Save is pressed again.
        if draft.data.as_str().is_empty() {
            return ask_data(draft, words);
        }
        if draft.name.as_str().is_empty() {
            return ask_name(draft, words, with);
        }
        let table = Table::on_card(draft.kind, with.files);
        if let Err(wrong) = draft.kind.complete(draft.data.as_str(), &table) {
            self.screen = Screen::Problem { problem: Problem::Data(draft.kind, wrong), is_editing: true };
            return Change::Opened;
        }
        if let Err(trouble) = draft.save(with) {
            self.screen = Screen::Problem { problem: Problem::File(Fault::Card(trouble)), is_editing: true };
            return Change::Opened;
        }
        let shown = Shown::new(draft.name.clone(), draft.kind, draft.data.as_str(), with.files);
        self.show_code(shown, true)
    }

    fn delete(&mut self, with: &mut With<'_>) -> Change {
        let Some(file) = &self.draft.file else { return Change::Stay };
        self.screen = match with.files.delete(file.as_str()) {
            Ok(()) | Err(Trouble::Gone) => {
                self.draft = Draft::new();
                Screen::Deleted
            }
            Err(trouble) => Screen::Problem { problem: Problem::File(Fault::Card(trouble)), is_editing: true },
        };
        Change::Opened
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        match HOME.get(self.home) {
            Some(Home::Show) if is_ok => {
                Change::Ask(Ask::File { title: words.show, ends: ENDS, empty: words.none_yet })
            }
            Some(Home::Edit) if is_ok => {
                Change::Ask(Ask::File { title: words.edit, ends: ENDS, empty: words.none_yet })
            }
            Some(Home::New) if is_ok => {
                (self.draft, self.screen) = (Draft::new(), Screen::Editor { selected: 0 });
                Change::Opened
            }
            Some(Home::Rules) if is_ok => {
                self.screen = Screen::Rules(Scroll::default());
                Change::Opened
            }
            _ => {
                self.home = step(self.home, HOME.len(), touch);
                Change::Moved
            }
        }
    }

    fn touch_editor(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let draft = &mut self.draft;
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        match draft.fields().get(selected) {
            Some(Field::Kind) if is_ok || is_sideways => {
                let step = if touch == Touch::Press(Key::Left) { Kind::ALL.len() - 1 } else { 1 };
                draft.kind = Kind::ALL[(draft.kind as usize + step) % Kind::ALL.len()];
                draft.has_changed = true;
            }
            Some(Field::Name) if is_ok => return ask_name(draft, words, with),
            Some(Field::Data) if is_ok => return ask_data(draft, words),
            Some(Field::Save) if is_ok => return self.save(with),
            Some(Field::Delete) if is_ok => {
                self.screen = Screen::Sure { doubt: Doubt::Delete, selected: 0 };
                return Change::Opened;
            }
            _ => self.screen = Screen::Editor { selected: step(selected, draft.fields().len(), touch) },
        }
        Change::Moved
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match HOME[at] {
                Home::Show => Row::new(words.show, Action::press(words.open)).icon(Icon::Eye),
                Home::Edit => Row::new(words.edit, Action::press(words.open)).icon(Icon::Pencil),
                Home::New => Row::new(words.new, Action::press(words.begin)).icon(Icon::Plus),
                Home::Rules => Row::new(words.help, Action::press(words.read)).icon(Icon::Info),
            });
        };
        let list = List { count: HOME.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn show_editor(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let draft = &self.draft;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(words.change);
            let given = |text: &'_ Line, show: &mut dyn FnMut(Row<'_>), name| {
                show(Row::new(name, change).detail(Detail::Text(Name(text.as_str()).into())));
            };
            match draft.fields()[at] {
                Field::Kind => show(Row::new(words.kind, change).detail(Detail::Choice(draft.kind.name().into()))),
                Field::Name => given(&draft.name, show, words.name),
                Field::Data => given(&draft.data, show, words.data),
                Field::Save => show(Row::of(Action::press(words.save).commits())),
                Field::Delete => show(Row::of(Action::press(words.delete))),
            }
        };
        let title = if draft.file.is_some() { words.edit } else { words.new };
        let list = List { count: draft.fields().len(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

fn ask_name(draft: &Draft, words: &'static Words, with: &mut With<'_>) -> Change {
    let name = if draft.name.as_str().is_empty() { with.new_name(draft.kind.name()) } else { draft.name.clone() };
    Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: draft.file.clone() })
}

fn ask_data(draft: &Draft, words: &'static Words) -> Change {
    Change::Ask(Ask::Text { title: words.data, longest: 64, text: draft.data.clone() })
}

fn show_problem(problem: Problem, language: Language, show: &mut dyn FnMut(&View<'_>)) {
    let words = WORDS.of(language);
    let mut tell = |title: &str, heading: &str, body: &str| {
        let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        show(&View::new(title, Content::Message(message)));
    };
    match problem {
        Problem::File(fault) => show(&View::new(words.title, Content::Message(fault.message(language)))),
        Problem::OtherKind => tell(words.title, words.other_kind, words.other_kind_body),
        Problem::Data(kind, Wrong::Data) => tell(kind.name(), words.no_code, (words.rules)(kind)),
        Problem::Data(kind, Wrong::CheckDigit(digit)) => {
            let [before, after] = words.last_digit_body;
            tell(kind.name(), words.last_digit, Line::from_format(format_args!("{before}{digit}{after}")).as_str());
        }
        Problem::TooWide => tell(words.title, words.too_wide, words.too_wide_body),
    }
}

impl App for Barcode {
    const ABOUT: About = About {
        id: "barcode_app",
        name: Both { english: "Barcode", portuguese: "Código de barras" },
        purpose: Both {
            english: "Shows a number or a text as a barcode",
            portuguese: "Mostra um número ou um texto como código de barras",
        },
        group: Group::Tools,
        folder: "barcodes",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/barcode_gen",
            authors: "Alan Tsui (Kingal1337), Z0wl",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    /// The tables of Momentum's app are in the folder where it unpacks its own files.
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles);

    const OPENS: &'static [&'static str] = &["apps_data/barcodes/*.txt"];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: EXAMPLES, steps: &[] },
        Scene { name: "a book, EAN-13", card: EXAMPLES, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "a parcel, CODE-128",
            card: EXAMPLES,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "one that is too wide", card: TOO_WIDE, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "one of another type",
            card: Card::In(&[("Old.txt", "Type: MSI\nData: 1234\n")]),
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene { name: "the editor", card: EXAMPLES, steps: EDIT },
        Scene {
            name: "to delete one",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a new one, with data that does not fit",
            card: Card::In(&[]),
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("Shelf"),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("12 B"),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a last digit that is not right",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Type("9780306406150"),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "changes that were not saved",
            card: EXAMPLES,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Back),
            ],
        },
        Scene { name: "what goes in each type", card: EXAMPLES, steps: &[Step::Press(Key::Up), Step::Press(Key::Ok)] },
        Scene { name: "a folder among the files", card: SHOP, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "none yet", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let has_no_home = file.is_some();
        let mut app = Self { screen: Screen::Home, shown: None, draft: Draft::new(), home: 0, has_no_home };
        if let Some(file) = file {
            app.load(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Home => self.show_home(words, show),
            Screen::Rules(scroll) => {
                show(&View::new(words.help, Content::Page(Page::new(words.all_rules, scroll))));
            }
            Screen::Code => {
                let Some(shown) = &self.shown else { return show_problem(Problem::OtherKind, language, show) };
                let draw = |canvas: &mut Canvas<'_>| draw::draw(shown.kind, shown.data.as_str(), &shown.bars, canvas);
                show(&View::new(Name(shown.name.as_str()), Content::Drawing(&draw)));
            }
            Screen::Editor { selected } => self.show_editor(*selected, words, show),
            Screen::Sure { doubt, selected } => {
                let (title, icon) = match doubt {
                    Doubt::Delete => (words.delete_it, Icon::Trash),
                    Doubt::Leave => (words.leave_it, Icon::Pencil),
                };
                let name = if self.draft.name.as_str().is_empty() { words.new } else { self.draft.name.as_str() };
                let answers = doubt.answers(words);
                let question =
                    Question { icon, thing: Name(name), words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(title, Content::Question(question)));
            }
            Screen::Deleted => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.deleted, body: "", progress: None };
                show(&View::new(words.title, Content::Message(message)));
            }
            Screen::Problem { problem, .. } => show_problem(*problem, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, WORDS.of(with.language)),
            Screen::Rules(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Editor { selected } => {
                let selected = *selected;
                self.touch_editor(selected, touch, is_ok, with)
            }
            Screen::Sure { doubt, selected } => match (*doubt, *selected) {
                (Doubt::Delete, 1) if is_ok => self.delete(with),
                (Doubt::Leave, 1) if is_ok => {
                    (self.draft, self.screen) = (Draft::new(), Screen::Home);
                    Change::Returned
                }
                _ if is_ok => {
                    self.screen = Screen::Editor { selected: 0 };
                    Change::Returned
                }
                _ => {
                    *selected = step(*selected, 2, touch);
                    Change::Moved
                }
            },
            Screen::Deleted if matches!(touch, Touch::Press(_)) => {
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::Deleted | Screen::Code | Screen::Problem { .. } => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Home => return None,
            Screen::Editor { .. } if self.draft.has_changed => {
                self.screen = Screen::Sure { doubt: Doubt::Leave, selected: 0 };
                return Some(Change::Opened);
            }
            Screen::Problem { is_editing: true, .. } | Screen::Sure { .. } => Screen::Editor { selected: 0 },
            Screen::Code | Screen::Problem { .. } if self.has_no_home => return None,
            Screen::Rules(_)
            | Screen::Code
            | Screen::Editor { .. }
            | Screen::Deleted
            | Screen::Problem { is_editing: false, .. } => Screen::Home,
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => {
                return if matches!(HOME[self.home], Home::Edit) {
                    self.edit(file, with)
                } else {
                    self.load(file.as_str(), with)
                };
            }
            Answer::Name(name) => (self.draft.name, self.draft.has_changed) = (line(name), true),
            Answer::Text(text) => (self.draft.data, self.draft.has_changed) = (line(text), true),
            _ => {}
        }
        Change::Returned
    }

    /// Whoever reads the code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Code)
    }
}

const EDIT: &[Step] = &[Step::Press(Key::Down), Step::Press(Key::Ok), Step::Press(Key::Ok)];

const EXAMPLES: Card = Card::In(&[
    ("Book.txt", "Filetype: Barcode\nVersion: 1\nType: EAN-13\nData: 9780306406157\n"),
    ("Parcel.txt", "Filetype: Barcode\nVersion: 1\nType: CODE-128\nData: Box 42\n"),
]);
const SHOP: Card = Card::In(&[
    ("Book.txt", "Filetype: Barcode\nVersion: 1\nType: EAN-13\nData: 9780306406157\n"),
    ("shop/Bread.txt", "Filetype: Barcode\nVersion: 1\nType: EAN-8\nData: 96385074\n"),
    ("shop/Milk.txt", "Filetype: Barcode\nVersion: 1\nType: EAN-8\nData: 73513537\n"),
]);
const TOO_WIDE: Card = Card::In(&[("Shelf.txt", "Filetype: Barcode\nVersion: 1\nType: CODE-39\nData: SHELF 42 B\n")]);
