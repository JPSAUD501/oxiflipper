// SPDX-License-Identifier: GPL-3.0-only

//! What our apps to draw with share: a picture made of cells, the pencil that goes over it, the menu under Back, and
//! the pictures on the card. An app says in a [`Kind`] how large its cells are and how it feels, and [`Sketch`] makes
//! an app of it.
//!
//! The drawing that is not saved yet stays on the card when the app closes, and is there when it opens again.

#![no_std]
#![forbid(unsafe_code)]

mod board;
mod draw;
mod grid;
mod picture;
mod scene;
mod words;

use core::marker::PhantomData;

use oxiflipper_design::{
    Action, Area, Canvas, Content, Drawing, Icon, Line, List, Message, Name, Picture, Row, Touch, View, is_same_name,
    step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Change, Fault, Files, Glow, Language, NotSaved, Note, Over, Rgb, Scene, Trouble, With,
    file_named, name_of, try_again,
};

pub use board::{Board, Did};
use draw::{STEPS, draw_board, draw_shaken, draw_welcome};
pub use grid::{Grid, Shape};
#[doc(hidden)]
pub use scene::steps;
use words::{WORDS, Words};

/// What tells one app to draw with from another.
pub trait Kind {
    const ABOUT: About;
    const ICON: Drawing<'static>;
    const SCENES: &'static [Scene];
    /// How many dots wide and high a cell is.
    const CELL: i32;
    /// What is heard as the pencil goes down on the paper, and as it goes up.
    const LOWERED: &'static [Note] = &[];
    const LIFTED: &'static [Note] = &[];
    /// The light of the device for as long as the pencil is down.
    const LIGHT: Option<Rgb> = None;
    /// Whether what is cleared goes away as in a toy that is shaken.
    const SHAKES: bool = false;

    /// Draws what is around the first words, and says where they go.
    fn welcome(canvas: &mut Canvas<'_>) -> Area {
        canvas.area()
    }
}

const ENDS: &str = ".bmp";
/// The drawing that goes on the next time: a picture, and then the name of the file that it was opened from.
const KEPT: &str = "unfinished.sketch";
/// Milliseconds for each step of a picture that is shaken.
const SHAKE: u32 = 80;
/// For how long "Saved" is there, in milliseconds.
const LOOK: u32 = 1_200;

pub struct Sketch<K> {
    board: Board,
    /// The picture on the card that this is.
    file: Option<Line>,
    /// What was there before the last thing that was drawn, cleared or opened.
    before: Option<(Grid, Option<Line>)>,
    screen: Screen,
    /// Whether the card has the drawing as it is.
    is_kept: bool,
    /// Why it does not.
    trouble: Option<Trouble>,
    kind: PhantomData<K>,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is one of it")]
enum Screen {
    /// An empty picture, and how to draw on it.
    Welcome,
    Board,
    Shaken {
        step: usize,
        /// When the next one comes.
        next: u32,
    },
    Menu {
        selected: usize,
    },
    Saved {
        until: u32,
    },
    Problem(Fault),
    /// The picture is not in the file of this name yet.
    NotSaved(Trouble, Line),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Save,
    Open,
    Undo,
    Tool,
    Clear,
    /// The card does not have the drawing for the next time.
    NotSaved(Trouble),
}

impl<K: Kind> Sketch<K> {
    pub const fn board(&self) -> &Board {
        &self.board
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<K> {
        let is_empty = self.board.grid.is_empty();
        [
            Some(Entry::GoOn),
            // Before the others, because it has to be in sight: the next Back closes the app.
            self.trouble.map(Entry::NotSaved),
            (!is_empty).then_some(Entry::Save),
            Some(Entry::Open),
            self.before.is_some().then_some(Entry::Undo),
            Some(Entry::Tool),
            (!is_empty).then_some(Entry::Clear),
        ]
        .into_iter()
        .flatten()
    }

    /// Puts another picture on the board. The one that was there comes back with Undo.
    fn put(&mut self, grid: Grid, file: Option<Line>) {
        let old = (self.board.put(grid), core::mem::replace(&mut self.file, file));
        (self.before, self.is_kept) = (Some(old), false);
    }

    fn draw(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        // On a paper that was just cleared, Undo still brings back what was cleared.
        if self.board.begins(touch) && (!self.board.grid.is_empty() || self.before.is_none()) {
            self.before = Some((self.board.grid.clone(), self.file.clone()));
        }
        let did = self.board.touch(touch);
        self.is_kept &= matches!(did, Did::Nothing | Did::Lifted) || did == Did::Moved && !self.board.is_down;
        let notes = match did {
            Did::Nothing => return Change::Stay,
            Did::Moved | Did::Dot => return Change::Moved,
            Did::Lowered => K::LOWERED,
            Did::Lifted => K::LIFTED,
        };
        if !notes.is_empty() {
            with.sound.play(notes);
        }
        Change::Felt
    }

    /// The light goes with the pencil, and out while the person looks at something else than the paper.
    fn lit(&self, change: Change, with: &mut With<'_>) -> Change {
        if let Some(color) = K::LIGHT {
            let draws = self.board.is_down && matches!(self.screen, Screen::Board);
            with.device.light(draws.then_some(Glow::new(color)));
        }
        change
    }

    /// Where the next Back closes the app.
    fn open_menu(&mut self, with: &mut With<'_>) {
        self.keep(with.files);
        self.screen = Screen::Menu { selected: 0 };
    }

    fn return_to_board(&mut self) -> Change {
        self.screen = Screen::Board;
        Change::Returned
    }

    /// Leaves the drawing on the card for the next time.
    fn keep(&mut self, files: &mut dyn Files) {
        if self.is_kept {
            return;
        }
        let kept = if self.board.grid.is_empty() {
            match files.delete(KEPT) {
                Err(Trouble::Gone) => Ok(()),
                deleted => deleted,
            }
        } else {
            let file = self.file.as_ref().map_or("", Line::as_str);
            picture::save(files, KEPT, Over::Itself, &self.board.grid, file)
        };
        (self.is_kept, self.trouble) = (kept.is_ok(), kept.err());
    }

    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        self.screen = match picture::read(with.files, file, K::CELL) {
            Ok(grid) => {
                // One from another folder is saved in the folder of the app, so nothing there changes.
                let own = (!file.starts_with('/')).then(|| Line::from_format(format_args!("{file}")));
                self.put(grid, own);
                Screen::Board
            }
            Err(fault) => Screen::Problem(fault),
        };
        Change::Opened
    }

