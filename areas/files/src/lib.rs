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
use oxiflipper_protocol::oxi::{
    DiskMakeResult, FileCopyResult, FileDeleteResult, FileMoveResult, FilePackResult, FileRows, FileUnpackResult,
    JobFound, OnTaken, Operation, ProblemCode, Request, TrashEmptyResult, TrashRestoreResult,
};
use oxiflipper_storage::Info;
use oxiflipper_trash::{Kept, Measured, archive_end, is_in, join, split};
use oxiflipper_ui::{
    Answer, Area, Around, Arrival, At, Beside, Both, Card, CardTrouble, Change, Choice, End, Ending, Entry, Errand,
    ErrandKind, Kinds, Lead, Nature, Pick, Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Target, Thing,
    Title, To, Told,
    options::Number,
    settings::{Order, PathShown},
    words::{card, common},
};

mod disk;
mod disks;
mod follow;
mod job;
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
use job::{Job, Now, State, Task};
pub use lent::Options;
use lent::{How, Lent};
use list::{Act, Kind, List, On, Seek};
use menu::{Do, Menu, Of};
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
    FolderNotRead,
    DoesNotOpen {
        /// There was no room for one more screen.
        is_full: bool,
    },
    /// The one that opens it.
    NoMod,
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

/// How many folders are over this one on the card.
fn levels(folder: &str) -> usize {
    folder.matches('/').count().saturating_sub(1)
}

/// The names of the storages for a program, and where each is on the card. Momentum moved what was in the memory of the
/// device to a folder too, and gives that one the old name.
const STORAGES: [(&str, &str); 3] = [(CARD, CARD), ("/any", CARD), ("/int", "/ext/.int")];

/// Where on the card a path is that a program gave.
fn on_card(path: &str) -> Result<Line, ProblemCode> {
    let path = path.trim_end_matches('/');
    let of = |(name, place)| Some((place, path.strip_prefix(name)?));
    let (place, rest): (&str, &str) = STORAGES.into_iter().find_map(of).ok_or(ProblemCode::Invalid)?;
    let whole = Line::from_format(format_args!("{place}{rest}"));
    let is_whole = whole.as_str().len() == place.len() + rest.len();
    let is_inside = rest.is_empty() || rest.starts_with('/');
    (is_whole && is_inside).then_some(whole).ok_or(ProblemCode::Invalid)
}

/// On the name, before its ending.
fn before_ending(keyboard: Keyboard) -> Keyboard {
    let name = keyboard.text();
    let at = name.chars().count() - ending(name).chars().count();
    keyboard.with_cursor(at)
}

