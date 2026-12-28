// SPDX-License-Identifier: GPL-3.0-only

//! The files of the SD card: what is in each folder, and all that can be done with a file. The other areas have it do
//! what is the same for every thing on the card: to pick, delete, name and place a file, and to show what is known about
//! it.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

use core::fmt::Write as _;

use oxiflipper_design::{
    Alphabet, Icon, Key, Keyboard, LONGEST, Line, Scroll, Signal, Text, Touch, Typing, leap, step,
};
use oxiflipper_protocol::oxi::{FileRows, JobFound, Operation, ProblemCode, Request};
use oxiflipper_storage::Info;
use oxiflipper_trash::{Kept, Measured, archive_end, is_in, join, split};
use oxiflipper_ui::{
    Answer, Area, Around, Arrival, At, Beside, Both, Card, CardTrouble, Change, Choice, Door, End, Ending, Entry,
    Errand, ErrandKind, Kinds, Lasted, Lasting, Lead, Nature, Pick, Returned, Route, Says, Shown, Sight, Spot, Stays,
    Step, Target, Thing, Title, To, Told, Whole, Wrong,
    settings::{Order, PathShown},
    words::{card, common},
};

mod browser;
mod disks;
mod errands;
mod follow;
mod job;
mod jobs;
mod lent;
mod list;
mod menu;
mod names;
mod reader;
mod rows;
mod scenes;
mod show;
mod work;
mod worker;

pub use disks::Lends;
use errands::Errands;
use job::{Job, Now, State, Task};
use jobs::Jobs;
pub use lent::Options;
use lent::{How, Lent};
use list::{Act, Kind, List, On, Seek};
use menu::Do;
use names::{ending, ends_with, image_of, is_image, is_mod, split_image};
use reader::Reader;
pub use rows::From;
use rows::Row;
use work::{ANSWER, Parts, WORD};
pub use work::{About, Found, Held, Show, Size, Work};
pub use worker::Worker;

const FILES: Both = Both("Files", "Arquivos");
const LIST: Both = Both("All files", "Ver tudo");
const SEE_FILES: Both = Both("Put one in to see your files", "Coloque um para ver arquivos");
const CARD: &str = "/ext";

/// The parts of its code. All of them share one room, so what was read for one is still there for the next.
const BROWSER: u8 = 0;
const ERRANDS: u8 = 1;
const JOBS: u8 = 2;
/// Apart from the other long jobs, because a packed archive needs 32 KB of memory beside the code.
const UNPACKING: u8 = 3;

type Us<'a, 'b> = Around<'a, 'b, Options>;

