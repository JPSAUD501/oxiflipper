// SPDX-License-Identifier: GPL-3.0-only

//! Does what the first screen wants of the card. All of it is about files, so where the flash is small its code is on the
//! card too, and nothing that is always there leads here.

use core::{cmp::Ordering, ops::ControlFlow};

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{
    Files, Folder, Listed, apart,
    mods::{self, Among, Key, Mods},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{KINDS, List, Reading, has_target, waits};
use oxiflipper_storage::{Error, Place};
use oxiflipper_ui::{Target, card_code};

use crate::{
    rows::{Its, WINDOW},
    untold,
    work::{CARD, Edge, Found, Look, Part, Seen, Shelf, Side, Work, is_shown},
};

/// In bytes, for a [`Line`].
const LONGEST: usize = 256;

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
    // Each has the stack for itself, or the one for the rows would be there with the room of all others.
    match work {
        Work::Rows(look) => return rows(files, mods, look, has, &mut |seen| tell(Found::Row(seen))).await,
        Work::Waits => apart(|| waits(files)).await.map(|all| tell(Found::Waits(all))),
        Work::Play(_) => return Err(ProblemCode::Unsupported),
        Work::Untold { is_first } => {
            apart(|| untold::look(files, *is_first)).await.map(|has_some| tell(Found::Untold(has_some)))
        }
        Work::Sweep => apart(|| untold::sweep(files)).await,
    }
    .map_err(card_code)
}

/// What both areas want of the lists.
pub(crate) async fn rows(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    look: &Look,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Seen),
) -> Result<(), ProblemCode> {
    match look {
        Look::List { list, from } => apart(|| listed(files, mods, *list, *from, has, tell)).await,
        Look::Files(part) => apart(|| saved(files, part, has, tell)).await,
    }
    .map_err(card_code)
}

async fn listed(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    list: List,
    from: usize,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Seen),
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
            let is_there = has_target(files, &target).await?;
            if let Target::Mod(id) = &target {
                (keys[mods_here], places[mods_here]) = (Key::Mod(id.clone()), count);
                mods_here += 1;
            }
            tell(Seen::Row { index: count, target, is_there });
        }
        count += 1;
    }
    tell(Seen::Count(count));
    let keys = &keys[..mods_here];
    if !keys.is_empty() {
        let each = &mut |listed: mods::Listed| {
            for (_, index) in keys.iter().zip(places).filter(|(key, _)| **key == listed.key) {
                tell(Seen::Its { index, its: Its { name: listed.name.clone(), icon: listed.icon } });
            }
            ControlFlow::Continue(())
        };
        // The rows are of use without it, and a mod that is gone says so when it opens.
        let _ = mods.list(Among::Keys(keys), 0, each).await;
    }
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
        let before = entries.take_while(|entry| entry.compare(name, source, is_folder) == Ordering::Less).count();
        // When there is no room, the one that is the furthest from the end gives its place.
        let (mut at, to) = match (self.count == WINDOW, self.is_first) {
            (false, _) => (self.count, before),
            (true, true) if before < WINDOW => (WINDOW - 1, before),
            (true, false) if before > 0 => (0, before - 1),
            (true, _) => return,
        };
        let Some(name) = Line::whole(name) else { return };
        self.entries[at] = Some(Entry { name, source, is_folder });
        self.count = self.count.max(at + 1);
        while at != to {
            let next = if at < to { at + 1 } else { at - 1 };
            self.entries.swap(at, next);
            at = next;
        }
    }
}

/// Goes once through the folders and keeps only the part that is asked for, however many files there are.
async fn saved(
    files: &mut Files<'_>,
    Part { shelf, edge, .. }: &Part,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Seen),
) -> Result<(), Error> {
    let is_first = !matches!(edge, Edge::At(Side::Before, _) | Edge::Last);
    let mark = match edge {
        Edge::At(_, target) => Entry::of(*shelf, target),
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
                (Edge::At(Side::From, _), Some(order)) => order != Ordering::Greater,
                (Edge::At(Side::After, _), Some(order)) => order == Ordering::Less,
                (Edge::At(Side::Before, _), Some(order)) => order == Ordering::Greater,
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
        tell(Seen::Row { index, target: entry.target(*shelf), is_there: true });
    }
    tell(Seen::Count(count));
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

/// Whether anything of the person is there, for the first start.
pub async fn things(files: &mut Files<'_>, tell: &mut dyn FnMut(bool)) -> Result<(), Error> {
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
    tell(has_some);
    Ok(())
}
