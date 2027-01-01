// SPDX-License-Identifier: GPL-3.0-only

//! The files. Nothing here holds a list in memory while the card works, only where each of its rows is written.

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_files::{SAVED_HEADER, Saved, saved_header};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_stays::Stays;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Arrow, Arrows, Dolphin, Target};

use crate::{
    MENU, momentum,
    rows::{At, Row, Rows},
    seldom::move_old,
};

pub(crate) const OURS: &str = "oxiflipper/home.txt";
const FAVORITES: &str = "favorites.txt";
const THEIR_MENU: &str = ".int/.mainmenu_apps.txt";
pub(crate) const ARROWS: &str = ".int/.desktop_keybinds.txt";
pub(crate) const OLD_ARROWS: &str = ".int/.desktop.keybinds";
const DOLPHIN: &str = ".int/.dolphin.state";
pub(crate) const INT: Folder = Folder::new(".int");
const OXIFLIPPER: Folder = Folder::new("oxiflipper");
/// Where they were before, and where they are looked for now.
pub(crate) const MOVED: [(&str, &str); 8] = [
    (".config/favorites.txt", FAVORITES),
    (".config/mainmenu_apps.txt", THEIR_MENU),
    (".config/xtreme_menu.txt", THEIR_MENU),
    (".config/.desktop.keybinds", OLD_ARROWS),
    (".config/desktop.keybinds", OLD_ARROWS),
    (".config/desktop.settings", ".int/.desktop.settings"),
    (".config/dolphin.state", DOLPHIN),
    (".config/.dolphin.state", DOLPHIN),
];

const DOLPHIN_KIND: u8 = 0xd0;
const DOLPHIN_VERSION: u8 = 1;

/// The menu is what the person made of it, even when it is empty.
pub(crate) const OWN_MENU: &str = "Menu changed: true";

/// Room for the longest path, with what goes before it in our file.
const LONGEST: usize = 288;

/// One of the two lists that are kept row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum List {
    Favorites,
    Menu,
}

/// What of our file a line is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    List(List),
    Arrows,
}

impl List {
    pub(crate) const fn theirs(self) -> &'static str {
        match self {
            Self::Favorites => FAVORITES,
            Self::Menu => THEIR_MENU,
        }
    }

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Favorites => "Favorite",
            Self::Menu => "Menu",
        }
    }

    pub(crate) fn read_ours(self, line: &str) -> Option<Target> {
        let (kind, to) = line.strip_prefix(self.key())?.strip_prefix(": ")?.split_once(' ')?;
        Target::read(kind, to)
    }

    fn read_theirs(self, line: &str) -> Option<Target> {
        match self {
            Self::Favorites => momentum::favorite(line),
            Self::Menu if line.starts_with(momentum::MENU_HEADER) => None,
            Self::Menu => momentum::row(line),
        }
    }

    pub(crate) fn as_theirs(self, target: &Target) -> Option<&str> {
        match self {
            Self::Favorites => momentum::as_favorite(target),
            Self::Menu => momentum::as_row(target),
        }
    }

    pub(crate) fn row(self, target: &Target, at: At) -> Row {
        Row::new(target.id(), at, self.as_theirs(target).is_some())
    }

    /// What it has before anybody touched it.
    pub(crate) fn first(self) -> Rows {
        let mut rows = Rows::default();
        if self == Self::Menu {
            (0..)
                .map_while(|at| Some((at, first(at)?)))
                .for_each(|(at, target)| rows.push(self.row(&target, At::First(at))));
        }
        rows
    }
}

fn first(at: u8) -> Option<Target> {
    MENU.get(usize::from(at)).map(|place| Target::Place(Text::of(place.name)))
}

pub(crate) fn section(line: &str) -> Option<Section> {
    let key = line.split_once(':')?.0;
    match key {
        "Favorite" => Some(Section::List(List::Favorites)),
        "Menu" | "Menu changed" => Some(Section::List(List::Menu)),
        key => Arrow::ALL.into_iter().any(|arrow| momentum::key(arrow) == key).then_some(Section::Arrows),
    }
}

/// Whoever can read a file that is open: also while another one is saved.
pub(crate) trait Reads {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
}

impl Reads for Files<'_> {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.read(file, at, into).await
    }
}

/// Goes through a file line by line. One that is too long to mean anything here is left out.
pub(crate) struct Lines {
    /// Where the line that was read starts.
    pub at: u32,
    next: u32,
    length: usize,
    bytes: [u8; LONGEST],
}

impl Lines {
    pub const fn from(next: u32) -> Self {
        Self { at: 0, next, length: 0, bytes: [0; LONGEST] }
    }

    pub async fn next(&mut self, card: &mut impl Reads, file: &mut File) -> Result<bool, Error> {
        let mut is_torn = false;
        loop {
            self.at = self.next;
            let count = card.piece(file, self.at.into(), &mut self.bytes).await?;
            if count == 0 {
                return Ok(false);
            }
            let end = self.bytes[..count].iter().position(|byte| *byte == b'\n');
            self.length = end.unwrap_or(count);
            self.next += end.map_or(count, |end| end + 1) as u32;
            let is_over = end.is_some() || count < LONGEST;
            if is_over && !is_torn {
                return Ok(true);
            }
            is_torn = !is_over;
        }
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default().trim()
    }
}

