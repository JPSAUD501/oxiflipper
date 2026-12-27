// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what does it with the files of the card.

use core::{cmp::Ordering, ops::ControlFlow};

use oxiflipper_animations::{Piece, Play};
use oxiflipper_design::{Line, Text};
use oxiflipper_packs::Slides;
use oxiflipper_ports::{
    Files, Folder, Listed,
    mods::{self, Among, Key, Mods},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_shortcuts::{KINDS, List, Reading, find};
use oxiflipper_storage::{Error, Place};
use oxiflipper_ui::{Language, Needs, Stays, Target, card_code};

use crate::{
    crashes,
    fresh::{self, Outcome, PART},
    record::Fact,
    rows::{Its, WINDOW},
};

/// What a path on the card begins with.
pub(crate) const CARD: &str = "/ext/";
/// In bytes, for a [`Line`].
const LONGEST: usize = 256;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Work {
    /// The rows of a list of the person from this one on, and how many there are.
    Rows { list: List, from: usize },
    /// The same for what is saved, in the order of the names.
    Files(Part),
    /// What was read or heard and waits to be saved.
    Waits,
    /// Whether anything is saved, for the first start.
    Things,
    /// What is in the last record of a problem.
    Record,
    /// The animations of the dolphin, for as long as it is on the screen. It is not for [`run`], but for
    /// [`play`](oxiflipper_animations::play), which waits for the clock and takes each new value.
    Play(Play),
    /// What the last update brought, while nobody told the person.
    Fresh(Language),
    /// One of the pictures that came with it.
    Slide(u8),
    /// Takes away what was shown of that.
    Sweep,
}

/// A file where an area keeps what was read or heard until the person saves it. It is there for as long as something waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Waiting {
    /// The buttons of a remote that was learned.
    Buttons,
    /// The signals that were heard.
    Heard,
    Recording,
}

impl Waiting {
    pub const ALL: [Self; 3] = [Self::Buttons, Self::Heard, Self::Recording];

    /// Without the folder of the card.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Buttons => "infrared/.draft.ir",
            Self::Heard => "subghz/.heard",
            Self::Recording => "subghz/.draft.sub",
        }
    }

    /// The screen that has it.
    pub const fn screen(self) -> &'static str {
        match self {
            Self::Buttons => "infrared.learned",
            Self::Heard | Self::Recording => "subghz",
        }
    }
}

/// Which of them are there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Waits {
    pub all: [bool; Waiting::ALL.len()],
    pub is_read: bool,
}

impl Waits {
    pub fn looks_again(&mut self) {
        self.is_read = false;
    }

    pub fn there(&self) -> impl Iterator<Item = Waiting> {
        Waiting::ALL.into_iter().zip(self.all).filter_map(|(one, is_there)| is_there.then_some(one))
    }
}

/// Things of the person that have a tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Shelf {
    Remotes,
    Cards,
}

/// Some of the files of a shelf, from about this one on.
#[derive(Clone, Debug, Stays)]
pub struct Part {
    pub shelf: Shelf,
    pub from: usize,
    /// It only counts at the start, so it makes no other value.
    pub edge: Edge,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        (self.shelf, self.from) == (other.shelf, other.from)
    }
}

impl Eq for Part {}

/// Where a part of a long list begins. A name says it, because the files are in no order on the card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Edge {
    First,
    From(Target),
    After(Target),
    Before(Target),
    Last,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Found {
    Row {
        /// Among those that are shown.
        index: usize,
        target: Target,
        is_there: bool,
    },
    /// It comes after the rows, because only the end of the list says it.
    Count(usize),
    Waits(Waits),
    /// Of the mod in this row. It comes last, and only of one that is there.
    Its {
        index: usize,
        its: Its,
    },
    Things(bool),
    Fact(Fact, Text<{ Fact::LONGEST }>),
    Piece(Piece),
    /// A part of a text or of a picture. What it is comes after all of them.
    Part {
        at: usize,
        bytes: [u8; PART],
    },
    Update {
        outcome: Outcome,
        /// Of the package: "Oxiflipper 1.3.0".
        name: Text<40>,
        /// How many bytes its words have.
        length: usize,
    },
    Slide {
        at: u8,
        slides: Slides,
    },
    BrokenSlide,
}