    fn save_as(&mut self, name: Line, with: &mut With<'_>) -> Change {
        self.screen = match self.save(name.as_str(), with.files) {
            Ok(()) => Screen::Saved { until: with.now.wrapping_add(LOOK) },
            Err(trouble) => Screen::NotSaved(trouble, name),
        };
        Change::Opened
    }

    /// With another name it is another picture, and the first one stays as it was.
    fn save(&mut self, name: &str, files: &mut dyn Files) -> Result<(), Trouble> {
        let file = file_named(name, ENDS, self.file.as_ref())?;
        let own = self.file.as_ref().filter(|own| is_same_name(own.as_str(), file.as_str()));
        if let Some(old) = own.filter(|own| **own != file) {
            files.rename(old.as_str(), file.as_str())?;
        }
        let over = if own.is_some() { Over::Itself } else { Over::Nothing };
        picture::save(files, file.as_str(), over, &self.board.grid, "")?;
        (self.file, self.is_kept) = (Some(file), false);
        Ok(())
    }

    fn choose(&mut self, entry: Entry, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match entry {
            Entry::GoOn => self.return_to_board(),
            Entry::Save => {
                let name = self.file.as_ref().map_or("", |file| name_of(file.as_str(), ENDS));
                let name = Line::from_format(format_args!("{name}"));
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: self.file.clone() })
            }
            Entry::Open => Change::Ask(Ask::File { title: words.open, ends: ENDS, empty: words.none_yet }),
            Entry::Undo => {
                if let Some((grid, file)) = self.before.take() {
                    self.put(grid, file);
                }
                self.return_to_board()
            }
            Entry::Tool => {
                self.board.erases = !self.board.erases;
                self.return_to_board()
            }
            Entry::Clear => {
                self.put(Grid::new(K::CELL, Shape::of(with.turn)), None);
                self.screen = if K::SHAKES {
                    Screen::Shaken { step: 0, next: with.now.wrapping_add(SHAKE) }
                } else {
                    Screen::Board
                };
                Change::Opened
            }
            Entry::NotSaved(_) => {
                self.keep(with.files);
                NotSaved::tried_again(self.trouble.is_none())
            }
        }
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(entry) = self.entries().nth(at) else { return };
            show(match entry {
                Entry::GoOn => Row::of(Action::press(words.go_on)),
                Entry::Save => Row::of(Action::press(words.save)),
                Entry::Open => Row::of(Action::press(words.open)),
                Entry::Undo => Row::of(Action::press(words.undo)),
                Entry::Tool => Row::of(Action::press(if self.board.erases { words.pencil } else { words.eraser })),
                Entry::Clear => Row::of(Action::press(words.clear)),
                Entry::NotSaved(trouble) => NotSaved::Card(trouble).row(language),
            });
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(*K::ABOUT.name.of(language), Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words, language: Language) -> Line {
        let Board { x, y, is_down, .. } = self.board;
        let pencil = if is_down { words.pencil_down } else { words.pencil_up };
        Line::from_format(format_args!("{}, {}, {}, {pencil}", K::ABOUT.name.of(language), x + 1, y + 1))
    }
}