#[derive(Stays)]
pub struct Files {
    why: Why,
    /// The first screen, from which Back leaves.
    begin: Begin,
    /// The folder whose list is open, or was before a menu came over it.
    folder: Line,
    /// How many folders the person went into. At 0 Back goes to what is under the list.
    depth: usize,
    under: Under,
    /// What the menu and all that comes after it are about.
    path: Line,
    is_folder: bool,
    parts: Parts,
    /// Where it was chosen.
    source: Source,
    /// The row of its menu.
    chosen: Do,
    /// A name to look for in a list.
    mark: Line,
    is_mark_folder: bool,
    /// What the last search was for, and where.
    word: Text<WORD>,
    root: Line,
    order: Order,
    hidden: bool,
    screen: Screen,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
#[derive(Stays)]
enum Why {
    Browse,
    Pick(Pick),
    /// Something of another area, by the name that the person knows.
    Errand {
        name: Line,
    },
    /// A program asked for one thing.
    Program,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Begin {
    List,
    Item,
    Trash,
    Options,
    Find,
}

#[derive(Clone, Copy, Stays)]
enum Under {
    Out,
    /// On this row.
    Trash(usize),
    Results(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Source {
    List,
    /// It is the folder that is open.
    Here,
    Results(usize),
    Trash {
        id: u32,
        row: usize,
    },
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
enum Screen {
    List(List),
    /// Its row is `chosen`.
    Menu,
    Typing {
        naming: Naming,
        keyboard: Keyboard,
        is_saving: bool,
        /// There is no path with room for this name, and the screen says so over the keyboard.
        is_too_long: bool,
        now: Option<Now>,
    },
    /// The new name has another ending.
    Ending {
        name: Line,
        selected: usize,
    },
    /// Something has to be known before the question.
    Weighing,
    Question {
        ask: Ask,
        selected: usize,
    },
    Job(Job),
    Reader(Reader),
    Details(Known),
    Options {
        selected: usize,
    },
    /// Of a new disk.
    Sizes {
        selected: usize,
    },
    /// What the person lent to the computer, which goes on beside this: see [`Options`].
    Lent,
    /// What a program lends, for as long as this is there.
    Lend {
        lent: Lent,
        how: How,
    },
    Note(Note, After),
    /// A program reads.
    Answer {
        about: About,
        from: u32,
        rows: Text<ANSWER>,
        next: u32,
        is_over: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Naming {
    Rename,
    /// It is made on the way to another folder.
    NewFolder(Option<Act>),
    /// The one that it has is taken there.
    New(Act),
    NewDisk {
        megabytes: u32,
    },
    Find,
}

#[derive(Clone, Copy, Stays)]
enum Ask {
    /// It is the login key. After it comes the question.
    Key {
        fits_trash: bool,
    },
    Delete {
        has_something: bool,
    },
    ForGood,
    Empty {
        things: usize,
        bytes: u64,
    },
}

/// All that there is to know about something, as it comes.
#[derive(Default, Stays)]
struct Known {
    scroll: Scroll,
    info: Option<Info>,
    md5: Option<[u8; 16]>,
    measured: Option<Measured>,
    kept: Option<Kept>,
    end: Option<Ending>,
}

/// What a message says when something is not there or does not work.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Note {
    /// The folder.
    Gone,
    FolderNotRead(ProblemCode),
    DoesNotOpen {
        /// There was no room for one more screen.
        is_full: bool,
    },
    /// The one that opens it.
    NoMod,
    NobodyOpens,
    /// One that is on the card, and has more letters than there is room for.
    TooLong,
    /// The file.
    Damaged,
    NotRead(ProblemCode, Reads),
    NotSaved(ProblemCode, Naming),
}

/// What did not get read, and is tried again.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Reads {
    /// To ask before it is deleted.
    ForQuestion,
    Text,
    /// For a program, which asks again itself.
    ForProgram,
}

/// Where a screen leads when it is over.
#[derive(Clone, Copy, Stays)]
enum After {
    Folder(Seek),
    Trash(usize),
    Results(usize),
    Menu,
    Place(Act),
    /// What came of it for whoever asked.
    Out(Outcome),
    Leave,
}

#[derive(Clone, Copy, Stays)]
enum Outcome {
    /// It is at `path` now.
    Path,
    Trashed(u32),
    Deleted,
    NotDone(ProblemCode),
}

/// What OK is on in a list.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
enum Picked {
    /// Ours, before the things.
    Front,
    Thing(ThingAt),
    /// Ours, after the things.
    Last,
}

struct ThingAt {
    name: Line,
    is_folder: bool,
    id: u32,
    /// Among the things.
    row: usize,
}

/// How many folders are over this one on the card.
fn levels(folder: &str) -> usize {
    folder.matches('/').count().saturating_sub(1)
}

/// The names of the storages for a program, and where each is on the card. Momentum moved what was in the memory of the
/// device to a folder too, and gives that one the old name.
const STORAGES: [(&str, &str); 3] = [(CARD, CARD), ("/any", CARD), ("/int", "/ext/.int")];

/// Where on the card a path is that a program gave.
fn on_card(field: &'static str, path: &str) -> Result<Line, Wrong> {
    let path = path.trim_end_matches('/');
    let of = |(name, place)| Some((place, path.strip_prefix(name)?));
    let (place, rest): (&str, &str) = STORAGES.into_iter().find_map(of).ok_or(Wrong::value(field))?;
    let whole = Line::from_format(format_args!("{place}{rest}"));
    let is_whole = whole.as_str().len() == place.len() + rest.len();
    let is_inside = rest.is_empty() || rest.starts_with('/');
    (is_whole && is_inside).then_some(whole).ok_or(Wrong::value(field))
}

/// On the name, before its ending.
fn before_ending(keyboard: Keyboard) -> Keyboard {
    let name = keyboard.text();
    let at = name.chars().count() - ending(name).chars().count();
    keyboard.with_cursor(at)
}

impl Default for Files {
    fn default() -> Self {
        Self {
            why: Why::Browse,
            begin: Begin::List,
            folder: Line::default(),
            depth: 0,
            under: Under::Out,
            path: Line::default(),
            is_folder: false,
            parts: Parts::default(),
            source: Source::List,
            chosen: Do::Open,
            mark: Line::default(),
            is_mark_folder: false,
            word: Text::default(),
            root: Line::default(),
            order: Order::FoldersFirst,
            hidden: false,
            screen: Screen::Menu,
        }
    }
}

impl Files {
    /// The menu and all that comes after it are about this one.
    fn is_about(&mut self, path: &str) {
        self.folder = Line::of(split(path).0);
        self.path = Line::of(path);
        self.parts = names::parts_of(path);
    }

    /// The same for another area.
    fn is_for(&mut self, thing: &Thing) {
        let Thing { path, name, parts } = thing;
        self.is_about(path.as_str());
        (self.why, self.begin) = (Why::Errand { name: name.clone() }, Begin::Item);
        self.parts = parts.clone();
    }

    fn begin_list(&mut self, folder: &str, seek: Seek) {
        self.is_about(folder);
        self.folder = Line::of(folder);
        self.open_list(Kind::Browse, seek);
    }

    fn follow(&mut self, around: &Us<'_, '_>) {
        (self.order, self.hidden) = (around.settings().files.order, around.settings().files.hidden);
    }

    fn is_root(&self) -> bool {
        self.folder.as_str() == CARD
    }

    /// How many rows of ours are before those of the folder.
    fn front(&self, kind: Kind) -> usize {
        match (kind, &self.why) {
            // It is there already.
            (Kind::Place(Act::Move), _) => usize::from(split(self.path.as_str()).0 != self.folder.as_str()),
            (Kind::Place(_), _) => 1,
            (Kind::Pick, Why::Pick(pick)) => usize::from(pick.takes_folder),
            _ => 0,
        }
    }

    fn shows(&self, kind: Kind) -> Show {
        let files = match (kind, &self.why) {
            // An image is a folder too, but there is none in another one.
            (Kind::Place(_), _)
                if image_of(self.path.as_str()).is_none() && split_image(self.folder.as_str()).is_none() =>
            {
                Kinds::new(&[names::IMAGE]).unwrap_or_default()
            }
            (Kind::Place(_), _) => Kinds::none(),
            (Kind::Pick, Why::Pick(pick)) => pick.files.clone(),
            _ => Kinds::new(&[Kinds::ANY]).unwrap_or_default(),
        };
        let without = match (kind, &self.why) {
            (Kind::Place(_), _) if self.is_folder || is_image(self.path.as_str()) => self.path.clone(),
            (Kind::Pick, Why::Pick(pick)) => pick.without.clone(),
            _ => Line::default(),
        };
        Show { order: self.order, hidden: self.hidden, files, without }
    }

    fn reads_folder(&self, kind: Kind, seek: Seek) -> Work {
        let from = match seek {
            Seek::Start => From::Start,
            Seek::End => From::End,
            Seek::Row(row) => From::Row(row),
            Seek::Mark => From::Name { name: self.mark.clone(), is_folder: self.is_mark_folder },
        };
        Work::List { folder: self.folder.clone(), from, show: self.shows(kind) }
    }

    fn open_list(&mut self, kind: Kind, seek: Seek) {
        self.screen = Screen::List(List::new(kind, seek));
    }

    fn mark(&mut self, path: &str, is_folder: bool) {
        (self.mark, self.is_mark_folder) = (Line::of(split(path).1), is_folder);
    }

    /// Opens the folder over this one, on the row of this one.
    fn go_up(&mut self, kind: Kind) -> Step {
        let folder = self.folder.clone();
        self.mark(folder.as_str(), !is_image(folder.as_str()));
        self.folder = Line::of(split(folder.as_str()).0);
        if !matches!(kind, Kind::Place(_)) {
            self.depth = self.depth.saturating_sub(1);
        }
        self.open_list(kind, Seek::Mark);
        Change::Returned.into()
    }

    /// To choose something from the folder over this one. Back still leads out of the first one.
    fn look_above(&mut self) -> Step {
        let step = self.go_up(Kind::Pick);
        if let Why::Pick(pick) = &mut self.why
            && pick.folder.as_str().len() > self.folder.as_str().len()
        {
            pick.folder = self.folder.clone();
        }
        step
    }

    fn enter(&mut self, name: &str, kind: Kind) -> Step {
        match join(self.folder.as_str(), name) {
            Some(folder) => {
                self.folder = folder;
                // The way to another folder leads back to the one where the thing is.
                if !matches!(kind, Kind::Place(_)) {
                    self.depth += 1;
                }
                self.open_list(kind, Seek::Start);
            }
            None => self.screen = Screen::Note(Note::TooLong, self.here(kind)),
        }
        Change::Opened.into()
    }

    /// Another place for the thing is looked for from the folder where it is. What is in an image goes out of it.
    fn begin_place(&mut self, act: Act) {
        let path = self.path.as_str();
        self.folder = Line::of(split(image_of(path).unwrap_or(path)).0);
        self.open_list(Kind::Place(act), Seek::Start);
    }

    /// The same list again.
    fn here(&self, kind: Kind) -> After {
        let row = match &self.screen {
            Screen::List(list) if list.was_there => {
                Some(list.selected.saturating_sub(self.front(kind))).filter(|row| *row > 0)
            }
            _ => None,
        };
        match kind {
            Kind::Browse => After::Folder(row.map_or(Seek::Start, Seek::Row)),
            Kind::Place(act) => After::Place(act),
            Kind::Trash => After::Trash(row.unwrap_or(0)),
            Kind::Results => After::Results(row.unwrap_or(0)),
            Kind::Pick => After::Leave,
        }
    }

    fn take(&mut self, path: Line, is_folder: bool, source: Source) {
        self.parts = if is_folder { Kinds::none() } else { names::parts_of(path.as_str()) };
        (self.path, self.is_folder, self.source) = (path, is_folder, source);
    }

    fn target(&self) -> Target {
        if self.is_folder { Target::Folder(self.path.clone()) } else { Target::File(self.path.clone()) }
    }

    /// From what was done with a thing back to its menu, or out when another area or a program sent it here.
    fn back_to_menu(&mut self) -> Step {
        if !matches!(self.why, Why::Browse) {
            return Step::Leave;
        }
        // The way to another folder went through others.
        self.folder = match self.source {
            Source::Here => self.path.clone(),
            _ => Line::of(split(self.path.as_str()).0),
        };
        self.screen = Screen::Menu;
        Change::Returned.into()
    }

    fn go(&mut self, after: After) -> Step {
        match after {
            After::Folder(seek) => self.open_list(Kind::Browse, seek),
            After::Trash(row) => self.open_list(Kind::Trash, Seek::Row(row)),
            After::Results(row) => self.open_list(Kind::Results, Seek::Row(row)),
            After::Place(act) => self.open_list(Kind::Place(act), Seek::Start),
            After::Menu => return self.back_to_menu(),
            After::Out(_) if matches!(self.why, Why::Program) => return Step::Leave,
            After::Out(outcome) => {
                return Step::Give(match outcome {
                    Outcome::Path => Answer::Path(self.path.clone()),
                    Outcome::Trashed(id) => Answer::Trashed(id),
                    Outcome::Deleted => Answer::Deleted,
                    Outcome::NotDone(code) => Answer::NotDone(code),
                });
            }
            After::Leave => return Step::Leave,
        }
        Change::Returned.into()
    }

    /// The list of the folder where the thing is, on it.
    fn go_to_it(&mut self, under: Under) -> Step {
        let path = self.path.clone();
        self.mark(path.as_str(), self.is_folder);
        self.folder = Line::of(split(path.as_str()).0);
        self.depth = if matches!(under, Under::Out) { levels(self.folder.as_str()) } else { 0 };
        (self.begin, self.under) = (Begin::List, under);
        self.open_list(Kind::Browse, Seek::Mark);
        Change::Opened.into()
    }

    /// The list where the thing was, on what took its place.
    fn go_from_it(&mut self) -> Step {
        match self.source {
            Source::Trash { row, .. } => self.go(After::Trash(row)),
            Source::Results(row) => self.go(After::Results(row)),
            Source::List | Source::Here => {
                let depth = self.depth.saturating_sub(usize::from(self.source == Source::Here));
                let under = self.under;
                let step = self.go_to_it(under);
                self.depth = depth;
                step
            }
        }
    }

    fn no_other_kind(&self, code: ProblemCode) -> After {
        if matches!(self.why, Why::Browse) { After::Menu } else { After::Out(Outcome::NotDone(code)) }
    }

    /// Whether what is on the screen would be written in a disk image.
    pub(crate) fn writes_in_image(&self) -> bool {
        let path = match &self.screen {
            Screen::Job(job) if !job.to.as_str().is_empty() => &job.to,
            Screen::Typing { naming: Naming::NewFolder(_), .. } => return split_image(self.folder.as_str()).is_some(),
            Screen::Note(Note::NotSaved(_, Naming::NewFolder(_)), _) => {
                return split_image(self.folder.as_str()).is_some();
            }
            _ => &self.path,
        };
        image_of(path.as_str()).is_some()
    }

    /// The card is in the way of the screen that is on, which stays as it is under that.
    fn card_trouble(&self, code: ProblemCode) -> Option<CardTrouble> {
        if matches!(code, ProblemCode::Full | ProblemCode::FolderFull) && self.writes_in_image() {
            return None;
        }
        let title = match &self.screen {
            Screen::List(List { kind: Kind::Pick, .. }) if let Why::Pick(pick) = &self.why => pick.title.clone(),
            Screen::List(_) | Screen::Answer { .. } => Title::Ours(FILES.into()),
            _ if self.path.as_str() == CARD => Title::Ours(FILES.into()),
            _ => Title::Theirs(Line::of(self.name())),
        };
        Some(CardTrouble::of(code)?.titled(title).saying(SEE_FILES))
    }

    /// Something that has nothing of its own to say about it did not work.
    fn fail(&mut self, code: ProblemCode, note: Note, after: After) -> Step {
        if let Some(trouble) = self.card_trouble(code) {
            return Step::Card(trouble);
        }
        self.screen = Screen::Note(note, after);
        Change::Opened.into()
    }

    /// The end of the name that the person does not see, because another area shows the thing without it.
    fn hidden_end(&self) -> &str {
        let name = split(self.path.as_str()).1;
        match &self.why {
            Why::Errand { .. } => {
                let part = self.parts.all().find(|part| ends_with(name, part));
                part.map_or(ending(name), |part| &name[name.len() - part.len()..])
            }
            _ => "",
        }
    }

    fn type_name(&mut self, naming: Naming, name: &str) {
        let name = name.strip_suffix(self.hidden_end()).unwrap_or(name);
        let keyboard = match naming {
            // A part of a name can have any letter that a name has.
            Naming::Find => Keyboard::new(Alphabet::File, 32).with_text(self.word.as_str()),
            _ => Keyboard::new(Alphabet::File, LONGEST).with_text(name),
        };
        self.screen = match keyboard {
            Some(keyboard) => {
                let keyboard = if naming == Naming::Find { keyboard } else { before_ending(keyboard) };
                Screen::Typing { naming, keyboard, is_saving: false, is_too_long: false, now: None }
            }
            None => Screen::Note(Note::TooLong, self.after_typing(naming)),
        };
    }

    fn stop_typing(&mut self, naming: Naming) -> Step {
        match self.after_typing(naming) {
            After::Menu if self.begin == Begin::Find => Step::Leave,
            After::Out(_) => Step::Leave,
            after => self.go(after),
        }
    }

    fn after_typing(&self, naming: Naming) -> After {
        match naming {
            Naming::NewFolder(Some(act)) | Naming::New(act) => After::Place(act),
            Naming::Rename => self.no_other_kind(ProblemCode::TooLong),
            Naming::NewFolder(None) | Naming::NewDisk { .. } | Naming::Find => After::Menu,
        }
    }

    fn begin_job(&mut self, task: Task, to: Line, around: &mut Us<'_, '_>) -> Step {
        let favorite = around.favorites().row(&self.target()).map(|row| row as u32);
        self.screen = Screen::Job(Job { favorite, ..Job::new(task, to) });
        Change::Opened.into()
    }

    /// The other keys than OK and Back in a list.
    fn move_in_list(&mut self, touch: Touch) -> Step {
        let Screen::List(List { kind, .. }) = self.screen else { return Change::Stay.into() };
        let front = self.front(kind);
        let Screen::List(list) = &mut self.screen else { return Change::Stay.into() };
        // There is no list to go through before all of it is in order.
        if !list.was_there && !list.is_searching() {
            return Change::Stay.into();
        }
        let before = list.selected;
        list.selected = leap(before, list.count(front), touch);
        list.look(front);
        if list.selected == before { Change::Stay } else { Change::Moved }.into()
    }

    /// Nothing while the row is still on its way.
    fn picked(&self) -> Option<(Kind, Picked)> {
        let Screen::List(list) = &self.screen else { return None };
        let front = self.front(list.kind);
        let picked = match list.on(front, list.selected) {
            On::Unread => return None,
            On::Front => Picked::Front,
            On::Thing(Row { name, is_folder, id }) => {
                Picked::Thing(ThingAt { name: Line::of(name), is_folder, id, row: list.selected - front })
            }
            On::Last => Picked::Last,
        };
        Some((list.kind, picked))
    }

    /// `typed` gets the name once the person is done with it.
    fn touch_keyboard(
        &mut self,
        touch: Touch,
        is_ok: bool,
        around: &mut Us<'_, '_>,
        typed: impl FnOnce(&mut Self, Naming, Line, &mut Us<'_, '_>) -> Step,
    ) -> Step {
        let Screen::Typing { naming, keyboard, is_saving: false, is_too_long, .. } = &mut self.screen else {
            return Change::Stay.into();
        };
        let naming = *naming;
        if *is_too_long {
            // Back to the name, which is still there.
            let is_seen = is_ok || touch == Touch::Press(Key::Back);
            *is_too_long = !is_seen;
            return if is_seen { Change::Returned } else { Change::Stay }.into();
        }
        match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
            Typing::Going => Change::Moved.into(),
            Typing::Left => self.stop_typing(naming),
            Typing::Saved => {
                let name = Line::of(keyboard.text());
                typed(self, naming, name, around)
            }
        }
    }

    fn hear_list(&mut self, told: Told<Found>) -> Step {
        let is_root = self.is_root();
        let Screen::List(list) = &mut self.screen else { return Change::Stay.into() };
        let (kind, seek) = (list.kind, list.seek);
        let is_search = kind == Kind::Results && seek == Some(Seek::Start);
        match told {
            Told::Progress { done, .. } => {
                list.seen = done;
                Change::Progress.into()
            }
            Told::Found(found) => if list.hear(found) { Change::Moved } else { Change::Stay }.into(),
            Told::Over(Ending::Done) => {
                let front = self.front(kind);
                let Screen::List(list) = &mut self.screen else { return Change::Stay.into() };
                match list.is_over(front) {
                    true => Change::Opened.into(),
                    false if is_search => Change::Heard(Signal::Done).into(),
                    false => Change::Stay.into(),
                }
            }
            // The card says that it is a file, so its folder is meant.
            Told::Over(Ending::Failed(ProblemCode::Unsupported)) if !is_root => {
                let step = self.go_up(kind);
                self.is_mark_folder = false;
                step
            }
            Told::Over(Ending::Failed(code)) if is_search => {
                list.failed = Some(code);
                if let Some(trouble) = self.card_trouble(code) {
                    return Step::Card(trouble);
                }
                self.keep_what_was_found();
                Change::Heard(Signal::Failed).into()
            }
            Told::Over(Ending::Failed(ProblemCode::NotFound))
                if matches!(kind, Kind::Pick | Kind::Place(_)) && !is_root =>
            {
                // The person begins in the nearest folder that is there.
                self.look_above()
            }
            Told::Over(Ending::Failed(code)) => {
                let note = if code == ProblemCode::NotFound { Note::Gone } else { Note::FolderNotRead(code) };
                let after = match kind {
                    // The folder around it can be read.
                    Kind::Place(act) if note != Note::Gone && !is_root => After::Place(act),
                    _ => After::Leave,
                };
                self.fail(code, note, after)
            }
            Told::Over(Ending::Stopped) => Change::Stay.into(),
        }
    }

    /// The search is over before its end.
    fn keep_what_was_found(&mut self) {
        if let Screen::List(list) = &mut self.screen {
            (list.seek, list.was_there) = (None, true);
        }
    }

    fn touch_note(&mut self, note: Note, after: After, touch: Touch, is_ok: bool) -> Step {
        if touch == Touch::Press(Key::Back) {
            return match after {
                After::Place(act) if matches!(note, Note::FolderNotRead(_)) => self.go_up(Kind::Place(act)),
                After::Leave if matches!(note, Note::FolderNotRead(_)) && self.depth > 0 && !self.is_root() => {
                    self.go_up(Kind::Browse)
                }
                after => self.go(after),
            };
        }
        match note {
            Note::Gone if is_ok => {
                let (order, hidden) = (self.order, self.hidden);
                *self = Self { order, hidden, ..Self::default() };
                self.begin_list(CARD, Seek::Start);
                Change::Opened.into()
            }
            Note::Damaged if is_ok => {
                self.screen = Screen::Weighing;
                Change::Opened.into()
            }
            Note::NotRead(code, reads) if is_ok && code != ProblemCode::NotFound && reads != Reads::ForProgram => {
                self.screen = match reads {
                    Reads::Text => Screen::Reader(Reader::default()),
                    _ => Screen::Weighing,
                };
                Change::Opened.into()
            }
            Note::NoMod if is_ok => Step::Go(Route::to("update.repair")),
            Note::NotSaved(_, naming) if is_ok => {
                let name = Line::of(if naming == Naming::Rename { split(self.path.as_str()).1 } else { "" });
                self.type_name(naming, name.as_str());
                Change::Opened.into()
            }
            // What only says something is closed as with Back.
            _ if is_ok => self.touch_note(note, after, Touch::Press(Key::Back), false),
            _ => Change::Stay.into(),
        }
    }

    fn job(&self) -> Option<&Job> {
        if let Screen::Job(job) = &self.screen { Some(job) } else { None }
    }
}

/// The same path, when all of it fits in a [`Line`].
fn is_whole(path: &str) -> Option<&str> {
    Line::whole(path).map(|_| path)
}

impl Files {
    /// What a program wants to know, or lent.
    fn tells(&mut self, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), Wrong> {
        let (about, from) = match request {
            Request::FileFind(request) => {
                let folder = on_card("folder", if request.folder.is_empty() { CARD } else { request.folder })?;
                let word = Text::whole(request.text).filter(|word| !word.as_str().is_empty());
                (About::Find { word: word.ok_or(Wrong::value("text"))?, folder }, request.from)
            }
            Request::FileTree(request) => {
                (About::Tree { folder: on_card("folder", request.folder)?, depth: request.depth }, request.from)
            }
            Request::TrashList(request) => (About::Trash, request.from),
            Request::DiskLend(request) => {
                let path = disks::path_of(request.path)?;
                if around.is_on(Beside::Disk) || around.is_at_work(Beside::Disk) {
                    return Err(ProblemCode::Busy.into());
                }
                self.is_about(path.as_str());
                (self.why, self.begin) = (Why::Program, Begin::Item);
                self.screen = Screen::Lend { lent: Lent::new(path, request.read_only), how: How::Here };
                return Ok(());
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        };
        self.follow(around);
        self.is_about(CARD);
        (self.why, self.begin) = (Why::Program, Begin::Item);
        self.screen = Screen::Answer { about, from, rows: Text::default(), next: 0, is_over: false };
        Ok(())
    }
}

impl Area for Files {
    const CARD: Card = Card {
        name: "files",
        title: FILES,
        icon: Icon::Folder,
        is_in_menu: true,
        entries: &[
            Entry { name: "list", words: LIST },
            Entry { name: "find", words: Both("Find a file", "Procurar arquivo") },
            Entry { name: "trash", words: Both("Trash", "Lixeira") },
            Entry { name: "options", words: Both("File list", "Lista de arquivos") },
        ],
        files: &[],
        operations: &[
            Operation::FileFind,
            Operation::FileTree,
            Operation::FileCopy,
            Operation::FileMove,
            Operation::FileUnpack,
            Operation::FileDelete,
            Operation::TrashList,
            Operation::TrashRestore,
            Operation::TrashEmpty,
            Operation::FilePack,
            Operation::DiskLend,
            Operation::DiskMake,
        ],
        guests: &[&lent::NOTICE],
    };
    const PARTS: u8 = 4;
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Errand(ErrandKind::Details), BROWSER),
        (Lead::Errand(ErrandKind::Pick), ERRANDS),
        (Lead::Errand(ErrandKind::Delete), ERRANDS),
        (Lead::Errand(ErrandKind::Name), ERRANDS),
        (Lead::Errand(ErrandKind::Place), ERRANDS),
        (Lead::Operation(Operation::FileDelete), ERRANDS),
        (Lead::Operation(Operation::TrashEmpty), ERRANDS),
        (Lead::Operation(Operation::FileCopy), JOBS),
        (Lead::Operation(Operation::FileMove), JOBS),
        (Lead::Operation(Operation::FilePack), JOBS),
        (Lead::Operation(Operation::TrashRestore), JOBS),
        (Lead::Operation(Operation::DiskMake), JOBS),
        (Lead::Operation(Operation::FileUnpack), UNPACKING),
    ];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        match &self.screen {
            Screen::List(List { kind: Kind::Pick | Kind::Place(_), .. })
            | Screen::Typing {
                naming: Naming::Rename | Naming::NewFolder(_) | Naming::New(_) | Naming::NewDisk { .. },
                ..
            }
            | Screen::Ending { .. }
            | Screen::Weighing
            | Screen::Question { .. }
            | Screen::Note(Note::NotSaved(..), _)
            | Screen::Note(_, After::Place(_) | After::Out(_)) => ERRANDS,
            Screen::Note(..) if matches!(self.why, Why::Pick(_) | Why::Errand { .. }) => ERRANDS,
            Screen::Job(job) => match job.task {
                Task::Unpack => UNPACKING,
                // A program can ask for more than another name.
                Task::Move { .. } if matches!(self.why, Why::Program) => JOBS,
                Task::Copy
                | Task::Move { is_copy: true, .. }
                | Task::Pack
                | Task::MakeDisk { .. }
                | Task::Restore(_) => JOBS,
                Task::Move { .. } | Task::Rename | Task::ToTrash | Task::Delete | Task::Remove(_) | Task::Empty => {
                    ERRANDS
                }
            },
            Screen::List(_)
            | Screen::Typing { .. }
            | Screen::Menu
            | Screen::Reader(_)
            | Screen::Details(_)
            | Screen::Options { .. }
            | Screen::Sizes { .. }
            | Screen::Lent
            | Screen::Lend { .. }
            | Screen::Note(..)
            | Screen::Answer { .. } => BROWSER,
        }
    }