impl From<Piece> for Found {
    fn from(piece: Piece) -> Self {
        Self::Piece(piece)
    }
}

impl oxiflipper_ui::Work for Work {
    /// What [`Self::Sweep`] takes away is only there for this, and nothing of the person's.
    fn effect(&self) -> Effect {
        Effect::Reads
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Rows { .. }
            | Self::Files(_)
            | Self::Waits
            | Self::Things
            | Self::Record
            | Self::Play(_)
            | Self::Fresh(_)
            | Self::Slide(_)
            | Self::Sweep => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Rows { .. } => "home.rows",
            Self::Files(_) => "home.files",
            Self::Waits => "home.waits",
            Self::Things => "home.things",
            Self::Record => "home.record",
            Self::Play(_) => "home.dolphin",
            Self::Fresh(_) => "home.fresh",
            Self::Slide(_) => "home.slide",
            Self::Sweep => "home.sweep",
        }
    }

    fn becomes(&self, next: &Self) -> bool {
        matches!((self, next), (Self::Play(_), Self::Play(_)))
    }
}

/// A folder of a shelf, the end of the names in it, and the area that opens them.
struct Source {
    folder: Folder,
    name: &'static str,
    end: &'static str,
    area: &'static str,
}

const fn source(name: &'static str, end: &'static str, area: &'static str) -> Source {
    Source { folder: Folder::new(name), name, end, area }
}

static REMOTES: [Source; 1] = [source("infrared", ".ir", "infrared")];
static CARDS: [Source; 3] =
    [source("nfc", ".nfc", "nfc"), source("lfrfid", ".rfid", "rfid"), source("ibutton", ".ibtn", "ibutton")];

impl Shelf {
    const fn sources(self) -> &'static [Source] {
        match self {
            Self::Remotes => &REMOTES,
            Self::Cards => &CARDS,
        }
    }
}

impl Source {
    fn has(&self, name: &str) -> bool {
        name.len() > self.end.len() && !name.starts_with('.') && has_end(name, self.end)
    }
}

/// "assets" has what comes with the firmwares, and is not of the person.
fn is_own_folder(name: &str) -> bool {
    !name.starts_with('.') && !name.eq_ignore_ascii_case("assets")
}

fn has_end(name: &str, end: &str) -> bool {
    let start = name.len().checked_sub(end.len());
    start.is_some_and(|start| name.as_bytes()[start..].eq_ignore_ascii_case(end.as_bytes()))
}

/// Does one of those that end by themselves, and gives what it finds as it finds it. `has` is whether this device has a screen, because what
/// leads nowhere is not shown.
///
/// Whoever runs this writes first what waits in [`Favorites::next`](oxiflipper_ui::Favorites::next), or the rows are
/// those from before the last change.
pub async fn run(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    work: &Work,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Found),
) -> Result<(), ProblemCode> {
    match work {
        Work::Rows { list, from } => rows(files, mods, *list, *from, has, tell).await,
        Work::Files(part) => saved(files, part, has, tell).await,
        Work::Waits => waits(files, tell).await,
        Work::Things => things(files, tell).await,
        Work::Record => record(files, tell).await,
        Work::Play(_) => return Err(ProblemCode::Unsupported),
        Work::Fresh(language) => fresh::look(files, *language, tell).await,
        Work::Slide(at) => fresh::slide(files, *at, tell).await,
        Work::Sweep => fresh::sweep(files).await,
    }
    .map_err(card_code)
}

/// A place of an area that is not in this device is no row.
pub fn is_shown(target: &Target, has: &dyn Fn(&str) -> bool) -> bool {
    match target {
        Target::Place(name) => find(name.as_str()).is_some_and(|place| has(place.screen)),
        _ => true,
    }
}