impl<K: Kind> App for Sketch<K> {
    const ABOUT: About = K::ABOUT;
    const ICON: Option<Drawing<'static>> = Some(K::ICON);
    const SCENES: &'static [Scene] = K::SCENES;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let empty = Grid::new(K::CELL, Shape::of(with.turn));
        let mut app = Self {
            board: Board::new(empty),
            file: None,
            before: None,
            screen: Screen::Welcome,
            is_kept: true,
            trouble: None,
            kind: PhantomData,
        };
        // With no card, or with something else in that file, it begins with an empty picture.
        if let Ok(grid) = picture::read(with.files, KEPT, K::CELL) {
            app.file = picture::read_more(with.files, KEPT).unwrap_or_default();
            (app.board, app.screen) = (Board::new(grid), Screen::Board);
        }
        if let Some(file) = file {
            app.load(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let picture = |canvas: &mut Canvas<'_>| match (&self.screen, &self.before) {
            (Screen::Welcome, _) => {
                let area = K::welcome(canvas);
                draw_welcome(K::ABOUT.name.of(language), &words.how, area, canvas);
            }
            (Screen::Shaken { step, .. }, Some((old, _))) => draw_shaken(old, *step, canvas),
            _ => draw_board(&self.board, canvas),
        };
        match &self.screen {
            Screen::Welcome | Screen::Board | Screen::Shaken { .. } => {
                show(&View::new(self.title(words, language).as_str(), Content::Drawing(&picture)));
            }
            Screen::Menu { selected } => self.show_menu(*selected, language, show),
            Screen::Saved { .. } => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.saved, body: "", progress: None };
                let name = self.file.as_ref().map_or("", |file| name_of(file.as_str(), ENDS));
                show(&View::new(Name(name), Content::Message(message)));
            }
            Screen::Problem(fault) => {
                show(&View::new(*K::ABOUT.name.of(language), Content::Message(fault.message(language))));
            }
            Screen::NotSaved(trouble, name) => {
                let view = View::new(Name(name.as_str()), Content::Message(trouble.message(language)));
                show(&View { action: Some(try_again(language)), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let change = match &mut self.screen {
            // The end of the key that opened the app.
            Screen::Welcome if matches!(touch, Touch::Release(_)) => Change::Stay,
            Screen::Welcome => {
                // The person may have turned the device since.
                self.board = Board::new(Grid::new(K::CELL, Shape::of(with.turn)));
                self.screen = Screen::Board;
                match self.draw(touch, with) {
                    Change::Stay => Change::Moved,
                    change => change,
                }
            }
            // A key ends it, and draws nothing: it may be the second one of a hurry.
            Screen::Shaken { .. } if matches!(touch, Touch::Press(_)) => self.return_to_board(),
            Screen::Shaken { .. } => Change::Stay,
            Screen::Board => self.draw(touch, with),
            Screen::Menu { selected } => {
                let at = *selected;
                let count = self.entries().count();
                match self.entries().nth(at) {
                    Some(entry) if is_ok => self.choose(entry, with),
                    _ => {
                        self.screen = Screen::Menu { selected: step(at, count, touch) };
                        Change::Moved
                    }
                }
            }
            Screen::Saved { .. } if matches!(touch, Touch::Press(_)) => self.return_to_board(),
            Screen::NotSaved(_, name) if is_ok => {
                let name = name.clone();
                self.save_as(name, with)
            }
            Screen::Saved { .. } | Screen::Problem(_) | Screen::NotSaved(..) => Change::Stay,
        };
        self.lit(change, with)
    }

    /// The first one opens the menu, and the next one closes the app. The drawing is there when it opens again.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        let change = match self.screen {
            Screen::Welcome | Screen::Board | Screen::Shaken { .. } => {
                self.open_menu(with);
                Change::Opened
            }
            Screen::Menu { .. } => return None,
            Screen::Saved { .. } => self.return_to_board(),
            Screen::Problem(_) | Screen::NotSaved(..) => {
                self.open_menu(with);
                Change::Returned
            }
        };
        Some(self.lit(change, with))
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(file.as_str(), with),
            Answer::Name(name) => self.save_as(Line::from_format(format_args!("{name}")), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        match self.screen {
            Screen::Shaken { next, .. } => Some(next),
            Screen::Saved { until } => Some(until),
            Screen::Welcome | Screen::Board | Screen::Menu { .. } | Screen::Problem(_) | Screen::NotSaved(..) => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let change = match &mut self.screen {
            Screen::Shaken { step, next } if *step + 1 < STEPS => {
                (*step, *next) = (*step + 1, with.now.wrapping_add(SHAKE));
                Change::Progress
            }
            Screen::Shaken { .. } => {
                self.screen = Screen::Board;
                Change::Progress
            }
            Screen::Saved { .. } => self.return_to_board(),
            Screen::Welcome | Screen::Board | Screen::Menu { .. } | Screen::Problem(_) | Screen::NotSaved(..) => {
                Change::Stay
            }
        };
        self.lit(change, with)
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.keep(with.files);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with.files);
    }
}
