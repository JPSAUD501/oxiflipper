// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_calls::{Asked, NO_MORE, REQUEST, What, Writer, put_entry, put_reply};
use oxiflipper_design::{Line, inside, is_same_name};
use oxiflipper_kit::{DateTime, Entry, Over, Right, Rights, Space, Trouble, shipped_name};
use oxiflipper_ports::{Card, Folder, Missed, Path, PlainFiles, ROOM, Saving, Stand};
use oxiflipper_storage::{Error, File, Place, Stamp};

use crate::shipped::{Shelf, Shipped};

/// The folder of an app on the card, the file that the person chose last, and the rest of the card as far as they allowed
/// it. The app knows it as [`oxiflipper_kit::Files`]. A name that it gives is a text from anywhere, and what is here decides
/// whether there is something of the app behind it.
///
/// While it saves, nobody else has the card. That ends with the time that the app has for an event.
pub struct Home<'c> {
    card: &'c dyn Card,
    /// From the root of the card: `apps_data/` and what its package says.
    folder: Line,
    rights: Rights,
    /// As the app hears of it. It may always read this one.
    chosen: Option<Line>,
    shipped: Option<Shipped>,
}

/// What an app has open on the card from one errand to the next.
#[derive(Default)]
pub(crate) struct Open<'c> {
    /// It saves this. Only what belongs to it may come until it is over.
    pub saves: Option<Saving<'c>>,
    /// This file gets longer, and so many parts more until the app hears how far it is.
    pub grows: Option<(File, u8)>,
}

/// Why an app does not get what it asked for, wherever that comes from.
pub(crate) struct Why(pub Trouble);

impl From<Trouble> for Why {
    fn from(why: Trouble) -> Self {
        Self(why)
    }
}

impl From<Error> for Why {
    fn from(why: Error) -> Self {
        Self(trouble(why))
    }
}

impl From<Missed> for Why {
    fn from(why: Missed) -> Self {
        match why {
            Missed::Card(error) => error.into(),
            // Nobody hears this any more.
            Missed::Stopped => Self(Trouble::Gone),
        }
    }
}

const ALL: &str = "apps_data/";
/// What a name starts with that is from the root of the card.
const TOP: &str = "/ext";

/// To find the end of a large file takes a while, so that is not done for each part of 8 KB. These take a third of a second
/// or so, and others have the card between them.
const PARTS: u8 = 32;
/// So many of them are one errand.
const STEP: u8 = 8;

impl<'c> Home<'c> {
    /// `folder` is from a [`Card`](oxiflipper_calls::Card), so it is one name. `rights` are those that the person gave.
    /// `chosen` is the file that they opened the app with: `/ext/nfc/Casa.nfc`.
    pub fn new(card: &'c dyn Card, folder: &str, rights: Rights, chosen: Option<&str>) -> Option<Self> {
        let mut home = Line::of(ALL);
        if folder.is_empty() || folder.contains('/') || !home.push_all(folder) {
            return None;
        }
        let chosen = match chosen {
            Some(chosen) => Some(Line::whole(chosen)?),
            None => None,
        };
        Some(Self { card, folder: home, rights, chosen, shipped: None })
    }

    /// Lets the app read what comes with it. `package` is the file that it was loaded from: `/ext/apps/Tools/totp.oxi`.
    pub fn with_shipped(self, package: &str, shelf: Shelf) -> Option<Self> {
        let package = Line::whole(from_top(package)?)?;
        Some(Self { shipped: Some(Shipped { package, shelf }), ..self })
    }

    /// The whole path of a file that the app wants to have opened next, as [`Did::Open`](oxiflipper_calls::Did::Open) has
    /// it: `/ext/apps_data/totp/keys.txt` for `keys.txt`. It is one that the app may read itself, and nobody knows yet
    /// whether it is there.
    pub fn whole(&self, file: &str) -> Result<Line, Trouble> {
        let mut inner = Line::EMPTY;
        let place = self.place_to_read(file, &mut inner)?;
        let mut whole = Line::of(TOP);
        if whole.push('/') && whole.push_all(place.rest()) { Ok(whole) } else { Err(Trouble::BadName) }
    }

    pub(crate) fn may(&self, right: Right) -> bool {
        self.rights.has(right)
    }

    /// The person chose this file in a list of the whole card. From now on the app may read this one, and not the one from
    /// before.
    pub fn choose(&mut self, file: &Line) {
        self.chosen = Some(file.clone());
    }