/// Gives each line from this place on, with where it starts, until there is no more or `each` breaks.
async fn lines(
    card: &mut impl Reads,
    file: &mut File,
    from: u32,
    each: &mut dyn FnMut(u32, &str) -> ControlFlow<()>,
) -> Result<(), Error> {
    let mut lines = Lines::from(from);
    while lines.next(card, file).await? && each(lines.at, lines.text()).is_continue() {}
    Ok(())
}

/// By the folder that is ours to make when it is missing.
pub(crate) fn path(name: &str) -> Result<Path<'_>, Error> {
    let in_folder = |folder: Folder, start| name.strip_prefix(start).map(|rest| folder.path(rest));
    in_folder(OXIFLIPPER, "oxiflipper/").or_else(|| in_folder(INT, ".int/")).unwrap_or_else(|| Folder::CARD.path(name))
}

/// Nothing when it is not there, which is no fault.
pub(crate) async fn open(files: &mut Files<'_>, name: &str) -> Result<Option<File>, Error> {
    match files.open(path(name)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) async fn is_there(files: &mut Files<'_>, name: &str) -> Result<bool, Error> {
    match files.stat(path(name)?).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// A list as it is now: its rows, and the files where they are written.
pub(crate) struct Loaded {
    pub list: List,
    pub ours: Option<File>,
    pub theirs: Option<File>,
    pub rows: Rows,
}

impl Loaded {
    pub fn new(list: List) -> Self {
        Self { list, ours: None, theirs: None, rows: Rows::default() }
    }

    /// Into its own place, because whoever hands over a list has it twice.
    pub async fn read(&mut self, files: &mut Files<'_>) -> Result<(), Error> {
        let Self { list, ours, theirs, rows } = self;
        *ours = open(files, OURS).await?;
        *theirs = open(files, list.theirs()).await?;
        let mut is_own = *list == List::Favorites;
        if let Some(file) = ours {
            lines(files, file, 0, &mut |at, line| {
                is_own |= line == OWN_MENU;
                if let Some(target) = list.read_ours(line) {
                    rows.push(list.row(&target, At::Ours(at)));
                }
                ControlFlow::Continue(())
            })
            .await?;
        }
        if !is_own {
            *rows = list.first();
        }
        if let Some(file) = theirs {
            let mut their_rows = Rows::default();
            lines(files, file, 0, &mut |at, line| {
                if let Some(target) = list.read_theirs(line) {
                    their_rows.push(list.row(&target, At::Theirs(at)));
                }
                ControlFlow::Continue(())
            })
            .await?;
            *rows = rows.after(&their_rows);
        }
        Ok(())
    }

    pub async fn target(&mut self, card: &mut impl Reads, at: At) -> Result<Option<Target>, Error> {
        let (file, offset) = match at {
            At::Ours(offset) => (&mut self.ours, offset),
            At::Theirs(offset) => (&mut self.theirs, offset),
            At::First(at) => return Ok(first(at)),
            At::New => return Ok(None),
        };
        let Some(file) = file else { return Ok(None) };
        let (list, mut target) = (self.list, None);
        lines(card, file, offset, &mut |_, line| {
            target = if matches!(at, At::Ours(_)) { list.read_ours(line) } else { list.read_theirs(line) };
            ControlFlow::Break(())
        })
        .await?;
        Ok(target)
    }
}

/// Goes through a list, for whoever has something else to ask of the card between two rows.
pub struct Reading {
    loaded: Loaded,
    next: usize,
}

impl Reading {
    /// The menu without a file, or without a card, is as it comes.
    pub async fn new(files: &mut Files<'_>, list: List) -> Result<Self, Error> {
        let mut reading = Self::of(list);
        reading.read(files).await?;
        Ok(reading)
    }

    fn of(list: List) -> Self {
        Self { loaded: Loaded::new(list), next: 0 }
    }

    async fn read(&mut self, files: &mut Files<'_>) -> Result<(), Error> {
        let Loaded { list, .. } = self.loaded;
        match self.loaded.read(files).await {
            Err(Error::Gone) if list == List::Menu => {
                (self.loaded.ours, self.loaded.theirs) = (None, None);
                self.loaded.rows = list.first();
                Ok(())
            }
            read => read,
        }
    }

    /// Whether the files have more rows than the ones that come. There is room for the place of
    /// [`Favorites::MOST`](oxiflipper_ui::Favorites::MOST).
    pub const fn is_cut(&self) -> bool {
        self.loaded.rows.is_cut()
    }

    /// The next row, with its place in the list.
    pub async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<(usize, Target)>, Error> {
        while let Some(row) = self.loaded.rows.all().get(self.next).copied() {
            let at = self.next;
            self.next += 1;
            if let Some(target) = self.loaded.target(files, row.at()).await? {
                return Ok(Some((at, target)));
            }
        }
        Ok(None)
    }
}

/// Gives each row of a list, in its order, and says whether there are more: see [`Reading::is_cut`].
pub async fn each(
    files: &mut Files<'_>,
    list: List,
    mut each: impl FnMut(usize, Target) -> ControlFlow<()>,
) -> Result<bool, Error> {
    // Read where it stays, because what goes from place to place is on the stack twice.
    let mut reading = Reading::of(list);
    reading.read(files).await?;
    while let Some((at, target)) = reading.next(files).await? {
        if each(at, target).is_break() {
            break;
        }
    }
    Ok(reading.is_cut())
}

/// What is read whole when a card is put in.
#[derive(Default)]
pub struct Brought {
    pub arrows: Arrows,
    /// Nothing when the card has none, and then that of the device goes on.
    pub dolphin: Option<Dolphin>,
}

/// Reads what the other firmware left, from wherever its versions kept it.
pub async fn bring(files: &mut Files<'_>) -> Result<Brought, Error> {
    if has_old(files).await? {
        move_old(files).await?;
    }
    let mut arrows = Arrows::default();
    let dolphin = bring_each(files, |arrow, target| arrows.bring(arrow, target)).await?;
    Ok(Brought { arrows, dolphin })
}

/// Whether something is where an older version of the other firmware had it. Nothing of the card is read before that is
/// where it belongs, with [`Seldom::MovesOld`](crate::Seldom::MovesOld).
pub(crate) async fn has_old(files: &mut Files<'_>) -> Result<bool, Error> {
    for (from, _) in MOVED {
        if is_there(files, from).await? {
            return Ok(true);
        }
    }
    Ok(is_there(files, OLD_ARROWS).await? && !is_there(files, ARROWS).await?)
}

/// As [`bring`], for whoever has a place for the arrows, which is as they come before this.
pub(crate) async fn bring_each(
    files: &mut Files<'_>,
    arrow: impl FnMut(Arrow, Option<Target>),
) -> Result<Option<Dolphin>, Error> {
    arrows(files, arrow).await?;
    dolphin(files).await
}

pub(crate) fn arrow_of(line: &str) -> Option<(usize, &str)> {
    let (key, words) = line.split_once(':')?;
    let at = Arrow::ALL.into_iter().position(|arrow| momentum::key(arrow) == key)?;
    Some((at, words.trim()))
}

/// What an arrow does, in the words of our file. The outer nothing is for a line that says nothing.
fn our_arrow(words: &str) -> Option<Option<Target>> {
    match words.split_once(' ') {
        None => (words == "nothing").then_some(None),
        Some((kind, to)) => Target::read(kind, to).map(Some),
    }
}

/// Theirs count, but for those where we have something that they have no words for.
async fn arrows(files: &mut Files<'_>, mut bring: impl FnMut(Arrow, Option<Target>)) -> Result<(), Error> {
    let mut is_ours = [false; Arrow::ALL.len()];
    if let Some(mut file) = open(files, OURS).await? {
        lines(files, &mut file, 0, &mut |_, line| {
            if let Some((at, words)) = arrow_of(line)
                && let Some(target) = our_arrow(words)
            {
                is_ours[at] = momentum::as_arrow(target.as_ref()).is_none();
                bring(Arrow::ALL[at], target);
            }
            ControlFlow::Continue(())
        })
        .await?;
    }
    if let Some(mut file) = open(files, ARROWS).await? {
        lines(files, &mut file, 0, &mut |_, line| {
            if let Some((at, words)) = arrow_of(line)
                && !is_ours[at]
                && let Some(target) = momentum::arrow(words)
            {
                bring(Arrow::ALL[at], target);
            }
            ControlFlow::Continue(())
        })
        .await?;
    }
    Ok(())
}

async fn dolphin(files: &mut Files<'_>) -> Result<Option<Dolphin>, Error> {
    let Some(mut file) = open(files, DOLPHIN).await? else { return Ok(None) };
    let mut bytes = [0; SAVED_HEADER + Dolphin::SIZE + 1];
    let count = files.read(&mut file, 0, &mut bytes).await?;
    let saved = Saved::read(DOLPHIN_KIND, &bytes[..count]).ok().filter(|saved| saved.version == DOLPHIN_VERSION);
    Ok(saved.and_then(|saved| saved.data.try_into().ok()).map(Dolphin::read))
}

/// What [`Dolphin::write`] gives, in the file of both.
pub async fn keep_dolphin(files: &mut Files<'_>, state: &[u8; Dolphin::SIZE]) -> Result<(), Error> {
    let mut saving = files.save(path(DOLPHIN)?).await?;
    saving.write(&saved_header(DOLPHIN_KIND, DOLPHIN_VERSION, &[state])).await?;
    saving.write(state).await?;
    saving.finish().await
}
