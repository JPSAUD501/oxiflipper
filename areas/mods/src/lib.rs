// SPDX-License-Identifier: GPL-3.0-only

//! The mods and the games: finding, opening and removing the apps that are on the card, and what each may do.
//!
//! It is also where a mod opens for all of the device: a file of one leads here, so what the person has to answer first
//! is asked in one place. While a mod is open it has the display, and its [`Work::Open`] goes on.

#![no_std]
#![forbid(unsafe_code)]

mod groups;
mod known;
mod questions;
mod scenes;
mod show;
mod words;
mod work;

use oxiflipper_design::{
    Alphabet, Icon, Key as Button, Keyboard, Line, Scroll, Signal, Text, Touch, Typing, leap, step,
};
use oxiflipper_ports::mods::{Delete, Installed, Key, Listed, ModName, Next, Refusal, Right};
use oxiflipper_protocol::oxi::{AppDeleteResult, AppInstallResult, JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, CardTrouble, Change, Deed, End, Ending, Entry, Errand, ErrandKind, Favorites,
    Kinds, Lead, Nature, NoOptions, Posed, Returned, Route, Says, Shown, Sight, Spot, Stays, Step, To, Told, Window,
    Wrong,
};

pub use groups::Among;
pub use questions::{Wants, question};
pub use work::{Asks, Found, How, What, Work};

use groups::{Folder, Groups};
use known::{Known, script, target};
use words::*;

/// The longest word to look for, in letters: as long as a name.
const LONGEST_WORD: usize = 30;

#[derive(Stays)]
pub struct Mods {
    screen: Screen,
    why: Why,
    /// Whether the groups are under the list, or it was opened by itself.
    has_groups: bool,
    groups: Groups,
    group: usize,
    /// What the list has, and the row in it.
    among: Among,
    window: Rows,
    row: usize,
    /// The mod that the person is at, by the name that it had in the list.
    name: ModName,
    key: Option<Key>,
    known: Option<Known>,
    /// The row in the menu of that mod.
    item: usize,
}

/// Those of the list that are at hand.
type Rows = Window<Listed, 14>;

/// What this was opened for.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Why {
    Itself,
    /// Somebody wants a mod, and gets it instead of it being opened.
    Pick,
    /// The files want one of them gone. It goes with all that is its own, and they hear how that went.
    Delete,
}

/// Where a mod was opened from.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Under {
    Groups,
    List,
    Item,
    /// Another area.
    Nothing,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard in")]
#[derive(Stays)]
enum Screen {
    Groups,
    List,
    Find(Keyboard),
    Opening {
        under: Under,
        what: What,
        how: How,
    },
    /// It closes for a file that another screen opens.
    Leads {
        under: Under,
        next: Next,
    },
    /// That screen is over this one, and nothing comes back.
    Led {
        under: Under,
    },
    Unknown {
        under: Under,
        selected: usize,
    },
    /// It could be a newer version of one that the person allowed, and only they can say so.
    Newer {
        under: Under,
        selected: usize,
    },
    /// It transmits, and the person knows before it opens.
    Transmits {
        under: Under,
    },
    Problem {
        under: Under,
        refusal: Refusal,
    },
    Reason {
        under: Under,
        refusal: Refusal,
        scroll: Scroll,
    },
    /// Something that is not about whether the mod runs.
    NotDone {
        under: Under,
        why: Reason,
        again: Again,
    },
    Item {
        selected: usize,
    },
    Details {
        is_alone: bool,
        scroll: Scroll,
    },
    Rights {
        selected: usize,
        change: Option<(Right, bool)>,
    },
    /// Only for a program. A person has the files.
    Installing {
        path: Line,
        folder: Folder,
        is_unsigned: bool,
        percent: Option<u8>,
    },
    Installed(Installed),
    /// Which mod this file is, before the question whether it goes.
    Looking {
        path: Line,
    },
    /// The question of the files, asked here because only whoever has the mods takes one and its files as one thing.
    Delete {
        selected: usize,
        fits_trash: bool,
    },
    Deleting {
        under: Under,
        key: Key,
        how: Delete,
        percent: Option<u8>,
    },
    /// The number in the trash, when it can come back.
    Deleted {
        under: Under,
        number: Option<u32>,
    },
}

/// Why something did not work, when that is not about the mod itself.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Reason {
    /// All is as it was.
    Failed,
    /// Nobody knows how much of it went.
    NotDeleted,
    /// The file that a program wanted to install.
    Damaged,
    FavoritesFull,
    /// Another one is open.
    Busy,
    /// The one to delete is.
    IsOpen,
    NotHere,
    TooManyOpen,
    PartMissing,
    NotRead,
}