    const fn files<'t>(&self, here: Stand<'t>) -> PlainFiles<'t>
    where
        'c: 't,
    {
        PlainFiles::new(self.card, here)
    }

    /// Where a name of the app is on the card. There is none for what it has no right to. Without a `right` it is not the
    /// app that wants to know, but the person who chooses a file.
    fn path<'n>(&self, name: &str, right: Option<Right>, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        if name.starts_with('/') {
            let inner = if name == TOP { "" } else { from_top(name).ok_or(Trouble::BadName)? };
            let path = on_card(whole, "", inner)?;
            let may = right.is_none_or(|right| self.rights.has(right)) || self.is_own(path.rest());
            return if may { Ok(path) } else { Err(Trouble::NotAllowed) };
        }
        // It has to be a path by itself. Behind the folder, one that starts with a `/` would only look like it.
        Folder::CARD.path(name).map_err(trouble)?;
        on_card(whole, self.folder.as_str(), name)
    }

    /// Whether this is the folder of the app, or something in it.
    fn is_own(&self, path: &str) -> bool {
        inside(path, self.folder.as_str()).is_some()
    }

    /// The same for something that is read, which the person may have chosen.
    fn place_to_read<'n>(&self, name: &str, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        if self.chosen.as_ref().is_some_and(|chosen| is_same_name(chosen.as_str(), name)) {
            return on_card(whole, "", from_top(name).ok_or(Trouble::BadName)?);
        }
        self.path(name, Some(Right::AllFiles), whole)
    }

    /// The same for something that is made, changed or taken away. The folder of the app and the card itself are not.
    fn place_to_change<'n>(&self, name: &str, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        if shipped_name(name).is_some() {
            return Err(Trouble::Protected);
        }
        let path = self.path(name, Some(Right::Write), whole)?;
        let is_itself = path.rest().is_empty() || is_same_name(path.rest(), self.folder.as_str());
        if is_itself { Err(Trouble::BadName) } else { Ok(path) }
    }
}

/// What the card is asked for, by whoever has a stack to wait on.
impl<'c> Home<'c> {
    /// Does what the app asked of its files, and says how long the answer is that is in `answer` then. It is longer than the
    /// longest request.
    pub(crate) fn order(
        &self,
        here: Stand<'_>,
        asked: &Asked<'_>,
        open: &mut Open<'c>,
        answer: &mut [u8],
    ) -> Result<usize, Why> {
        let files = self.files(here);
        let &Asked { what, name, other, at, most, over, bytes, .. } = asked;
        let (mut one, mut two) = (Line::EMPTY, Line::EMPTY);
        // What the answer has besides that it went well, and in how many bytes.
        let (number, width) = match what {
            What::List => return self.answer_list(files, name, at, answer),
            What::Read | What::Size if let Some(name) = shipped_name(name) => {
                let shipped = self.shipped.as_ref().ok_or(Trouble::Gone)?;
                let (place, size) = shipped.find(files, name)?;
                if what == What::Size {
                    (size, 4)
                } else {
                    let count = usize::try_from(size.saturating_sub(at)).unwrap_or(usize::MAX).min(most.into());
                    let mut package = files.open(Folder::CARD.path(shipped.package.as_str())?)?;
                    return read(files, &mut package, place + u64::from(at), count, answer);
                }
            }
            What::Read => {
                let mut file = files.open(self.place_to_read(name, &mut one)?)?;
                return read(files, &mut file, at.into(), most.into(), answer);
            }
            What::Size => {
                let info = files.stat(self.place_to_read(name, &mut one)?)?;
                if info.is_folder {
                    return Err(Trouble::BadName.into());
                }
                (up_to(info.size), 4)
            }
            What::Space => {
                let found = files.space()?;
                let mut to = Writer::new(answer);
                put_reply(&mut to, Ok(()));
                to.put(Space { total: found.total, free: found.free });
                return Ok(to.length());
            }
            What::Save => {
                let place = self.place_to_change(name, &mut one)?;
                if over == Over::Nothing && files.find(place)?.is_some() {
                    return Err(Trouble::Taken.into());
                }
                make_way_to(files, place)?;
                open.saves = Some(Saving::begin(self.card, here, place)?);
                (0, 0)
            }
            What::Write => {
                let place = self.place_to_change(name, &mut one)?;
                let mut file = files.open(place)?;
                let left = files.stat(place)?.size.saturating_sub(at.into());
                let count = usize::try_from(left).unwrap_or(usize::MAX).min(bytes.len());
                files.write(&mut file, at.into(), &bytes[..count])?;
                (count as u32, 2)
            }
            What::Add => {
                let (mut file, end) = open_to_add(files, self.place_to_change(name, &mut one)?)?;
                files.write(&mut file, end, bytes)?;
                (0, 0)
            }
            What::AddFrom => {
                let mut other = files.open(self.place_to_read(other, &mut two)?)?;
                let (mut file, end) = open_to_add(files, self.place_to_change(name, &mut one)?)?;
                let (piece, most, mut done) = (&mut answer[..ROOM], usize::from(most), 0);
                while done < most {
                    let room = piece.len().min(most - done);
                    let count = files.read(&mut other, u64::from(at) + done as u64, &mut piece[..room])?;
                    files.write(&mut file, end + done as u64, &piece[..count])?;
                    done += count;
                    if count < room {
                        break;
                    }
                }
                (done as u32, 2)
            }
            What::Shorten => {
                files.shorten(&mut files.open(self.place_to_change(name, &mut one)?)?, at.into())?;
                (0, 0)
            }
            What::Lengthen => {
                let place = self.place_to_change(name, &mut one)?;
                let (mut file, mut left) = match open.grows.take() {
                    Some(grows) => grows,
                    None => (files.open(place)?, PARTS),
                };
                let (mut length, end) = (0, left - STEP);
                while left > end && length < at.into() {
                    length = files.lengthen(&mut file, at.into())?;
                    left -= 1;
                }
                if left > 0 && length < at.into() {
                    open.grows = Some((file, left));
                }
                (up_to(length), 4)
            }
            What::Replace | What::Rename => {
                let (from, to) = (self.place_to_change(name, &mut one)?, self.place_to_change(other, &mut two)?);
                if what == What::Replace {
                    files.replace(from, to)?
                } else {
                    files.rename(from, to)?
                }
                (0, 0)
            }
            What::Delete => {
                files.delete(self.place_to_change(name, &mut one)?)?;
                (0, 0)
            }
            What::MakeFolder => {
                // Its own folder may be missing too.
                let place = self.path(name, Some(Right::Write), &mut one)?;
                if !place.rest().is_empty() {
                    make_way_to(files, place)?;
                    match files.make_folder(place) {
                        Err(Missed::Card(Error::Exists)) if files.stat(place).is_ok_and(|info| info.is_folder) => {}
                        made => made?,
                    }
                }
                (0, 0)
            }
            // Nobody brings another one here.
            _ => return Err(Trouble::NotAllowed.into()),
        };
        answer[0] = 0;
        answer[1..5].copy_from_slice(&number.to_le_bytes());
        Ok(1 + width)
    }