/// `/ext/infrared` of all that is in there, and `/ext/apps_data/findmy` of what is in that one.
fn area_of(folder: &str) -> &str {
    let after = if is_in(folder, "/ext/apps_data") { 3 } else { 2 };
    folder.match_indices('/').nth(after).map_or(folder, |(at, _)| folder.split_at(at).0)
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

    /// What a program reads.
    fn read(&mut self, about: About, from: u32) {
        self.screen = Screen::Answer { about, from, rows: Text::default(), next: 0, is_over: false };
    }

    /// What a program wants done with this one, and where it goes.
    fn do_for_program(
        &mut self,
        path: &str,
        task: Task,
        to: Option<&str>,
        on_taken: OnTaken,
        around: &mut Us<'_, '_>,
    ) -> Result<(), ProblemCode> {
        self.is_about(on_card(path)?.as_str());
        let to = to.map_or(Ok(Line::default()), on_card)?;
        // The card itself is no thing on it.
        if self.path.as_str() == CARD && matches!(task, Task::ToTrash | Task::Delete | Task::Move { .. }) {
            return Err(ProblemCode::Protected);
        }
        let favorite = around.favorites().row(&self.target()).map(|row| row as u32);
        self.screen = Screen::Job(Job { on_taken, favorite, ..Job::new(task, to) });
        Ok(())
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

    /// What can be done with the folder that is open.
    fn open_folder_menu(&mut self, chosen: Do) {
        self.take(self.folder.clone(), true, Source::Here);
        (self.chosen, self.screen) = (chosen, Screen::Menu);
    }

    fn menu(&self, opens: bool, is_favorite: bool) -> Menu {
        let of = match self.source {
            Source::Trash { .. } => Of::InTrash,
            _ if self.is_folder => Of::Folder {
                is_root: self.path.as_str() == CARD,
                is_in_disk: split_image(self.path.as_str()).is_some(),
            },
            _ => {
                let is_archive = archive_end(self.path.as_str()).is_some();
                Of::File { opens, is_archive, is_disk: is_image(self.path.as_str()) }
            }
        };
        // The other areas know nothing of what is in an image.
        Menu::new(of, image_of(self.path.as_str()).is_none().then_some(is_favorite))
    }

    /// Whether an area, or a mod, is there for it.
    fn opens(&self, mut cards: impl Iterator<Item = &'static Card>) -> bool {
        image_of(self.path.as_str()).is_none()
            && (is_image(self.path.as_str())
                || cards.any(|card| card.opens(self.path.as_str()))
                || names::kind_of(self.path.as_str()).is_some_and(|kind| kind.of_mod.is_some()))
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

    fn back_from_menu(&mut self) -> Step {
        if self.begin == Begin::Item {
            return Step::Leave;
        }
        match self.source {
            Source::Here => self.open_list(Kind::Browse, Seek::End),
            Source::List => {
                let path = self.path.clone();
                self.mark(path.as_str(), self.is_folder);
                self.open_list(Kind::Browse, Seek::Mark);
            }
            Source::Results(row) => self.open_list(Kind::Results, Seek::Row(row)),
            Source::Trash { row, .. } => self.open_list(Kind::Trash, Seek::Row(row)),
        }
        Change::Returned.into()
    }

    fn back_from_list(&mut self, kind: Kind) -> Step {
        match kind {
            Kind::Browse if self.depth > 0 && !self.is_root() => return self.go_up(kind),
            Kind::Browse => match self.under {
                Under::Out => return Step::Leave,
                Under::Trash(row) => self.open_list(Kind::Trash, Seek::Row(row)),
                Under::Results(row) => self.open_list(Kind::Results, Seek::Row(row)),
            },
            Kind::Pick => match &self.why {
                Why::Pick(pick) if pick.folder != self.folder && !self.is_root() => return self.go_up(kind),
                _ => return Step::Leave,
            },
            Kind::Place(_) if !self.is_root() => return self.go_up(kind),
            Kind::Place(_) => return self.back_to_menu(),
            Kind::Trash if self.begin == Begin::Trash => return Step::Leave,
            Kind::Trash => {
                (self.folder, self.depth, self.under) = (Line::of(CARD), 0, Under::Out);
                self.open_folder_menu(Do::Trash);
            }
            Kind::Results if self.begin == Begin::Find => return Step::Leave,
            Kind::Results => {
                (self.folder, self.under) = (self.root.clone(), Under::Out);
                self.depth = levels(self.folder.as_str());
                self.open_list(Kind::Browse, Seek::End);
            }
        }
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

    fn after_typing(&self, naming: Naming) -> After {
        match naming {
            Naming::NewFolder(Some(act)) | Naming::New(act) => After::Place(act),
            Naming::Rename => self.no_other_kind(ProblemCode::TooLong),
            Naming::NewFolder(None) | Naming::NewDisk { .. } | Naming::Find => After::Menu,
        }
    }

    /// The whole path for a name that was typed.
    fn typed(&self, naming: Naming, name: &str) -> Option<Line> {
        let (folder, end) = match naming {
            Naming::Rename => (split(self.path.as_str()).0, self.hidden_end()),
            Naming::New(_) => (self.folder.as_str(), self.hidden_end()),
            Naming::NewDisk { .. } if is_image(name) => (self.folder.as_str(), ""),
            Naming::NewDisk { .. } => (self.folder.as_str(), names::IMAGE),
            Naming::NewFolder(_) | Naming::Find => (self.folder.as_str(), ""),
        };
        let name = Line::from_format(format_args!("{name}{end}"));
        join(folder, name.as_str())
    }

    fn begin_job(&mut self, task: Task, to: Line, around: &mut Us<'_, '_>) -> Step {
        let favorite = around.favorites().row(&self.target()).map(|row| row as u32);
        self.screen = Screen::Job(Job { favorite, ..Job::new(task, to) });
        Change::Opened.into()
    }

    fn moves(&self, to: &Line, merges: bool) -> Task {
        Task::Move { merges, is_copy: image_of(self.path.as_str()) != image_of(to.as_str()) }
    }

    /// Puts it in the folder that is open, under this name.
    fn place(&mut self, act: Act, to: Option<Line>, around: &mut Us<'_, '_>) -> Step {
        let Some(to) = to else {
            self.screen = Screen::Note(Note::TooLong, After::Place(act));
            return Change::Opened.into();
        };
        let task = match act {
            Act::Copy => Task::Copy,
            Act::Move => self.moves(&to, false),
            Act::Unpack => Task::Unpack,
        };
        self.begin_job(task, to, around)
    }

    fn touch_list(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::List(list) = &mut self.screen else { return Change::Stay.into() };
        let kind = list.kind;
        if touch == Touch::Hold(Key::Ok) {
            self.open_folder_menu(Do::Find);
            return Change::Opened.into();
        }
        if !is_ok {
            let Screen::List(list) = &self.screen else { return Change::Stay.into() };
            let (front, before) = (self.front(kind), list.selected);
            let Screen::List(list) = &mut self.screen else { return Change::Stay.into() };
            // There is no list to go through before all of it is in order.
            if !list.was_there && !list.is_searching() {
                return Change::Stay.into();
            }
            list.selected = leap(before, list.count(front), touch);
            list.look(front);
            return if list.selected == before { Change::Stay } else { Change::Moved }.into();
        }
        let front = self.front(kind);
        let Screen::List(list) = &self.screen else { return Change::Stay.into() };
        let (selected, total, bytes, failed) = (list.selected, list.total, list.bytes, list.failed);
        let on = list.on(front, selected);
        let thing =
            if let On::Thing(Row { name, is_folder, id }) = on { Some((Line::of(name), is_folder, id)) } else { None };
        let is_last = matches!(on, On::Last);
        if let Some((name, is_folder, id)) = thing {
            let row = selected - front;
            return match kind {
                Kind::Browse | Kind::Pick if is_folder => self.enter(name.as_str(), kind),
                Kind::Place(_) => self.enter(name.as_str(), kind),
                Kind::Pick => match join(self.folder.as_str(), name.as_str()) {
                    Some(path) => Step::Give(Answer::Path(path)),
                    None => {
                        self.screen = Screen::Note(Note::TooLong, After::Leave);
                        Change::Opened.into()
                    }
                },
                Kind::Browse => {
                    let Some(path) = join(self.folder.as_str(), name.as_str()) else {
                        self.screen = Screen::Note(Note::TooLong, After::Folder(Seek::Row(row)));
                        return Change::Opened.into();
                    };
                    self.take(path, false, Source::List);
                    (self.chosen, self.screen) = (Do::Open, Screen::Menu);
                    Change::Opened.into()
                }
                Kind::Results if is_folder => {
                    (self.folder, self.depth, self.under) = (name, 0, Under::Results(row));
                    self.open_list(Kind::Browse, Seek::Start);
                    Change::Opened.into()
                }
                Kind::Results | Kind::Trash => {
                    let source = if kind == Kind::Trash { Source::Trash { id, row } } else { Source::Results(row) };
                    self.take(name, is_folder, source);
                    self.chosen = if kind == Kind::Trash { Do::Restore } else { Do::Open };
                    self.screen = Screen::Menu;
                    Change::Opened.into()
                }
            };
        }
        match kind {
            Kind::Pick if front == 0 => return if self.is_root() { Step::Leave } else { self.look_above() },
            Kind::Pick => return Step::Give(Answer::Folder(self.folder.clone())),
            Kind::Place(act) if is_last => self.type_name(Naming::NewFolder(Some(act)), ""),
            Kind::Place(act) => {
                let name = split(self.path.as_str()).1;
                // An archive goes into a folder with its name.
                let end = archive_end(name).filter(|_| act == Act::Unpack).map_or(0, str::len);
                let to = join(self.folder.as_str(), &name[..name.len() - end]);
                return self.place(act, to, around);
            }
            Kind::Browse => self.open_folder_menu(Do::Find),
            Kind::Trash if total == 0 => return self.back_from_list(kind),
            Kind::Trash => {
                self.take(Line::of(CARD), true, Source::Trash { id: 0, row: selected });
                self.screen = Screen::Question { ask: Ask::Empty { things: total, bytes }, selected: 0 };
            }
            Kind::Results if failed.is_some() => self.open_list(Kind::Results, Seek::Start),
            Kind::Results => {
                self.folder = self.root.clone();
                self.open_folder_menu(Do::Find);
                self.type_name(Naming::Find, "");
            }
        }
        Change::Opened.into()
    }

    fn touch_menu(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let opens = self.opens(around.menu());
        let target = self.target();
        let favorite = around.favorites().row(&target);
        let menu = self.menu(opens, favorite.is_some());
        let row = menu.row(self.chosen);
        let Some(chosen) = menu.get(row) else { return Change::Stay.into() };
        self.chosen = chosen;
        if chosen == Do::Favorite && (is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right))) {
            let is_area = around.menu().any(|card| card.opens(self.path.as_str()));
            let done = match favorite {
                Some(_) => around.favorites().remove(&target).map(|_| ()),
                None => {
                    // What an area opens is a thing of that area there.
                    let target = if is_area && !self.is_folder { Target::Thing(self.path.clone()) } else { target };
                    around.favorites().add(target, None).map(|_| ())
                }
            };
            return if done.is_ok() { Change::Moved } else { Change::Heard(Signal::Failed) }.into();
        }
        if !is_ok {
            self.chosen = menu.get(step(row, menu.count(), touch)).unwrap_or(chosen);
            return if self.chosen == chosen { Change::Stay } else { Change::Moved }.into();
        }
        let name = Line::of(split(self.path.as_str()).1);
        match chosen {
            Do::Open if is_image(self.path.as_str()) => {
                (self.depth, self.under) = match self.source {
                    Source::Results(row) => (0, Under::Results(row)),
                    // Back leads to where it was chosen.
                    _ if self.begin == Begin::Item => (0, Under::Out),
                    _ => (self.depth + 1, self.under),
                };
                self.folder = self.path.clone();
                self.open_list(Kind::Browse, Seek::Start);
            }
            Do::Open => return Step::Go(Route::File(self.path.clone())),
            Do::Reorder => {
                let spot = Spot::new("home.edit.favorites").on_row(favorite.unwrap_or(0));
                return Step::Go(Route::Spot(spot));
            }
            Do::SdCard => return Step::Go(Route::to("settings.card")),
            Do::View => self.screen = Screen::Reader(Reader::default()),
            Do::Unpack | Do::Copy | Do::MoveTo => {
                let act = match chosen {
                    Do::Unpack => Act::Unpack,
                    Do::Copy => Act::Copy,
                    _ => Act::Move,
                };
                self.begin_place(act);
            }
            Do::Find => self.type_name(Naming::Find, ""),
            Do::NewFolder => self.type_name(Naming::NewFolder(None), ""),
            Do::NewDisk => self.screen = Screen::Sizes { selected: disks::FIRST },
            Do::ToComputer => self.lend(around),
            Do::Trash => self.open_list(Kind::Trash, Seek::Start),
            Do::Options => self.screen = Screen::Options { selected: 0 },
            Do::Rename => self.type_name(Naming::Rename, name.as_str()),
            Do::Details => self.screen = Screen::Details(Known::default()),
            Do::Restore | Do::Delete => {
                if let Source::Trash { id, .. } = self.source {
                    if chosen == Do::Restore {
                        return self.begin_job(Task::Restore(id), Line::default(), around);
                    }
                    self.screen = Screen::Question { ask: Ask::ForGood, selected: 0 };
                } else if is_mod(self.path.as_str()) && !self.is_folder {
                    return Step::Go(Route::Errand(Errand::DeleteMod(self.path.clone())));
                } else {
                    self.screen = Screen::Weighing;
                }
            }
            Do::Favorite => {}
        }
        Change::Opened.into()
    }

    fn touch_keyboard(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::Typing { naming, keyboard, is_saving, is_too_long, .. } = &mut self.screen else {
            return Change::Stay.into();
        };
        let naming = *naming;
        if *is_too_long {
            // Back to the name, which is still there.
            let is_seen = is_ok || touch == Touch::Press(Key::Back);
            *is_too_long = !is_seen;
            return if is_seen { Change::Returned } else { Change::Stay }.into();
        }
        if *is_saving {
            return Change::Stay.into();
        }
        match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
            Typing::Going => return Change::Moved.into(),
            Typing::Left => {
                let after = self.after_typing(naming);
                return match after {
                    After::Menu if self.begin == Begin::Find => Step::Leave,
                    After::Out(_) => Step::Leave,
                    after => self.go(after),
                };
            }
            Typing::Saved => {}
        }
        let name = Line::of(keyboard.text());
        if naming == Naming::Find {
            (self.word, self.root) = (Text::of(name.as_str()), self.folder.clone());
            self.open_list(Kind::Results, Seek::Start);
            return Change::Opened.into();
        }
        let Some(path) = self.typed(naming, name.as_str()) else {
            if let Screen::Typing { is_too_long, .. } = &mut self.screen {
                *is_too_long = true;
            }
            return Change::Opened.into();
        };
        match naming {
            Naming::New(act) => return self.place(act, Some(path), around),
            Naming::NewDisk { megabytes } => return self.begin_job(Task::MakeDisk { megabytes }, path, around),
            Naming::Rename if path == self.path => return self.back_to_menu(),
            Naming::Rename if matches!(self.why, Why::Browse) && !self.is_folder && self.has_other_end(&name) => {
                self.screen = Screen::Ending { name, selected: 0 };
                return Change::Opened.into();
            }
            Naming::Rename | Naming::NewFolder(_) | Naming::Find => {}
        }
        if let Screen::Typing { is_saving, .. } = &mut self.screen {
            *is_saving = true;
        }
        Change::Moved.into()
    }

    fn has_other_end(&self, name: &Line) -> bool {
        !ending(name.as_str()).eq_ignore_ascii_case(ending(self.path.as_str()))
    }

    fn touch_question(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::Question { ask, selected } = &mut self.screen else { return Change::Stay.into() };
        let count = match ask {
            Ask::Key { .. } => 1,
            Ask::Delete { .. } => 3,
            Ask::ForGood | Ask::Empty { .. } => 2,
        };
        if !is_ok {
            let before = core::mem::replace(selected, step(*selected, count, touch));
            return if before == *selected { Change::Stay } else { Change::Moved }.into();
        }
        let task = match (*ask, *selected) {
            (Ask::Key { fits_trash }, _) => {
                let ask = if fits_trash { Ask::Delete { has_something: false } } else { Ask::ForGood };
                self.screen = Screen::Question { ask, selected: 0 };
                return Change::Opened.into();
            }
            (_, 0) => return self.keep(),
            (Ask::Delete { .. }, 1) => Task::ToTrash,
            (Ask::Empty { .. }, _) => Task::Empty,
            (Ask::Delete { .. } | Ask::ForGood, _) => match self.source {
                Source::Trash { id, .. } => Task::Remove(id),
                _ => Task::Delete,
            },
        };
        self.begin_job(task, Line::default(), around)
    }

    /// A no to the question.
    fn keep(&mut self) -> Step {
        match (&self.screen, self.source) {
            (Screen::Question { ask: Ask::Empty { .. }, .. }, Source::Trash { row, .. }) => self.go(After::Trash(row)),
            _ => self.back_to_menu(),
        }
    }

    /// Where a job leads that did not work, or that was stopped.
    fn after_no(&self, task: Task, code: ProblemCode) -> After {
        if !matches!(self.why, Why::Browse) {
            return After::Out(Outcome::NotDone(code));
        }
        match (task, self.source) {
            (Task::Copy, _) => After::Place(Act::Copy),
            (Task::Move { .. }, _) => After::Place(Act::Move),
            (Task::Unpack, _) => After::Place(Act::Unpack),
            (Task::Empty, Source::Trash { row, .. }) => After::Trash(row),
            _ => After::Menu,
        }
    }

    fn end_job(&mut self, task: Task, number: u32) -> Step {
        if !matches!(self.why, Why::Browse) {
            return self.go(After::Out(match task {
                Task::ToTrash => Outcome::Trashed(number),
                Task::Delete | Task::Remove(_) | Task::Empty => Outcome::Deleted,
                _ => Outcome::Path,
            }));
        }
        match (task, self.source) {
            (Task::Rename, _) => self.back_to_menu(),
            (Task::Restore(_), Source::Trash { row, .. }) => self.go_to_it(Under::Trash(row)),
            (Task::Copy | Task::Move { .. } | Task::Unpack | Task::Pack | Task::Restore(_), _) => {
                self.go_to_it(Under::Out)
            }
            (Task::ToTrash | Task::Delete | Task::Remove(_) | Task::Empty, _) => self.go_from_it(),
            // Its menu, where it goes to the computer with one more key.
            (Task::MakeDisk { .. }, _) => {
                self.chosen = Do::ToComputer;
                self.back_to_menu()
            }
        }
    }

    fn touch_job(&mut self, touch: Touch, is_ok: bool) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        let (task, number, is_back) = (job.task, job.number, touch == Touch::Press(Key::Back));
        match job.state {
            State::Done if matches!(touch, Touch::Press(_)) => self.end_job(task, number),
            State::InBoth if is_back || is_ok => self.end_job(task, number),
            State::Failed(code) if is_back => self.go(self.after_no(task, code)),
            State::Stopped if is_back || is_ok => self.go(self.after_no(task, ProblemCode::StoppedByPerson)),
            State::Failed(code) if is_ok => {
                if job.has_to_go_for_good() {
                    self.screen = Screen::Question { ask: Ask::ForGood, selected: 0 };
                } else if code == ProblemCode::NotFound {
                    return if matches!(self.why, Why::Browse) {
                        self.go_from_it()
                    } else {
                        self.go(self.after_no(task, code))
                    };
                } else {
                    job.state = State::BEGINS;
                }
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn stop_job(&mut self, around: &mut Us<'_, '_>) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        if job.task.is_long() {
            if !self.is_in_both(around) {
                self.set_state(State::Stopped);
            }
            return Change::Opened.into();
        }
        // It is done or it is not, and only the card knows.
        match self.no_other_kind(ProblemCode::StoppedByPerson) {
            After::Menu => self.go_from_it(),
            after => self.go(after),
        }
    }

    fn touch_options(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::Options { selected } = &mut self.screen else { return Change::Stay.into() };
        let is_number = *selected == 3;
        let by = match touch {
            _ if is_ok => 1,
            Touch::Press(Key::Right) => 1,
            Touch::Press(Key::Left) => -1,
            Touch::Repeat(Key::Right) if is_number => 1,
            Touch::Repeat(Key::Left) if is_number => -1,
            _ => {
                let before = core::mem::replace(selected, step(*selected, 4, touch));
                return if before == *selected { Change::Stay } else { Change::Moved }.into();
            }
        };
        let files = &mut around.change_device().files;
        match *selected {
            0 => files.order = other(files.order, by),
            1 => files.hidden = !files.hidden,
            2 => files.path = other::<PathShown>(files.path, by),
            // OK goes round, because it has only one way to go.
            _ if is_ok && files.closes_after.get() == 60 => files.closes_after = Number::near(0),
            _ => files.closes_after = files.closes_after.step(by),
        }
        self.follow(around);
        Change::Moved.into()
    }

    fn set_state(&mut self, state: State) {
        if let Screen::Job(job) = &mut self.screen {
            job.state = state;
        }
    }

    /// Whether the job is over between the two halves of a move that is a copy. It is on the screen then, and the thing is
    /// the one in the new place.
    fn is_in_both(&mut self, around: &mut Us<'_, '_>) -> bool {
        let Screen::Job(Job { task: task @ Task::Move { is_copy: true, .. }, state, now, .. }) = &mut self.screen
        else {
            return false;
        };
        let Some(now) = now.take() else { return false };
        *state = State::InBoth;
        let task = *task;
        self.go_along(task, now, around);
        true
    }

    /// The thing is somewhere else now, and the favorites know it.
    fn go_along(&mut self, task: Task, Now { path, is_folder, favorite }: Now, around: &mut Us<'_, '_>) {
        if let Task::Move { .. } = task {
            // A list that cannot let go of it says on the row that the thing is gone.
            if image_of(path.as_str()).is_some() {
                let _ = around.favorites().remove(&self.target());
            } else {
                around.has_moved(&self.path, &path, is_folder);
            }
        }
        let source = if let Task::MakeDisk { .. } = task { Source::List } else { self.source };
        self.take(path, is_folder, source);
        if let (Task::Restore(_), Some(row)) = (task, favorite) {
            let _ = around.favorites().add(self.target(), Some(row as usize));
        }
    }

    fn hear_job(&mut self, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        let task = job.task;
        match told {
            Told::Progress { done, total } => {
                job.state = State::Going { done, total };
                return Change::Progress.into();
            }
            Told::Found(Found::Now { path, is_folder, favorite }) => job.now = Some(Now { path, is_folder, favorite }),
            Told::Found(Found::Free(path)) if !matches!(self.why, Why::Program) => {
                if let Task::MakeDisk { megabytes } = task {
                    self.type_name(Naming::NewDisk { megabytes }, split(path.as_str()).1);
                    return Change::Opened.into();
                }
                let act = match task {
                    Task::Unpack => Act::Unpack,
                    Task::Move { .. } => Act::Move,
                    _ => Act::Copy,
                };
                self.type_name(Naming::New(act), split(path.as_str()).1);
                return Change::Opened.into();
            }
            Told::Found(Found::Trashed(id)) => job.number = id,
            Told::Found(Found::Count(count)) => job.number = count,
            Told::Found(Found::Freed { bytes, left }) => (job.bytes, job.number) = (bytes, left),
            Told::Found(Found::Missing(bytes)) => job.bytes = bytes,
            Told::Found(Found::Waits(is_out)) => {
                job.state = if is_out { State::Waiting } else { State::BEGINS };
                return if is_out { Change::Opened } else { Change::Progress }.into();
            }
            Told::Found(_) => {}
            Told::Over(Ending::Done) => {
                // What cannot be deleted is passed over, and nothing else says so.
                let is_all = task != Task::Empty || job.number == 0;
                job.state = if is_all { State::Done } else { State::Failed(ProblemCode::Failed) };
                let now = job.now.take();
                if let Task::ToTrash | Task::Delete = task {
                    // A list that cannot take it says on the row that the thing is gone.
                    let _ = around.favorites().remove(&self.target());
                }
                if let Some(now) = now {
                    self.go_along(task, now, around);
                }
                return Change::Opened.into();
            }
            Told::Over(Ending::Failed(_)) if self.is_in_both(around) => return Change::Heard(Signal::Failed).into(),
            Told::Over(Ending::Failed(code)) => {
                let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
                job.state = State::Failed(code);
                // To delete for good makes room, and the trash has none.
                let is_way_out = job.has_to_go_for_good();
                let (missing, to) = (job.bytes, Line::of(split(job.to.as_str()).0));
                match self.card_trouble(code) {
                    Some(_) if is_way_out => {}
                    Some(trouble) if code == ProblemCode::FolderFull => return Step::Card(trouble.at(to)),
                    Some(trouble) if code == ProblemCode::Full && missing > 0 => {
                        return Step::Card(trouble.lacking(missing));
                    }
                    Some(trouble) => return Step::Card(trouble),
                    None => {}
                }
                return Change::Opened.into();
            }
            Told::Over(Ending::Stopped) => {}
        }
        Change::Stay.into()
    }

    /// The keyboard waits until its name is on the card.
    fn hear_saved(&mut self, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        let Screen::Typing { naming, now, .. } = &mut self.screen else { return Change::Stay.into() };
        let naming = *naming;
        match told {
            Told::Found(Found::Free(path)) => {
                let name = split(path.as_str()).1;
                let name = Line::of(name.strip_suffix(self.hidden_end()).unwrap_or(name));
                if let Screen::Typing { keyboard, is_saving, .. } = &mut self.screen {
                    keyboard.offer(name.as_str());
                    *keyboard = before_ending(keyboard.clone());
                    *is_saving = false;
                }
                Change::Corrected.into()
            }
            Told::Found(Found::Now { path, is_folder, favorite }) => {
                *now = Some(Now { path, is_folder, favorite });
                Change::Stay.into()
            }
            Told::Over(Ending::Done) => {
                match now.take() {
                    Some(Now { path, is_folder, .. }) if naming == Naming::Rename => {
                        around.has_moved(&self.path, &path, is_folder);
                        self.take(path, is_folder, self.source);
                    }
                    Some(Now { path, .. }) => self.folder = path,
                    None => {}
                }
                match naming {
                    Naming::NewFolder(Some(act)) => self.open_list(Kind::Place(act), Seek::Start),
                    Naming::NewFolder(None) => {
                        (self.depth, self.under) = (levels(self.folder.as_str()), Under::Out);
                        self.open_list(Kind::Browse, Seek::Start);
                    }
                    _ => {
                        let state = State::Done;
                        self.screen = Screen::Job(Job { state, ..Job::new(Task::Rename, Line::default()) });
                    }
                }
                Change::Opened.into()
            }
            Told::Over(Ending::Failed(code)) => {
                let after = match naming {
                    Naming::Rename => self.no_other_kind(code),
                    naming => self.after_typing(naming),
                };
                if let Screen::Typing { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                self.fail(code, Note::NotSaved(code, naming), after)
            }
            _ => Change::Stay.into(),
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
                let note = if code == ProblemCode::NotFound { Note::Gone } else { Note::FolderNotRead };
                self.fail(code, note, After::Leave)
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

    fn weighed(&mut self, is_folder: bool, has_something: bool, fits_trash: bool) -> Step {
        self.is_folder = is_folder;
        let ask = match fits_trash {
            _ if names::is_login(self.path.as_str()) => Ask::Key { fits_trash },
            true => Ask::Delete { has_something },
            false => Ask::ForGood,
        };
        self.screen = Screen::Question { ask, selected: 0 };
        Change::Opened.into()
    }

    fn touch_note(&mut self, note: Note, after: After, touch: Touch, is_ok: bool) -> Step {
        if touch == Touch::Press(Key::Back) {
            // The folder around it can be read.
            if note == Note::FolderNotRead && self.depth > 0 && !self.is_root() {
                return self.go_up(Kind::Browse);
            }
            return self.go(after);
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

/// The one after it, or before it, going round.
fn other<C: Choice>(now: C, by: i32) -> C {
    let at = C::ALL.iter().position(|choice| *choice == now).unwrap_or(0) as i32;
    C::ALL.get((at + by).rem_euclid(C::ALL.len() as i32) as usize).copied().unwrap_or(now)
}

/// The same path, when all of it fits in a [`Line`].
fn is_whole(path: &str) -> Option<&str> {
    Line::whole(path).map(|_| path)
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
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Errand(ErrandKind::Pick), 0),
        (Lead::Errand(ErrandKind::Delete), 0),
        (Lead::Errand(ErrandKind::Name), 0),
        (Lead::Errand(ErrandKind::Place), 0),
        (Lead::Errand(ErrandKind::Details), 0),
    ];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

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
            To::Errand(Errand::Pick(pick)) => {
                self.is_about(CARD);
                self.begin = Begin::Item;
                let mut pick = pick.clone();
                let (folder, name) = split(pick.folder.as_str());
                if folder.is_empty() || !pick.files.have(name) {
                    self.folder = pick.folder.clone();
                    self.open_list(Kind::Pick, Seek::Start);
                } else {
                    self.folder = Line::of(folder);
                    self.mark(pick.folder.as_str(), false);
                    self.open_list(Kind::Pick, Seek::Mark);
                    pick.folder = Line::of(area_of(folder));
                }
                self.why = Why::Pick(pick);
            }
            To::Errand(
                errand @ (Errand::Delete(thing) | Errand::Name(thing) | Errand::Place(thing) | Errand::Details(thing)),
            ) => {
                let Thing { path, name, parts } = thing;
                self.is_about(path.as_str());
                (self.why, self.begin) = (Why::Errand { name: name.clone() }, Begin::Item);
                self.parts = parts.clone();
                match errand {
                    Errand::Name(_) => self.type_name(Naming::Rename, split(path.as_str()).1),
                    Errand::Place(_) => self.begin_place(Act::Move),
                    Errand::Details(_) => self.screen = Screen::Details(Known::default()),
                    _ => self.screen = Screen::Weighing,
                }
            }
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(Errand::PickMod | Errand::DeleteMod(_)) => {
                return None;
            }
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
            Screen::Typing { .. } => self.touch_keyboard(touch, is_ok, around),
            Screen::Job(_) => self.touch_job(touch, is_ok),
            Screen::Note(note, after) => {
                let (note, after) = (*note, *after);
                self.touch_note(note, after, touch, is_ok)
            }
            Screen::List(list) if is_back => {
                let kind = list.kind;
                self.back_from_list(kind)
            }
            Screen::Menu if is_back => self.back_from_menu(),
            Screen::Question { .. } if is_back => self.keep(),
            Screen::Lent => self.touch_lent(is_ok, is_back, around),
            Screen::Lend { .. } if is_back => Step::Leave,
            Screen::Options { .. } if is_back && self.begin == Begin::Options => Step::Leave,
            Screen::Answer { .. } if is_back => Step::Leave,
            _ if is_back => self.back_to_menu(),
            // What came up with a key goes with it.
            _ if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Change::Stay.into(),
            Screen::List(_) => self.touch_list(touch, is_ok, around),
            Screen::Menu => self.touch_menu(touch, is_ok, around),
            Screen::Question { .. } => self.touch_question(touch, is_ok, around),
            Screen::Options { .. } => self.touch_options(touch, is_ok, around),
            Screen::Sizes { .. } => self.touch_sizes(touch, is_ok),
            Screen::Ending { name, selected } => {
                if !is_ok {
                    *selected = step(*selected, 2, touch);
                    return Change::Moved.into();
                }
                let (name, keeps) = (name.clone(), *selected == 0);
                let (name, end) = (name.as_str(), ending(self.path.as_str()));
                let stem = &name[..name.len() - ending(name).len()];
                let name = if keeps { Line::from_format(format_args!("{stem}{end}")) } else { Line::of(name) };
                self.type_name(Naming::Rename, name.as_str());
                if self.typed(Naming::Rename, name.as_str()).as_ref() == Some(&self.path) {
                    return self.back_to_menu();
                }
                if let Screen::Typing { is_saving, .. } = &mut self.screen {
                    *is_saving = true;
                }
                Change::Opened.into()
            }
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
            Screen::Weighing | Screen::Answer { .. } | Screen::Lend { .. } => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Us<'_, '_>) -> Step {
        match self.job().map(|job| (job.task, job.number)) {
            Some((task, number)) => self.end_job(task, number),
            None => Step::Leave,
        }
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
            Screen::Typing { is_saving, .. } => {
                *is_saving = false;
                Change::Moved.into()
            }
            // There is nothing to read yet.
            Screen::Reader(Reader { is_hex: None, .. }) | Screen::Details(Known { info: None, .. }) => {
                self.back_to_menu()
            }
            Screen::Reader(reader) => {
                reader.halted = Some(ProblemCode::Stopped);
                Change::Stay.into()
            }
            Screen::Details(known) => {
                known.end = Some(Ending::Stopped);
                Change::Stay.into()
            }
            Screen::Job(_) => self.stop_job(around),
            Screen::Lend { lent, .. } => {
                lent.stop(Ending::Stopped, around.now);
                Change::Opened.into()
            }
            Screen::Weighing => self.back_to_menu(),
            _ => Step::Leave,
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::List(list) => {
                let seek = list.seek?;
                Some(match list.kind {
                    Kind::Trash => Work::Trash { row: if let Seek::Row(row) = seek { row } else { 0 } },
                    Kind::Results if seek == Seek::Start => {
                        Work::Find { word: self.word.clone(), folder: self.root.clone(), hidden: self.hidden }
                    }
                    Kind::Results => Work::FoundAgain,
                    Kind::Browse | Kind::Pick | Kind::Place(_) => {
                        let from = match seek {
                            Seek::Start => From::Start,
                            Seek::End => From::End,
                            Seek::Row(row) => From::Row(row),
                            Seek::Mark => From::Name { name: self.mark.clone(), is_folder: self.is_mark_folder },
                        };
                        Work::List { folder: self.folder.clone(), from, show: self.shows(list.kind) }
                    }
                })
            }
            Screen::Typing { naming, keyboard, is_saving: true, .. } => {
                let path = self.typed(*naming, keyboard.text())?;
                match naming {
                    Naming::Rename => Job::new(Task::Rename, path).work(&self.path, &self.parts),
                    _ => Some(Work::MakeFolder { path }),
                }
            }
            Screen::Weighing => Some(Work::Weigh { path: self.path.clone() }),
            Screen::Job(job) => job.work(&self.path, &self.parts),
            Screen::Reader(reader) => reader.work(&self.path),
            Screen::Details(Known { end: None, .. }) => {
                let id = if let Source::Trash { id, .. } = self.source { Some(id) } else { None };
                Some(Work::Details { path: self.path.clone(), id })
            }
            Screen::Lend { lent, how: How::Here } if lent.over().is_none() => Some(lent.work()),
            Screen::Answer { about, from, is_over: false, .. } => {
                Some(Work::Answer { about: about.clone(), from: *from })
            }
            Screen::Typing { .. }
            | Screen::Details(_)
            | Screen::Menu
            | Screen::Ending { .. }
            | Screen::Question { .. }
            | Screen::Options { .. }
            | Screen::Sizes { .. }
            | Screen::Lent
            | Screen::Lend { .. }
            | Screen::Note(..)
            | Screen::Answer { .. } => None,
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
            (Screen::Job(job), _) => (job.state, job.now) = (State::BEGINS, None),
            (Screen::Typing { now, .. }, _) => *now = None,
            (Screen::Lend { lent, .. }, _) => lent.begin(),
            (Screen::Answer { rows, next, .. }, _) => (*rows, *next) = (Text::default(), 0),
            _ => {}
        }
    }

    fn lasting(beside: Beside, options: &Options) -> Option<Work> {
        options.lent.as_ref().filter(|_| beside == Beside::Disk).map(Lent::work)
    }

    fn lasted(work: &Work, told: Told<&Found>, options: &mut Options, now: u32) -> Option<Arrival> {
        // One that is still ending is not the one that the person wants now.
        let lent = options.lent.as_mut().filter(|lent| lent.work() == *work)?;
        lent.hear(told, now);
        lent.news()
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        if let Work::Lend { .. } = work {
            return self.hear_lent(told, around);
        }
        match (&mut self.screen, told) {
            (Screen::List(_), told) => self.hear_list(told),
            (Screen::Job(_), told) => self.hear_job(told, around),
            (Screen::Typing { .. }, told) => self.hear_saved(told, around),
            (Screen::Weighing, Told::Found(Found::Weighed { is_folder, has_something, fits_trash })) => {
                self.weighed(is_folder, has_something, fits_trash)
            }
            (Screen::Weighing, Told::Over(Ending::Failed(code))) => {
                let after = self.no_other_kind(code);
                self.fail(code, Note::NotRead(code, Reads::ForQuestion), after)
            }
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
                    _ => Note::DoesNotOpen { is_full: code == ProblemCode::TooManyOpen },
                };
                let after = if let Screen::Note(_, after) = screen { *after } else { After::Menu };
                self.screen = Screen::Note(note, after);
                Change::Opened.into()
            }
            _ => Change::Returned.into(),
        }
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
        self.follow(around);
        (self.why, self.begin) = (Why::Program, Begin::Item);
        self.is_about(CARD);
        match request {
            Request::FileFind(request) => {
                let folder = on_card(if request.folder.is_empty() { CARD } else { request.folder })?;
                let word = Text::whole(request.text).filter(|word| !word.as_str().is_empty());
                self.read(About::Find { word: word.ok_or(ProblemCode::Invalid)?, folder }, request.from);
            }
            Request::FileTree(request) => {
                self.read(About::Tree { folder: on_card(request.folder)?, depth: request.depth }, request.from);
            }
            Request::TrashList(request) => self.read(About::Trash, request.from),
            Request::FileCopy(request) => {
                self.do_for_program(request.path, Task::Copy, Some(request.to), request.on_taken, around)?;
            }
            Request::FileMove(request) => {
                let to = on_card(request.to)?;
                self.is_about(on_card(request.path)?.as_str());
                let task = self.moves(&to, request.merge);
                self.do_for_program(request.path, task, Some(request.to), request.on_taken, around)?;
            }
            Request::FileUnpack(request) => {
                self.do_for_program(request.path, Task::Unpack, Some(request.to), OnTaken::Refuse, around)?;
            }
            Request::FilePack(request) => {
                self.do_for_program(request.path, Task::Pack, Some(request.to), OnTaken::Refuse, around)?;
            }
            Request::FileDelete(request) => {
                let task = if request.for_good { Task::Delete } else { Task::ToTrash };
                self.do_for_program(request.path, task, None, OnTaken::Refuse, around)?;
            }
            Request::TrashRestore(request) => {
                self.do_for_program(CARD, Task::Restore(request.number), None, OnTaken::Refuse, around)?;
            }
            Request::DiskLend(request) => {
                let path = disks::path_of(request.path)?;
                if around.is_on(Beside::Disk) || around.is_at_work(Beside::Disk) {
                    return Err(ProblemCode::Busy);
                }
                self.is_about(path.as_str());
                self.screen = Screen::Lend { lent: Lent::new(path, request.read_only), how: How::Here };
            }
            Request::DiskMake(request) => {
                let (path, megabytes) = (disks::path_of(request.path)?, request.megabytes);
                if megabytes == 0 {
                    return Err(ProblemCode::Invalid);
                }
                let (path, task) = (path.as_str(), Task::MakeDisk { megabytes });
                self.do_for_program(path, task, Some(path), OnTaken::Refuse, around)?;
            }
            Request::TrashEmpty(request) => {
                let task = if request.number == 0 { Task::Empty } else { Task::Remove(request.number) };
                self.do_for_program(CARD, task, None, OnTaken::Refuse, around)?;
            }
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        match &self.screen {
            Screen::Answer { about, rows, next, .. } => {
                let rows = FileRows { rows: rows.as_str(), next: *next };
                match about {
                    About::Find { .. } => JobFound::FileFind(rows),
                    About::Tree { .. } => JobFound::FileTree(rows),
                    About::Trash => JobFound::TrashList(rows),
                }
            }
            Screen::Job(Job { task, number, bytes, state: State::Done, .. }) => {
                let path = self.path.as_str();
                match task {
                    Task::Copy => JobFound::FileCopy(FileCopyResult { path }),
                    Task::Move { .. } => JobFound::FileMove(FileMoveResult { path, renamed: *number }),
                    Task::Unpack => JobFound::FileUnpack(FileUnpackResult { files: *number }),
                    Task::Pack => JobFound::FilePack(FilePackResult { files: *number }),
                    Task::ToTrash => JobFound::FileDelete(FileDeleteResult { number: *number }),
                    Task::Delete => JobFound::FileDelete(FileDeleteResult { number: 0 }),
                    Task::Restore(_) => JobFound::TrashRestore(TrashRestoreResult { path }),
                    Task::Remove(_) | Task::Empty => {
                        let freed_kilobytes = bytes.div_ceil(1024).min(u32::MAX.into()) as u32;
                        JobFound::TrashEmpty(TrashEmptyResult { freed_kilobytes, left: *number })
                    }
                    Task::MakeDisk { .. } => JobFound::DiskMake(DiskMakeResult { path }),
                    Task::Rename => JobFound::Unknown,
                }
            }
            Screen::Lend { lent, .. } => JobFound::DiskLend(lent.result()),
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::each(give);
    }
}