/// What OK does about it.
#[derive(Clone, PartialEq, Eq, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
enum Again {
    Groups,
    List,
    Item,
    Open(What),
    Favorite,
    /// Asks before it deletes, as the first time.
    Delete,
    Right {
        selected: usize,
        right: Right,
        is_allowed: bool,
    },
    /// It does not do it again: it leads to where a favorite is taken out.
    Favorites,
    Nothing,
}

/// What can be done with a mod, in the order of every thing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Doing {
    Open,
    MayDo,
    Files,
    Favorite,
    Move,
    Details,
    Delete,
}

impl Default for Mods {
    fn default() -> Self {
        Self::new(Screen::Groups)
    }
}

impl Mods {
    fn new(screen: Screen) -> Self {
        Self {
            screen,
            why: Why::Itself,
            has_groups: false,
            groups: Groups::default(),
            group: 0,
            among: Among::All,
            window: Rows::new(),
            row: 0,
            name: ModName::default(),
            key: None,
            known: None,
            item: 0,
        }
    }

    fn list(among: Among) -> Self {
        Self { among, ..Self::new(Screen::List) }
    }

    const fn opening(what: What) -> Screen {
        Screen::Opening { under: Under::Nothing, what, how: How::Asking }
    }

    /// The file that the person wants to open, while it is not one of a mod.
    fn file(&self) -> Option<&Line> {
        if let Among::For(path) = &self.among { Some(path) } else { None }
    }

    /// Whether this is the list of the games by itself, as the menu of the device has it.
    fn is_games(&self) -> bool {
        !self.has_groups && self.among == Among::games()
    }

    /// How many rows the list has.
    fn rows(&self) -> usize {
        self.window.count().unwrap_or_default().into()
    }

    fn group_rows(&self) -> usize {
        // All of them, those that there are, whether some are missing, and the search.
        match self.groups.mods {
            None | Some(0) => 0,
            Some(_) => 1 + self.groups.all().count() + usize::from(self.groups.is_cut) + 1,
        }
    }

    fn doings(&self, is_favorite: bool) -> impl Iterator<Item = Doing> + Clone + use<> {
        let known = self.known.as_ref();
        let may = known.is_some_and(|known| known.about.rights.asked().next().is_some());
        let files = known.is_some_and(|known| known.files().is_some());
        [
            (Doing::Open, true),
            (Doing::MayDo, may),
            (Doing::Files, files),
            (Doing::Favorite, true),
            (Doing::Move, is_favorite),
            (Doing::Details, true),
            (Doing::Delete, true),
        ]
        .into_iter()
        .filter_map(|(doing, is_there)| is_there.then_some(doing))
    }

    fn is_favorite(&self, favorites: &Favorites) -> bool {
        self.key.as_ref().is_some_and(|key| favorites.row(&target(key)).is_some())
    }

    /// Begins the list again with other mods.
    fn open_list(&mut self, among: Among) {
        (self.among, self.window, self.row, self.screen) = (among, Rows::new(), 0, Screen::List);
    }

    fn find() -> Screen {
        Screen::Find(Keyboard::new(Alphabet::Name, LONGEST_WORD))
    }

    /// The person is at this one now.
    fn take(&mut self, listed: &Listed) {
        (self.name, self.key, self.known) = (listed.name.clone(), Some(listed.key.clone()), None);
    }

    /// Opens the one that the person is at.
    fn start(&mut self, under: Under, how: How) -> Step {
        match &self.key {
            Some(Key::Script(path)) => Step::Go(Route::File(script(path))),
            Some(key) => {
                self.screen = Screen::Opening { under, what: What::Key(key.clone()), how };
                Change::Opened.into()
            }
            None => Change::Stay.into(),
        }
    }

    fn back_to(&mut self, under: Under) -> Step {
        self.screen = match under {
            Under::Groups => Screen::Groups,
            Under::List => Screen::List,
            Under::Item if self.why == Why::Delete => return Step::Leave,
            Under::Item => Screen::Item { selected: 0 },
            Under::Nothing => return Step::Leave,
        };
        Change::Returned.into()
    }

    fn not_done(&mut self, under: Under, why: Reason, again: Again) -> Step {
        self.screen = Screen::NotDone { under, why, again };
        Change::Opened.into()
    }

    /// What would do once more what this screen wanted.
    fn once_more(&self) -> Again {
        match &self.screen {
            Screen::Groups => Again::Groups,
            Screen::List => Again::List,
            Screen::Opening { what, .. } => Again::Open(what.clone()),
            Screen::Rights { selected, change: Some((right, is_allowed)) } => {
                Again::Right { selected: *selected, right: *right, is_allowed: *is_allowed }
            }
            Screen::Item { .. } | Screen::Rights { .. } | Screen::Details { is_alone: false, .. } => Again::Item,
            Screen::Deleting { under: Under::Item, .. } => Again::Delete,
            _ => Again::Nothing,
        }
    }