    fn answer_list(&self, files: PlainFiles<'_>, folder: &str, from: u32, answer: &mut [u8]) -> Result<usize, Why> {
        let mut to = Writer::new(&mut answer[..REQUEST]);
        put_reply(&mut to, Ok(()));
        let next_at = to.length();
        to.put(NO_MORE);
        let mut next = NO_MORE;
        let mut each = |entry: Entry<'_>| {
            let has_room = put_entry(&mut to, entry);
            if !has_room {
                next = entry.place;
            }
            has_room
        };
        match shipped_name(folder) {
            Some(folder) => self.shipped.as_ref().ok_or(Trouble::Gone)?.list(files, folder, from, &mut each)?,
            None => self.list(files, folder, Some(Right::AllFiles), from, &mut each)?,
        }
        let length = to.length();
        answer[next_at..][..4].copy_from_slice(&next.to_le_bytes());
        Ok(length)
    }

    /// What is in a folder, for the person: what they see to choose from does not depend on what the app may do.
    pub(crate) fn look(
        &self,
        here: Stand<'_>,
        folder: &str,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> Result<(), Trouble> {
        self.list(self.files(here), folder, None, 0, each).map_err(|Why(trouble)| trouble)
    }

    /// Whether there is something with this name of the app. What cannot be looked at counts as not there.
    pub(crate) fn has(&self, here: Stand<'_>, name: &str) -> bool {
        let mut whole = Line::EMPTY;
        let place = self.path(name, None, &mut whole);
        place.is_ok_and(|place| self.files(here).stat(place).is_ok())
    }

    /// Where on the card this is, as a path from its root, for a driver that reads or writes a file by itself. For one that
    /// `is_written` the folders are there then.
    pub(crate) fn place(&self, here: Stand<'_>, name: &str, is_written: bool) -> Result<Line, Why> {
        let mut whole = Line::EMPTY;
        if is_written {
            make_way_to(self.files(here), self.place_to_change(name, &mut whole)?)?;
        } else {
            self.place_to_read(name, &mut whole)?;
        }
        Ok(whole)
    }

    fn list(
        &self,
        files: PlainFiles<'_>,
        folder: &str,
        right: Option<Right>,
        from: u32,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> Result<(), Why> {
        let mut whole = Line::EMPTY;
        let place = self.path(folder, right, &mut whole)?;
        let found = files.list(place, Place::at(from), &mut |listed| {
            let entry = Entry {
                name: listed.name,
                is_folder: listed.info.is_folder,
                size: up_to(listed.info.size),
                changed: date(listed.info.modified),
                place: listed.place.number(),
            };
            if each(entry) { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
        });
        match found {
            // An app that never saved has no folder yet.
            Err(Missed::Card(Error::NotFound)) if is_same_name(place.rest(), self.folder.as_str()) => Ok(()),
            found => Ok(found.map(drop)?),
        }
    }
}

/// Reads at most so much right behind the word that it went well, and says how long both are.
fn read(files: PlainFiles<'_>, file: &mut File, at: u64, most: usize, answer: &mut [u8]) -> Result<usize, Why> {
    answer[0] = 0;
    Ok(1 + files.read(file, at, &mut answer[1..][..most.min(REQUEST)])?)
}

/// Opens a file, or makes one, and says where it ends.
fn open_to_add(files: PlainFiles<'_>, place: Path<'_>) -> Result<(File, u64), Why> {
    match files.open(place) {
        Ok(file) => Ok((file, files.stat(place)?.size)),
        Err(Missed::Card(Error::NotFound)) => {
            make_way_to(files, place)?;
            Ok((files.create(place)?, 0))
        }
        Err(missed) => Err(missed.into()),
    }
}

/// Makes the folders that this file is in, as far as they are not there.
fn make_way_to(files: PlainFiles<'_>, file: Path<'_>) -> Result<(), Why> {
    let file = file.rest();
    let Some((parent, _)) = file.rsplit_once('/') else { return Ok(()) };
    if files.stat(Folder::CARD.path(parent)?) != Err(Missed::Card(Error::NotFound)) {
        return Ok(());
    }
    for (end, _) in file.match_indices('/') {
        match files.make_folder(Folder::CARD.path(&file[..end])?) {
            Ok(()) | Err(Missed::Card(Error::Exists)) => {}
            Err(missed) => return Err(missed.into()),
        }
    }
    Ok(())
}

/// A size as an app knows one.
fn up_to(size: u64) -> u32 {
    u32::try_from(size).unwrap_or(u32::MAX)
}

/// None is what a file gets when nobody knows the time, or a date that no calendar has.
fn date(stamp: Stamp) -> Option<DateTime> {
    let Stamp { year, month, day, hour, minute, second } = stamp;
    let date = DateTime::new([year, month.into(), day.into()], [hour, minute, second]);
    date.filter(|_| stamp != Stamp::EARLIEST)
}

/// What comes after `/ext/`.
fn from_top(name: &str) -> Option<&str> {
    name.strip_prefix(TOP)?.strip_prefix('/')
}

/// A place on the card, unless there are keys of the person's phones and computers. No right opens those.
fn on_card<'n>(whole: &'n mut Line, folder: &str, name: &str) -> Result<Path<'n>, Trouble> {
    *whole = Line::EMPTY;
    let between = if folder.is_empty() || name.is_empty() { "" } else { "/" };
    if ![folder, between, name].into_iter().all(|part| whole.push_all(part)) {
        return Err(Trouble::BadName);
    }
    let path = Folder::CARD.path(whole.as_str()).map_err(trouble)?;
    if has_pairings(path.rest()) { Err(Trouble::NotAllowed) } else { Ok(path) }
}