    /// The methods below are of the first part.
    fn code(part: u8) -> &'static dyn Door<Self> {
        match part {
            BROWSER => &Whole,
            ERRANDS => &Errands,
            _ => &Jobs,
        }
    }

    fn open(&mut self, to: To<'_>, around: &mut Us<'_, '_>) -> Option<()> {
        self.follow(around);
        match to {
            To::Screen(At { entry: "" | "list", about, row }) => {
                let folder = if about.is_empty() { CARD } else { is_whole(about.trim_end_matches('/'))? };
                self.begin_list(folder, row.map_or(Seek::Start, Seek::Row));
                // A place that somebody marked is all there is to go back from. One with a row is where the person was.
                self.depth = if row.is_some() { levels(folder) } else { 0 };
            }
            To::Screen(At { entry: "item", about, .. }) if !about.is_empty() => {
                self.is_about(is_whole(about)?);
                self.begin = Begin::Item;
            }
            To::Screen(At { entry: "lent", .. }) => {
                self.is_about(around.options.lent.as_ref()?.path.as_str());
                (self.begin, self.screen) = (Begin::Item, Screen::Lent);
            }
            To::Screen(At { entry: "trash", row, .. }) => {
                self.begin_list(CARD, Seek::Start);
                self.open_list(Kind::Trash, row.map_or(Seek::Start, Seek::Row));
                self.begin = Begin::Trash;
            }
            To::Screen(At { entry: "options", row, .. }) => {
                self.begin_list(CARD, Seek::Start);
                self.screen = Screen::Options { selected: row.unwrap_or(0).min(3) };
                self.begin = Begin::Options;
            }
            To::Screen(At { entry: "find", about, .. }) => {
                self.begin_list(if about.is_empty() { CARD } else { is_whole(about)? }, Seek::Start);
                self.type_name(Naming::Find, "");
                self.begin = Begin::Find;
            }
            To::Errand(Errand::Details(thing)) => {
                self.is_for(thing);
                self.screen = Screen::Details(Known::default());
            }
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(_) => return None,
        }
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            Screen::List(list) if list.is_searching() => Says::Signal(Signal::Working),
            Screen::Answer { is_over: false, .. } | Screen::Typing { is_saving: true, .. } => {
                Says::Signal(Signal::Working)
            }
            Screen::Answer { .. } => Says::Signal(Signal::Done),
            Screen::Job(job) => match job.state {
                State::Going { .. } => Says::Signal(Signal::Working),
                State::Waiting => Says::Signal(Signal::Waiting),
                State::Stopped | State::InBoth => Says::Nothing,
                State::Done => Says::Signal(Signal::Done),
                State::Failed(_) => Says::Signal(Signal::Failed),
            },
            Screen::Note(..) | Screen::Typing { is_too_long: true, .. } => Says::Signal(Signal::Failed),
            Screen::Lend { lent, how } => lent.says(*how),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
            Screen::Job(Job { state: State::Done, .. }) | Screen::Answer { is_over: true, .. } => {
                Some(End::Screen(1000))
            }
            _ => None,
        };
        // Nobody looks at the Flipper while the computer has the disk.
        let is_lent = matches!(self.screen, Screen::Lend { .. });
        let is_awaited = says == Says::Signal(Signal::Working) && !is_lent;
        Nature { says, end, is_awaited, stays_open: is_lent, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        self.follow(around);
        let is_back = touch == Touch::Press(Key::Back);
        match &mut self.screen {
            Screen::Typing { .. } => self.touch_word(touch, is_ok, around),
            Screen::Note(note, after) => {
                let (note, after) = (*note, *after);
                self.touch_note(note, after, touch, is_ok)
            }
            Screen::List(list) if is_back => {
                let kind = list.kind;
                self.back_from_list(kind)
            }
            Screen::Menu if is_back => self.back_from_menu(),
            Screen::Lent => self.touch_lent(is_ok, is_back, around),
            Screen::Lend { .. } if is_back => Step::Leave,
            Screen::Options { .. } if is_back && self.begin == Begin::Options => Step::Leave,
            Screen::Answer { .. } if is_back => Step::Leave,
            _ if is_back => self.back_to_menu(),
            // What came up with a key goes with it.
            _ if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Change::Stay.into(),
            // What can be done here is far below in a long list.
            Screen::List(_) if touch == Touch::Hold(Key::Ok) => self.look_at_folder(),
            Screen::List(_) if is_ok => self.choose(),
            Screen::List(_) => self.move_in_list(touch),
            Screen::Menu => self.touch_menu(touch, is_ok, around),
            Screen::Options { .. } => self.touch_options(touch, is_ok, around),
            Screen::Sizes { .. } => self.touch_sizes(touch, is_ok),
            // There is nothing in it.
            Screen::Reader(Reader { length: Some(0), .. }) if is_ok => self.back_to_menu(),
            Screen::Reader(reader) => {
                if is_ok {
                    reader.is_hex = reader.is_hex.map(|is_hex| !is_hex);
                    return Change::Keys.into();
                }
                reader.halted = None;
                reader.scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::Details(known) => {
                known.scroll.touch(touch);
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Us<'_, '_>) -> Step {
        Step::Leave
    }

    fn stop(&mut self, around: &mut Us<'_, '_>) -> Step {
        match &mut self.screen {
            Screen::List(list) if list.is_searching() => {
                self.keep_what_was_found();
                Change::Returned.into()
            }
            Screen::List(list) if list.was_there => {
                list.seek = None;
                Change::Stay.into()
            }
            // There is nothing to read yet.
            Screen::Reader(Reader { is_hex: None, .. }) | Screen::Details(Known { info: None, .. }) => {
                self.back_to_menu()
            }
            Screen::Lend { lent, .. } => {
                lent.stop(Ending::Stopped, around.now);
                Change::Opened.into()
            }
            Screen::Reader(reader) => {
                reader.halted = Some(ProblemCode::Stopped);
                Change::Stay.into()
            }
            Screen::Details(known) => {
                known.end = Some(Ending::Stopped);
                Change::Stay.into()
            }
            _ => Step::Leave,
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::List(list) => Some(match (list.kind, list.seek?) {
                (Kind::Trash, seek) => Work::Trash { row: if let Seek::Row(row) = seek { row } else { 0 } },
                (Kind::Results, Seek::Start) => {
                    Work::Find { word: self.word.clone(), folder: self.root.clone(), hidden: self.hidden }
                }
                (Kind::Results, _) => Work::FoundAgain,
                (kind, seek) => self.reads_folder(kind, seek),
            }),
            Screen::Reader(reader) => reader.work(&self.path),
            Screen::Details(Known { end: None, .. }) => {
                let id = if let Source::Trash { id, .. } = self.source { Some(id) } else { None };
                Some(Work::Details { path: self.path.clone(), id })
            }
            Screen::Lend { lent, how: How::Here } if lent.over().is_none() => Some(lent.work()),
            Screen::Answer { about, from, is_over: false, .. } => {
                Some(Work::Answer { about: about.clone(), from: *from })
            }
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        match (&mut self.screen, work) {
            (Screen::List(list), Work::Find { .. } | Work::FoundAgain) => {
                list.rows.clear();
                (list.total, list.is_cut, list.failed) = (0, false, None);
            }
            (Screen::Reader(reader), Work::Read { from, .. }) => reader.begin(*from),
            (Screen::Details(known), _) => {
                (known.info, known.md5, known.measured, known.kept) = (None, None, None, None);
            }
            (Screen::Lend { lent, .. }, _) => lent.begin(),
            (Screen::Answer { rows, next, .. }, _) => (*rows, *next) = (Text::default(), 0),
            _ => {}
        }
    }

    fn lasting(beside: Beside, options: &Options) -> Option<Lasting> {
        options.lent.as_ref().filter(|_| beside == Beside::Disk).map(Lent::lasting)
    }

    fn work_of(lasting: &Lasting) -> Option<Work> {
        let Lasting::Disk { path, is_read_only } = lasting else { return None };
        Some(Work::Lend { path: path.clone(), is_read_only: *is_read_only })
    }

    fn found_of(lasted: Lasted) -> Option<Found> {
        match lasted {
            Lasted::Disk(state) => Some(Found::Lent(state)),
            Lasted::Cable(user) => Some(Found::Cable(user)),
            Lasted::Supply(_) => None,
        }
    }

    fn lasted_of(found: &Found) -> Option<Lasted> {
        match found {
            Found::Lent(state) => Some(Lasted::Disk(*state)),
            Found::Cable(user) => Some(Lasted::Cable(user.clone())),
            _ => None,
        }
    }

    fn lasted(lasting: &Lasting, told: Told<&Found>, options: &mut Options, now: u32) -> Option<Arrival> {
        // One that is still ending is not the one that the person wants now.
        let lent = options.lent.as_mut().filter(|lent| lent.lasting() == *lasting)?;
        lent.hear(told, now);
        lent.news()
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        if let Work::Lend { .. } = work {
            return self.hear_lent(told, around);
        }
        match (&mut self.screen, told) {
            (Screen::List(_), told) => self.hear_list(told),
            (Screen::Reader(reader), Told::Found(Found::Length(length))) => {
                reader.length = Some(length);
                Change::Stay.into()
            }
            (Screen::Reader(reader), Told::Found(Found::Bytes { at, bytes, count })) => {
                reader.hear(at, &bytes[..usize::from(count).min(bytes.len())]);
                Change::Stay.into()
            }
            (Screen::Reader(reader), Told::Over(Ending::Done)) => {
                let is_first = reader.is_hex.is_none();
                reader.is_over();
                if is_first { Change::Opened } else { Change::Stay }.into()
            }
            (Screen::Reader(_), Told::Over(Ending::Failed(code))) => {
                let note = if code == ProblemCode::Damaged { Note::Damaged } else { Note::NotRead(code, Reads::Text) };
                self.fail(code, note, After::Menu)
            }
            (Screen::Details(known), Told::Found(found)) => {
                match found {
                    Found::Info(info) => known.info = Some(info),
                    Found::Md5(md5) => known.md5 = Some(md5),
                    Found::Measured(measured) => known.measured = Some(measured),
                    Found::Kept(kept) => known.kept = Some(kept),
                    _ => {}
                }
                Change::Progress.into()
            }
            (Screen::Details(_), Told::Over(ending)) => {
                if let Ending::Failed(code) = ending
                    && let Some(trouble) = self.card_trouble(code)
                {
                    return Step::Card(trouble);
                }
                if let Screen::Details(known) = &mut self.screen {
                    known.end = Some(ending);
                }
                Change::Stay.into()
            }
            (Screen::Answer { rows, .. }, Told::Found(Found::Told { path, when, size, id })) => {
                let line = if rows.as_str().is_empty() { "" } else { "\n" };
                let _ = write!(rows, "{line}{}", work::told(path.as_str(), when, size, id).as_str());
                Change::Progress.into()
            }
            (Screen::Answer { next, .. }, Told::Found(Found::Next(from))) => {
                *next = from;
                Change::Stay.into()
            }
            (Screen::Answer { is_over, .. }, Told::Over(Ending::Done)) => {
                *is_over = true;
                Change::Opened.into()
            }
            (Screen::Answer { .. }, Told::Over(Ending::Failed(code))) => {
                self.fail(code, Note::NotRead(code, Reads::ForProgram), After::Leave)
            }
            _ => Change::Stay.into(),
        }
    }

    fn again(&mut self, _: &mut Us<'_, '_>) -> Step {
        match &mut self.screen {
            Screen::Typing { is_saving, .. } => *is_saving = true,
            Screen::Job(job) => job.state = State::BEGINS,
            _ => {}
        }
        Change::Opened.into()
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Us<'_, '_>) -> Step {
        self.follow(around);
        match (with, &self.screen) {
            (Returned::Answer(Answer::Trashed(_) | Answer::Deleted), Screen::Menu) => {
                let _ = around.favorites().remove(&self.target());
                self.go_from_it()
            }
            // Nobody there knows it as a mod, so it is a file like others.
            (Returned::Answer(Answer::NotDone(_)) | Returned::NotOpened(ProblemCode::NotFound), Screen::Menu)
                if self.chosen == Do::Delete =>
            {
                self.screen = Screen::Weighing;
                Change::Opened.into()
            }
            (Returned::NotOpened(code), screen) => {
                let of_mod = names::kind_of(self.path.as_str()).and_then(|kind| kind.of_mod);
                let note = match (code, of_mod) {
                    (ProblemCode::NotFound, Some(_)) if self.chosen == Do::Open => Note::NoMod,
                    (ProblemCode::NotFound, _) if matches!(self.chosen, Do::Open | Do::OpenWith) => Note::NobodyOpens,
                    _ => Note::DoesNotOpen { is_full: code == ProblemCode::TooManyOpen },
                };
                let after = if let Screen::Note(_, after) = screen { *after } else { After::Menu };
                self.screen = Screen::Note(note, after);
                Change::Opened.into()
            }
            _ => Change::Returned.into(),
        }
    }

    fn retreat(&mut self, _: &mut Us<'_, '_>) -> bool {
        let step = match &self.screen {
            Screen::Job(job) => self.go(self.after_no(job.task, ProblemCode::StoppedByPerson)),
            Screen::Typing { naming, .. } => self.stop_typing(*naming),
            Screen::Note(_, after) => self.go(*after),
            Screen::List(List { kind: Kind::Pick | Kind::Place(_), .. }) | Screen::Ending { .. } | Screen::Weighing => {
                self.back_to_menu()
            }
            Screen::Question { .. } => self.keep(),
            Screen::Sizes { .. } | Screen::Lent => self.back_to_menu(),
            // What led to the lists and to the menu is done.
            Screen::List(_)
            | Screen::Menu
            | Screen::Reader(_)
            | Screen::Details(_)
            | Screen::Options { .. }
            | Screen::Lend { .. }
            | Screen::Answer { .. } => Step::Leave,
        };
        !matches!(step, Step::Leave)
    }

    fn fold(&self) -> Option<Spot> {
        let Why::Browse = self.why else { return None };
        match &self.screen {
            Screen::List(list) if list.was_there => match list.kind {
                Kind::Browse if matches!(self.under, Under::Out) => {
                    Some(Spot::new("files.list").about(self.folder.clone()).on_row(list.selected))
                }
                Kind::Trash if self.begin == Begin::Trash => Some(Spot::new("files.trash").on_row(list.selected)),
                _ => None,
            },
            Screen::Lent if self.begin == Begin::Item => Some(Spot::new("files.lent")),
            Screen::Menu if self.begin == Begin::Item => Some(Spot::new("files.item").about(self.path.clone())),
            Screen::Options { selected } if self.begin == Begin::Options => {
                Some(Spot::new("files.options").on_row(*selected))
            }
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        matches!(self.screen, Screen::Typing { .. } | Screen::Ending { .. })
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), ProblemCode> {
        self.tells(request, around).map_err(|wrong| around.refuses(wrong))
    }

    fn found(&self) -> JobFound<'_> {
        let (about, rows, next) = match &self.screen {
            Screen::Answer { about, rows, next, .. } => (about, rows, next),
            Screen::Lend { lent, .. } => return JobFound::DiskLend(lent.result()),
            _ => return JobFound::Unknown,
        };
        let rows = FileRows { rows: rows.as_str(), next: *next };
        match about {
            About::Find { .. } => JobFound::FileFind(rows),
            About::Tree { .. } => JobFound::FileTree(rows),
            About::Trash => JobFound::TrashList(rows),
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::each(give);
    }
}