    fn do_again(&mut self, under: Under, again: Again, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.screen = match again {
            Again::Groups => Screen::Groups,
            Again::List => Screen::List,
            Again::Item => Screen::Item { selected: self.item },
            Again::Open(what) => Screen::Opening { under, what, how: How::Asking },
            Again::Favorite => {
                self.screen = Screen::Item { selected: self.item };
                return self.do_with(self.item, around);
            }
            Again::Delete => Screen::Delete { selected: 0, fits_trash: true },
            Again::Right { selected, right, is_allowed } => {
                Screen::Rights { selected, change: Some((right, is_allowed)) }
            }
            Again::Favorites => return Step::Go(Route::to("mine.edit.favorites")),
            Again::Nothing => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    /// Where a problem of this screen leads back to.
    fn under(&self) -> Under {
        match self.screen {
            Screen::Opening { under, .. }
            | Screen::Leads { under, .. }
            | Screen::Led { under }
            | Screen::Unknown { under, .. }
            | Screen::Newer { under, .. }
            | Screen::Transmits { under }
            | Screen::Problem { under, .. }
            | Screen::Reason { under, .. }
            | Screen::NotDone { under, .. } => under,
            Screen::Item { .. }
            | Screen::Rights { .. }
            | Screen::Delete { .. }
            | Screen::Details { is_alone: false, .. } => match (&self.known, self.window.count()) {
                (Some(_), _) => Under::Item,
                // The page of a mod that nobody could read would only look for it again.
                (None, Some(_)) => Under::List,
                (None, None) => Under::Nothing,
            },
            Screen::Deleting { under, .. } | Screen::Deleted { under, .. } => under,
            _ => Under::Nothing,
        }
    }

    fn back(&mut self) -> Step {
        self.screen = match self.screen {
            Screen::List if self.has_groups => Screen::Groups,
            Screen::Find(_) if self.has_groups => Screen::Groups,
            Screen::Reason { under, refusal, .. } => Screen::Problem { under, refusal },
            Screen::Item { .. } if self.window.count().is_some() => Screen::List,
            Screen::Delete { .. } if self.why == Why::Delete => return Step::Leave,
            Screen::Details { is_alone: false, .. } | Screen::Rights { .. } | Screen::Delete { .. } => {
                Screen::Item { selected: self.item }
            }
            Screen::Deleted { .. } => return self.after_delete(),
            Screen::Opening { under, .. }
            | Screen::Leads { under, .. }
            | Screen::Led { under }
            | Screen::Unknown { under, .. }
            | Screen::Newer { under, .. }
            | Screen::Transmits { under }
            | Screen::Problem { under, .. }
            | Screen::NotDone { under, .. } => return self.back_to(under),
            _ => return Step::Leave,
        };
        Change::Returned.into()
    }

    /// Goes from row to row, and through a text.
    fn go(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (rows, group_rows) = (self.rows(), self.group_rows());
        let doings = self.doings(self.is_favorite(around.favorites())).count();
        let rights = self.known.as_ref().map_or(0, |known| known.about.rights.asked().count());
        match &mut self.screen {
            Screen::Groups => self.group = leap(self.group, group_rows, touch),
            Screen::List => self.row = leap(self.row, rows, touch),
            Screen::Unknown { selected, .. } | Screen::Newer { selected, .. } => *selected = step(*selected, 2, touch),
            Screen::Item { selected } => *selected = leap(*selected, doings, touch),
            Screen::Delete { selected, fits_trash } => {
                *selected = step(*selected, 2 + usize::from(*fits_trash), touch);
            }
            Screen::Rights { selected, .. } => *selected = step(*selected, rights, touch),
            Screen::Reason { scroll, .. } | Screen::Details { scroll, .. } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Problem { under, refusal } if touch == Touch::Press(Button::Down) => {
                self.screen = Screen::Reason { under: *under, refusal: *refusal, scroll: Scroll::default() };
                return Change::Opened.into();
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn type_with(&mut self, touch: Touch, is_ok: bool, around: &Around<'_, '_, NoOptions>) -> Step {
        let Screen::Find(keyboard) = &mut self.screen else { return Change::Stay.into() };
        match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
            Typing::Going => Change::Moved.into(),
            Typing::Left => self.back(),
            Typing::Saved => {
                let word = Text::of(keyboard.text().trim());
                self.open_list(Among::With(word));
                Change::Opened.into()
            }
        }
    }

    /// OK on a row of the list, or on the one of a list that only the empty one has. Held, it opens the page about the mod.
    fn choose(&mut self, is_held: bool) -> Step {
        let Some(listed) = self.window.get(self.row) else {
            if matches!(self.among, Among::With(_)) && self.window.count() == Some(0) {
                self.screen = Self::find();
                return Change::Opened.into();
            }
            return Change::Stay.into();
        };
        if self.why == Why::Pick {
            return Step::Give(Answer::Picked(target(&listed.key)));
        }
        let listed = listed.clone();
        self.take(&listed);
        if !is_held {
            return self.start(Under::List, How::Asking);
        }
        self.screen = Screen::Item { selected: 0 };
        Change::Opened.into()
    }

    fn choose_group(&mut self) -> Step {
        if self.groups.mods == Some(0) {
            return Step::Go(Route::to("update.repair"));
        }
        let groups = self.groups.all().count();
        let among = match self.group {
            0 => Among::All,
            row if row <= groups => match self.groups.all().nth(row - 1) {
                Some((among, _)) => among,
                None => return Change::Stay.into(),
            },
            row if row + 1 == self.group_rows() => {
                self.screen = Self::find();
                return Change::Opened.into();
            }
            _ => return Change::Stay.into(),
        };
        self.open_list(among);
        Change::Opened.into()
    }

    fn do_with(&mut self, selected: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_favorite = self.is_favorite(around.favorites());
        let doing = self.doings(is_favorite).nth(selected);
        let (Some(doing), Some(known), Some(key)) = (doing, &self.known, &self.key) else {
            return Change::Stay.into();
        };
        self.item = selected;
        match doing {
            Doing::Open => return self.start(Under::Item, How::Asking),
            Doing::MayDo => self.screen = Screen::Rights { selected: 0, change: None },
            Doing::Files => {
                let folder = known.files().unwrap_or_default();
                return Step::Go(Route::Spot(Spot::new("files.list").about(folder)));
            }
            Doing::Favorite => {
                let (target, favorites) = (target(key), around.favorites());
                let done = if is_favorite {
                    favorites.remove(&target).map(drop)
                } else {
                    favorites.add(target, None).map(drop)
                };
                return match done {
                    Ok(()) => Change::Moved.into(),
                    Err(ProblemCode::Full) => self.not_done(Under::Item, Reason::FavoritesFull, Again::Favorites),
                    Err(_) => self.not_done(Under::Item, Reason::Failed, Again::Favorite),
                };
            }
            Doing::Move => {
                let row = around.favorites().row(&target(key)).unwrap_or_default();
                return Step::Go(Route::Spot(Spot::new("mine.edit.favorites").on_row(row)));
            }
            Doing::Details => self.screen = Screen::Details { is_alone: false, scroll: Scroll::default() },
            Doing::Delete => self.screen = Screen::Delete { selected: 0, fits_trash: true },
        }
        Change::Opened.into()
    }

    fn is_on(&self, selected: usize, doing: Doing, around: &mut Around<'_, '_, NoOptions>) -> bool {
        self.known.is_some() && self.doings(self.is_favorite(around.favorites())).nth(selected) == Some(doing)
    }

    /// The selected right is given or taken once whoever has the mods has written it down.
    fn turn_right(&mut self) -> Step {
        let Screen::Rights { selected, change } = &mut self.screen else { return Change::Stay.into() };
        let asked = self.known.as_ref().and_then(|known| known.about.rights.asked().nth(*selected));
        if let (Some((right, is_allowed)), None) = (asked, &change) {
            *change = Some((right, !is_allowed));
        }
        Change::Moved.into()
    }

    /// What helps with a problem.
    fn mend(&mut self, under: Under, refusal: Refusal) -> Step {
        match problem(refusal).2 {
            // Nobody knows what the file of it was called.
            Remedy::Find if self.name.as_str().is_empty() => {
                self.screen = Self::find();
                Change::Opened.into()
            }
            Remedy::Find => {
                self.open_list(Among::With(Text::of(self.name.as_str())));
                Change::Opened.into()
            }
            Remedy::Update => Step::Go(Route::to("update")),
            Remedy::TryAgain => self.start(under, How::Asking),
            Remedy::None => Change::Stay.into(),
        }
    }

    /// The mod is gone, and its mark with it.
    fn is_deleted(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if let Some(key) = &self.key {
            // A mark that stays leads to a mod that is gone, which says so.
            let _ = around.favorites().remove(&target(key));
        }
        self.groups.mods = None;
        self.window.again();
        self.known = None;
    }

    fn finds(&mut self, found: Found) -> Step {
        match found {
            Found::Folder(folder) => self.groups.push(folder.as_str()),
            Found::Count(count) if matches!(self.screen, Screen::Groups) => {
                self.groups.mods = Some(count);
                self.group = self.group.min(self.group_rows().saturating_sub(1));
                return Change::Opened.into();
            }
            Found::Count(count) => {
                let is_first = self.window.count().is_none();
                self.window.ends(count);
                match (self.file(), count, self.window.get(0)) {
                    (Some(_), 0, _) => return Step::NotOpened(ProblemCode::NotFound),
                    // With only one there is nothing to choose.
                    (Some(_), 1, Some(listed @ Listed { key: Key::Mod(_), .. })) if is_first => {
                        let listed = listed.clone();
                        self.take(&listed);
                        return self.start(Under::Nothing, How::Asking);
                    }
                    _ => {}
                }
                if count == 0 && !matches!(self.among, Among::With(_)) {
                    // The last one of the group is gone.
                    self.screen = Screen::Groups;
                    return Change::Opened.into();
                }
                let last = self.rows().saturating_sub(1);
                if self.row > last {
                    self.row = last;
                    return Change::Moved.into();
                }
                if is_first {
                    return Change::Opened.into();
                }
            }
            Found::Row { at, listed } => {
                // OK has something to act on from now on, or something else.
                let is_other = usize::from(at) == self.row && self.window.get(self.row) != Some(&listed);
                self.window.put(at, listed);
                if is_other && self.window.count().is_some() {
                    return Change::Moved.into();
                }
            }
            Found::About(about) => {
                (self.name, self.key) = (about.name.clone(), Some(about.key.clone()));
                self.known = Some(Known::new(about));
                if let Screen::Looking { .. } = self.screen {
                    self.screen = Screen::Delete { selected: 0, fits_trash: true };
                    return Change::Opened.into();
                }
                return match self.screen {
                    Screen::Item { .. } | Screen::Details { .. } | Screen::Rights { .. } => Change::Opened.into(),
                    // The name of it comes over the words.
                    _ => Change::Progress.into(),
                };
            }
            Found::Asks(asks) => {
                let under = self.under();
                let is_like_one = self.known.as_ref().is_some_and(|known| known.about.before.is_some());
                self.screen = match asks {
                    Asks::ToTrust if is_like_one => Screen::Newer { under, selected: 0 },
                    Asks::ToTrust => Screen::Unknown { under, selected: 0 },
                    Asks::ToTransmit => Screen::Transmits { under },
                };
                return Change::Opened.into();
            }
            Found::Refused(refusal) => {
                self.screen = Screen::Problem { under: self.under(), refusal };
                return Change::Opened.into();
            }
            Found::Answered => {
                if let Screen::Opening { how, .. } = &mut self.screen {
                    *how = How::Asking;
                }
            }
            Found::Next(next) => self.screen = Screen::Leads { under: self.under(), next },
            Found::Installed(installed) => {
                self.key = Some(Key::Mod(installed.id.clone()));
                self.screen = Screen::Installed(installed);
                return Change::Opened.into();
            }
            Found::Deleted(number) => {
                self.screen = Screen::Deleted { under: self.under(), number };
                return Change::Opened.into();
            }
        }
        Change::Stay.into()
    }

    /// Whoever came for a file goes back to where it was, and not to the list of who opens it.
    fn goes_back_to(&self, under: Under) -> Under {
        if self.file().is_some() { Under::Nothing } else { under }
    }

    /// The work of the screen is over, and gave what there was.
    fn is_done(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            // It closed. What it may do can be another now.
            Screen::Opening { under, .. } => {
                let under = *under;
                if self.known.take().is_none_or(|known| !known.about.is_for_fun) {
                    around.did(Deed::OpenedMod);
                }
                let under = self.goes_back_to(under);
                self.back_to(under)
            }
            Screen::Leads { under, next } => {
                let (under, Next { file, comes_back }) = (*under, next.clone());
                self.known = None;
                let under = self.goes_back_to(under);
                self.screen = match self.key.clone() {
                    Some(key) if comes_back => {
                        if under == Under::Nothing {
                            // The file that it was opened with was for the first time.
                            self.among = Among::All;
                        }
                        Screen::Opening { under, what: What::Key(key), how: How::Asking }
                    }
                    _ => Screen::Led { under },
                };
                Step::Led(Route::File(file))
            }
            Screen::Rights { change, .. } => {
                if let (Some((right, is_allowed)), Some(known)) = (change.take(), &mut self.known) {
                    known.allow(right, is_allowed);
                }
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// The person is at the mod that took its place in the list.
    fn after_delete(&mut self) -> Step {
        if let (Why::Delete, Screen::Deleted { number, .. }) = (self.why, &self.screen) {
            return Step::Give(number.map_or(Answer::Deleted, Answer::Trashed));
        }
        if self.under() != Under::Item || self.window.count().is_none() {
            return Step::Leave;
        }
        self.screen = Screen::List;
        Change::Returned.into()
    }

    fn failed(&mut self, code: ProblemCode) -> Step {
        if let (Screen::Deleting { under: Under::Item, how, .. }, ProblemCode::Full) = (&self.screen, code)
            && !how.is_for_good
        {
            // It is larger than all of the trash.
            self.screen = Screen::Delete { selected: 0, fits_trash: false };
            return Change::Opened.into();
        }
        if let Some(trouble) = CardTrouble::of(code) {
            return Step::Card(trouble.saying(KEPT_ON_IT));
        }
        if self.why == Why::Delete && (code == ProblemCode::NotFound || matches!(self.screen, Screen::Looking { .. })) {
            return Step::Give(Answer::NotDone(code));
        }
        let (under, again) = (self.under(), self.once_more());
        let is_deleting = matches!(self.screen, Screen::Deleting { .. });
        let why = match code {
            _ if matches!(self.screen, Screen::Groups | Screen::List) => Reason::NotRead,
            ProblemCode::NotFound => {
                self.screen = Screen::Problem { under, refusal: Refusal::Gone };
                return Change::Opened.into();
            }
            ProblemCode::Busy if is_deleting => Reason::IsOpen,
            ProblemCode::Busy => Reason::Busy,
            ProblemCode::Invalid => Reason::Damaged,
            ProblemCode::TooManyOpen => Reason::TooManyOpen,
            ProblemCode::PartMissing => Reason::PartMissing,
            _ if is_deleting => Reason::NotDeleted,
            _ => Reason::Failed,
        };
        self.not_done(under, why, again)
    }
}

impl Area for Mods {
    const CARD: Card = Card {
        name: "mods",
        title: MODS,
        icon: Icon::Mod,
        is_in_menu: true,
        entries: &[
            Entry { name: "games", words: GAMES },
            Entry { name: "list", words: ALL_MODS },
            Entry { name: "find", words: FIND_A_MOD },
        ],
        // The second kind is for another firmware. It is known here to say so. A mod opens files of any kind.
        files: &[".oxi", ".fap", Kinds::ANY],
        operations: &[Operation::AppGet, Operation::AppInstall, Operation::AppDelete],
        guests: &[],
    };
    const GUESTS: &'static [&'static dyn Posed] = questions::GUESTS;
    const LEADS: &'static [(Lead, u8)] =
        &[(Lead::Errand(ErrandKind::PickMod), 0), (Lead::Errand(ErrandKind::DeleteMod), 0)];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        self.screen = match to {
            To::Screen(At { entry: "", about: "", row }) => {
                (self.group, self.has_groups) = (row.unwrap_or_default(), true);
                Screen::Groups
            }
            To::Screen(At { entry: "list", about, row }) => {
                (self.among, self.row) = (Among::read(about)?, row.unwrap_or_default());
                Screen::List
            }
            To::Screen(At { entry: "games", row, .. }) => {
                (self.among, self.row) = (Among::games(), row.unwrap_or_default());
                Screen::List
            }
            To::Screen(At { entry: "find", .. }) => Self::find(),
            // For a file that an area opens too, when the person wants a mod for it.
            To::Screen(At { entry: "with", about, .. }) if !about.is_empty() => {
                self.among = Among::For(Line::whole(about)?);
                Screen::List
            }
            // The two that need a mod are for a favorite, an arrow and the way back, and are no entries.
            // A favorite has the name of the area and the mod, and no more.
            To::Screen(At { entry: "" | "open", about, .. }) if !about.is_empty() => {
                Self::opening(What::Key(Key::Mod(Text::whole(about)?)))
            }
            To::Screen(At { entry: "item", about, row }) if !about.is_empty() => {
                self.key = Some(Key::Mod(Text::whole(about)?));
                Screen::Item { selected: row.unwrap_or_default() }
            }
            To::File(path) if Self::CARD.opens(path) => Self::opening(What::Path(Line::whole(path)?)),
            To::File(path) => {
                self.among = Among::For(Line::whole(path)?);
                Screen::List
            }
            To::Errand(Errand::PickMod) => {
                (self.why, self.has_groups) = (Why::Pick, true);
                Screen::Groups
            }
            To::Errand(Errand::DeleteMod(path)) => {
                self.why = Why::Delete;
                Screen::Looking { path: path.clone() }
            }
            To::Screen(_) | To::Use(_) | To::Errand(_) => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        let failed = Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL };
        match &self.screen {
            Screen::NotDone { again: Again::Right { .. }, .. } => Nature { is_only_for_person: true, ..failed },
            Screen::Problem { .. } | Screen::NotDone { .. } => failed,
            Screen::Installing { .. } | Screen::Deleting { .. } => {
                Nature { says: Says::Signal(Signal::Working), is_awaited: true, ..Nature::STILL }
            }
            // It stays for as long as somebody takes to press what is on OK.
            Screen::Installed(_) => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(4000)), ..Nature::STILL }
            }
            Screen::Deleted { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(1000)), ..Nature::STILL }
            }
            // What a mod may do is only said with a key of the device, and so is whether to trust one that nobody known
            // signed, and which one it is. The no of a program is Back.
            Screen::Rights { .. } | Screen::Unknown { .. } | Screen::Newer { .. } => {
                Nature { is_only_for_person: true, ..Nature::STILL }
            }
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if matches!(self.screen, Screen::Find(_)) {
            return self.type_with(touch, is_ok, around);
        }
        if touch == Touch::Press(Button::Back) {
            return self.back();
        }
        if !is_ok {
            // The arrows of a switch do what OK does.
            let is_turn = matches!(touch, Touch::Press(Button::Left | Button::Right));
            return match self.screen {
                Screen::Rights { .. } if is_turn => self.turn_right(),
                Screen::Item { selected } if is_turn && self.is_on(selected, Doing::Favorite, around) => {
                    self.do_with(selected, around)
                }
                _ => self.go(touch, around),
            };
        }
        match &mut self.screen {
            Screen::Groups => self.choose_group(),
            Screen::List => self.choose(touch == Touch::Hold(Button::Ok)),
            Screen::Unknown { under, selected: 0 } => {
                let under = *under;
                self.back_to(under)
            }
            Screen::Unknown { under, .. } => {
                let under = *under;
                self.start(under, How::Trusted)
            }
            Screen::Newer { under, selected: 0 } => {
                self.screen = Screen::Unknown { under: *under, selected: 0 };
                Change::Opened.into()
            }
            Screen::Newer { under, .. } => {
                let under = *under;
                self.start(under, How::Newer)
            }
            Screen::Transmits { under } => {
                let under = *under;
                self.start(under, How::Told)
            }
            Screen::Delete { selected: 0, .. } => self.back(),
            Screen::Delete { selected, fits_trash } => {
                let how = Delete { is_for_good: *selected > usize::from(*fits_trash), keeps_files: false };
                let Some(key) = self.key.clone() else { return Change::Stay.into() };
                self.screen = Screen::Deleting { under: Under::Item, key, how, percent: None };
                Change::Opened.into()
            }
            Screen::Problem { under, refusal } => {
                let (under, refusal) = (*under, *refusal);
                self.mend(under, refusal)
            }
            Screen::NotDone { under, again, .. } => {
                let (under, again) = (*under, again.clone());
                self.do_again(under, again, around)
            }
            Screen::Installed(_) => self.start(Under::Nothing, How::Asking),
            Screen::Item { selected } => {
                let selected = *selected;
                self.do_with(selected, around)
            }
            Screen::Rights { .. } => self.turn_right(),
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.after_delete()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            // It can be written down already, and reading it again says so.
            Screen::Rights { change: change @ Some(_), .. } => {
                (*change, self.known) = (None, None);
                Change::Moved.into()
            }
            Screen::Opening { under, .. } | Screen::Leads { under, .. } => {
                let under = *under;
                self.back_to(under)
            }
            Screen::Installing { .. } | Screen::Deleting { under: Under::Nothing, .. } => Step::Leave,
            Screen::Looking { .. } => Step::Leave,
            Screen::Deleting { .. } if self.why == Why::Delete => Step::Leave,
            // It is all there or all gone, and reading it again says which.
            Screen::Deleting { .. } => {
                (self.known, self.screen) = (None, Screen::Item { selected: 0 });
                Change::Returned.into()
            }
            // Whoever looks for it gave up before there was all that this shows.
            _ => {
                let again = self.once_more();
                self.not_done(Under::Nothing, Reason::NotRead, again)
            }
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::Groups => self.groups.mods.is_none().then_some(Work::Groups),
            Screen::List => {
                let from = self.window.wants(self.row)?;
                Some(Work::List { among: self.among.clone(), from })
            }
            Screen::Opening { what, how, .. } => {
                Some(Work::Open { what: what.clone(), file: self.file().cloned(), how: *how })
            }
            // It goes on until the mod has left.
            Screen::Leads { .. } => {
                let what = What::Key(self.key.clone()?);
                Some(Work::Open { what, file: self.file().cloned(), how: How::Asking })
            }
            Screen::Rights { change: Some((right, is_allowed)), .. } => {
                Some(Work::Allow { key: self.key.clone()?, right: *right, is_allowed: *is_allowed })
            }
            Screen::Item { .. } | Screen::Details { .. } | Screen::Rights { .. } if self.known.is_none() => {
                Some(Work::About(What::Key(self.key.clone()?)))
            }
            Screen::Looking { path } => Some(Work::About(What::Path(path.clone()))),
            Screen::Installing { path, folder, is_unsigned, .. } => {
                Some(Work::Install { path: path.clone(), folder: folder.clone(), is_unsigned: *is_unsigned })
            }
            Screen::Deleting { key, how, .. } => Some(Work::Delete { key: key.clone(), how: *how }),
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Groups => self.groups = Groups::default(),
            Work::List { from, .. } => self.window.begins(*from),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Found(found @ Found::Deleted(_)) => {
                if let Work::Delete { key, .. } = work {
                    self.key = Some(key.clone());
                    self.is_deleted(around);
                }
                self.finds(found)
            }
            Told::Found(found) => self.finds(found),
            Told::Progress { done, total } => {
                if let Screen::Installing { percent, .. } | Screen::Deleting { percent, .. } = &mut self.screen {
                    *percent = (total > 0).then(|| (u64::from(done) * 100 / u64::from(total)).min(100) as u8);
                }
                Change::Progress.into()
            }
            Told::Over(Ending::Done) => self.is_done(around),
            Told::Over(Ending::Failed(code)) => self.failed(code),
            Told::Over(Ending::Stopped) => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match with {
            Returned::Left if let Screen::Led { under } = self.screen => self.back_to(under),
            // Its files may be others by now.
            Returned::Left => {
                match &mut self.screen {
                    Screen::Item { .. } => self.known = None,
                    // What they said yes to is over, and only a key says it again.
                    Screen::Rights { change, .. } if change.is_some() => (*change, self.known) = (None, None),
                    Screen::Opening { how, .. } => *how = How::Asking,
                    _ => {}
                }
                Change::Returned.into()
            }
            Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                let why = if code == ProblemCode::TooManyOpen { Reason::TooManyOpen } else { Reason::NotHere };
                let under = match self.screen {
                    Screen::Groups => Under::Groups,
                    Screen::List => Under::List,
                    _ => self.under(),
                };
                self.not_done(under, why, Again::Nothing)
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        if self.why != Why::Itself {
            return None;
        }
        match (&self.screen, &self.key) {
            (Screen::Groups, _) => Some(Spot::new("mods").on_row(self.group)),
            (Screen::List, _) if self.is_games() => Some(Spot::new("mods.games").on_row(self.row)),
            (Screen::List, _) => {
                let mut about = Line::default();
                // The longest is a path, and it fits.
                self.among.write(&mut |part| part.chars().for_each(|letter| _ = about.push(letter)));
                Some(Spot::new("mods.list").about(about).on_row(self.row))
            }
            (Screen::Item { selected }, Some(Key::Mod(id))) => {
                Some(Spot::new("mods.item").about(Line::of(id.as_str())).on_row(*selected))
            }
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        let mod_with = |id: &str, around: &mut Around<'_, '_, NoOptions>| match Text::whole(id) {
            _ if id.is_empty() => Err(around.refuses(Wrong::value("id"))),
            Some(id) => Ok(Key::Mod(id)),
            None => Err(ProblemCode::NotFound),
        };
        self.screen = match request {
            Request::AppGet(request) => {
                self.key = Some(mod_with(request.id, around)?);
                Screen::Details { is_alone: true, scroll: Scroll::default() }
            }
            Request::AppInstall(request) => {
                let is_folder = |name: &str| !name.contains(['/', '\\', ':']) && !name.starts_with('.');
                if !is_folder(request.group) {
                    return Err(around.refuses(Wrong::value("group")));
                }
                Screen::Installing {
                    path: Line::whole(request.path).ok_or_else(|| around.refuses(Wrong::too_long("path")))?,
                    folder: Text::whole(request.group).ok_or_else(|| around.refuses(Wrong::too_long("group")))?,
                    is_unsigned: request.may_be_unsigned,
                    percent: None,
                }
            }
            Request::AppDelete(request) => {
                let how = Delete { is_for_good: request.for_good, keeps_files: request.keep_files };
                Screen::Deleting { under: Under::Nothing, key: mod_with(request.id, around)?, how, percent: None }
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        match (&self.screen, &self.known) {
            (Screen::Details { .. }, Some(known)) => JobFound::AppGet(known.found()),
            (Screen::Installed(Installed { id, version, replaced }), _) => JobFound::AppInstall(AppInstallResult {
                id: id.as_str(),
                version: version.as_str(),
                replaced_version: replaced.as_ref().map(Text::as_str).unwrap_or_default(),
            }),
            (Screen::Deleted { number, .. }, _) => {
                JobFound::AppDelete(AppDeleteResult { trash: number.unwrap_or_default() })
            }
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::give_all(give);
    }
}