/// Whether this is a file of pairings, as Momentum and we name them, or in the folder of the system. FAT gives each file a
/// short name too, such as `BT_HID~1.KEY`.
fn has_pairings(path: &str) -> bool {
    let begins = |name: &[u8], with: &[u8]| name.get(..with.len()).is_some_and(|all| all.eq_ignore_ascii_case(with));
    let ends = |name: &[u8], with: &[u8]| {
        name.len().checked_sub(with.len()).is_some_and(|at| name[at..].eq_ignore_ascii_case(with))
    };
    let top = path.split('/').next().unwrap_or_default().as_bytes();
    let name = path.rsplit('/').next().unwrap_or_default().trim_start_matches('.').as_bytes();
    let is_short = name.contains(&b'~') && (ends(name, b".key") || ends(name, b".bad"));
    let is_keys = ends(name, b".keys") || ends(name, b".keys.bad") || is_short;
    top.eq_ignore_ascii_case(b".int") || begins(top, b"int~") || begins(name, b"bt") && is_keys
}

/// What an app hears when the card says this.
pub fn trouble(error: Error) -> Trouble {
    match error {
        Error::Gone | Error::Unknown => Trouble::NoCard,
        Error::Full | Error::FolderFull | Error::TooLarge | Error::NoLog => Trouble::Full,
        Error::Exists => Trouble::Taken,
        Error::NotFound | Error::Changed => Trouble::Gone,
        Error::Protected | Error::Locked | Error::NotEmpty => Trouble::Protected,
        Error::BadName | Error::NotAFolder | Error::IsAFolder | Error::Inside => Trouble::BadName,
        Error::Damaged | Error::Corrupt => Trouble::Damaged,
        Error::InUse | Error::Unfinished => Trouble::InUse,
    }
}