async fn rows(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    list: List,
    from: usize,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Found),
) -> Result<(), Error> {
    let mut reading = Reading::new(files, list).await?;
    let mut count = 0;
    let mut keys: [Key; WINDOW] = core::array::from_fn(|_| Key::Mod(Text::default()));
    let (mut places, mut mods_here) = ([0; WINDOW], 0);
    while let Some((_, target)) = reading.next(files).await? {
        if !is_shown(&target, has) {
            continue;
        }
        if (from..from + WINDOW).contains(&count) {
            let is_there = is_there(files, &target).await?;
            if let Target::Mod(id) = &target {
                (keys[mods_here], places[mods_here]) = (Key::Mod(id.clone()), count);
                mods_here += 1;
            }
            tell(Found::Row { index: count, target, is_there });
        }
        count += 1;
    }
    tell(Found::Count(count));
    let keys = &keys[..mods_here];
    if !keys.is_empty() {
        let each = &mut |listed: mods::Listed| {
            for (_, index) in keys.iter().zip(places).filter(|(key, _)| **key == listed.key) {
                tell(Found::Its { index, its: Its { name: listed.name.clone(), icon: listed.icon } });
            }
            ControlFlow::Continue(())
        };
        // The rows are of use without it, and a mod that is gone says so when it opens.
        let _ = mods.list(Among::Keys(keys), 0, each).await;
    }
    Ok(())
}

/// Whether a mod is there is for the list of mods to say, when it opens.
pub(crate) async fn is_there(files: &mut Files<'_>, target: &Target) -> Result<bool, Error> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target else { return Ok(true) };
    let Some(Ok(path)) = path.as_str().strip_prefix(CARD).map(|path| Folder::CARD.path(path)) else { return Ok(false) };
    match files.stat(path).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound | Error::NotAFolder | Error::BadName) => Ok(false),
        // The menu is there without a card, and what is on the card is not.
        Err(Error::Gone) => Ok(false),
        Err(error) => Err(error),
    }
}

async fn waits(files: &mut Files<'_>, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    let mut waits = Waits { is_read: true, ..Waits::default() };
    for (one, is_there) in Waiting::ALL.into_iter().zip(&mut waits.all) {
        *is_there = match files.stat(Folder::CARD.path(one.path())?).await {
            Ok(info) => info.size > 0,
            Err(Error::NotFound | Error::Gone) => false,
            Err(error) => return Err(error),
        };
    }
    tell(Found::Waits(waits));
    Ok(())
}

/// Something on a shelf: its name, and which of the sources it is of. A folder that the person made opens in the list of
/// files, and its things are there.
#[derive(Clone)]
struct Entry {
    name: Line,
    source: usize,
    is_folder: bool,
}

impl Entry {
    fn of(shelf: Shelf, target: &Target) -> Option<Self> {
        let (folder, name) = target.parts().1.strip_prefix(CARD)?.rsplit_once('/')?;
        let source = shelf.sources().iter().position(|source| source.name == folder)?;
        Some(Self { name: Line::whole(name)?, source, is_folder: matches!(target, Target::Folder(_)) })
    }

    fn target(&self, shelf: Shelf) -> Target {
        let folder = shelf.sources()[self.source].name;
        let path = Line::from_format(format_args!("{CARD}{folder}/{}", self.name.as_str()));
        if self.is_folder { Target::Folder(path) } else { Target::Thing(path) }
    }

    /// As a person looks for a name: the folders first, and capital letters are no other ones. What is the same like that
    /// is told apart by its bytes, so that no two files have the same place.
    fn compare(&self, name: &str, source: usize, is_folder: bool) -> Ordering {
        fn letters(name: &str) -> impl Iterator<Item = char> {
            name.chars().flat_map(char::to_lowercase)
        }
        let own = self.name.as_str();
        let by_name = letters(own).cmp(letters(name)).then_with(|| own.cmp(name));
        is_folder.cmp(&self.is_folder).then(by_name).then(self.source.cmp(&source))
    }
}

/// The names nearest to one end of what was seen, in their order.
struct Nearest {
    entries: [Option<Entry>; WINDOW],
    count: usize,
    /// Those that come first, or those that come last.
    is_first: bool,
}

impl Nearest {
    fn add(&mut self, name: &str, source: usize, is_folder: bool) {
        let entries = self.entries[..self.count].iter().flatten();
        let at = entries.take_while(|entry| entry.compare(name, source, is_folder) == Ordering::Less).count();
        let is_full = self.count == WINDOW;
        let Some(name) = Line::whole(name) else { return };
        let entry = Some(Entry { name, source, is_folder });
        match (is_full, self.is_first) {
            (true, true) if at == WINDOW => {}
            (true, false) if at == 0 => {}
            // The first one gives its place.
            (true, false) => {
                self.entries[..at].rotate_left(1);
                self.entries[at - 1] = entry;
            }
            (is_full, _) => {
                self.count = if is_full { WINDOW } else { self.count + 1 };
                self.entries[at..self.count].rotate_right(1);
                self.entries[at] = entry;
            }
        }
    }
}

/// Goes once through the folders and keeps only the part that is asked for, however many files there are.
async fn saved(
    files: &mut Files<'_>,
    Part { shelf, edge, .. }: &Part,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Found),
) -> Result<(), Error> {
    let is_first = !matches!(edge, Edge::Before(_) | Edge::Last);
    let mark = match edge {
        Edge::From(target) | Edge::After(target) | Edge::Before(target) => Entry::of(*shelf, target),
        Edge::First | Edge::Last => None,
    };
    let mut nearest = Nearest { entries: [const { None }; WINDOW], count: 0, is_first };
    // Those before the part that is asked for, or before its end.
    let (mut before, mut count) = (0, 0);
    for (at, source) in shelf.sources().iter().enumerate().filter(|(_, source)| has(source.area)) {
        each(files, source.folder, &mut |listed| {
            // A name that has no room for its folder is none that could be opened.
            let fits = CARD.len() + source.name.len() + 1 + listed.name.len() <= LONGEST;
            let is_folder = listed.info.is_folder;
            let is_wanted = if is_folder { is_own_folder(listed.name) } else { source.has(listed.name) };
            if listed.is_cut || !fits || !is_wanted {
                return ControlFlow::Continue(());
            }
            count += 1;
            let is_wanted = match (edge, mark.as_ref().map(|mark| mark.compare(listed.name, at, is_folder))) {
                (Edge::From(_), Some(order)) => order != Ordering::Greater,
                (Edge::After(_), Some(order)) => order == Ordering::Less,
                (Edge::Before(_), Some(order)) => order == Ordering::Greater,
                _ => true,
            };
            if is_wanted {
                nearest.add(listed.name, at, is_folder);
            }
            before += usize::from(is_wanted != is_first);
            ControlFlow::Continue(())
        })
        .await?;
    }
    let first = if is_first { before } else { before.saturating_sub(nearest.count) };
    for (index, entry) in (first..).zip(nearest.entries.iter().flatten()) {
        tell(Found::Row { index, target: entry.target(*shelf), is_there: true });
    }
    tell(Found::Count(count));
    Ok(())
}

/// A folder that is not there has nothing in it.
async fn each(
    files: &mut Files<'_>,
    folder: Folder,
    each: &mut dyn FnMut(Listed<'_>) -> ControlFlow<()>,
) -> Result<(), Error> {
    match files.list(folder.itself(), Place::START, each).await {
        Err(Error::NotFound) => Ok(()),
        done => done.map(drop),
    }
}

async fn things(files: &mut Files<'_>, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    const SIGNALS: Folder = Folder::new("subghz");
    let mut has_some = false;
    let folders = REMOTES.iter().chain(&CARDS).map(|source| source.folder).chain([SIGNALS]);
    for folder in folders {
        each(files, folder, &mut |listed| {
            let is_thing = |name: &str| !name.starts_with('.') && KINDS.iter().any(|kind| has_end(name, kind.end));
            has_some |= !listed.info.is_folder && is_thing(listed.name);
            if has_some { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        })
        .await?;
        if has_some {
            break;
        }
    }
    tell(Found::Things(has_some));
    Ok(())
}

/// The last one is the one of now.
async fn record(files: &mut Files<'_>, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    let mut last = [crashes::Name::default()];
    if crashes::before(files, None, &mut last).await? == 0 {
        return Err(Error::NotFound);
    }
    crashes::read(files, last[0].as_str(), &mut |fact, value| tell(Found::Fact(fact, Text::of(value)))).await
}
