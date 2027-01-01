// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;
use core::ops::ControlFlow;
use oxiflipper_stays::Stays;

use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Data, Line as Written, Place as TextPlace, header};
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::{Error, Place, Stamp};

use crate::folders::{First, clear, family, find_free, first, is_in, is_taken, join, make_way, split};

pub const FOLDER: &str = "/ext/.trash";

/// How many things there may be in it.
pub const MOST: u32 = 200;

/// How many ends a thing can have. No area has as many.
const PARTS: usize = 8;

/// Who deleted it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Who {
    Person,
    /// An agent, a script or the update, by its name. It is empty when nobody said it.
    Program(Text<32>),
    /// There is no record.
    Unknown,
}

/// What goes to the trash.
#[derive(Clone, Copy, Debug)]
pub struct Put<'a> {
    pub path: &'a str,
    /// The ends of its other files, which go with it.
    pub parts: &'a [&'a str],
    /// A file or a folder from another place that goes with it, such as the files that a mod keeps.
    pub with: Option<&'a str>,
    pub who: &'a Who,
    pub when: Stamp,
    /// With all that is in it, and in what goes with it.
    pub bytes: u64,
    /// The row that it had among the favorites.
    pub favorite: Option<u32>,
}

/// What is in the trash.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Kept {
    pub name: Line,
    pub is_folder: bool,
    /// The folder. There is none without a record.
    pub was_in: Option<Line>,
    pub when: Option<Stamp>,
    pub who: Who,
    pub bytes: Option<u64>,
    pub favorite: Option<u32>,
    parts: Text<64>,
    with: Option<Line>,
}

impl Kept {
    /// A file with a record.
    pub fn new(name: Line, was_in: Line, when: Stamp, who: Who) -> Self {
        let (was_in, when) = (Some(was_in), Some(when));
        let (parts, with) = (Text::default(), None);
        Self { name, is_folder: false, was_in, when, who, bytes: None, favorite: None, parts, with }
    }
}

/// Where a thing is again.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Back {
    pub path: Line,
    pub is_folder: bool,
    pub favorite: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Totals {
    pub things: u32,
    pub bytes: u64,
}

/// How many bytes it may hold on a card of this size: a tenth of it, and at most 1 GB.
pub fn room(card: u64) -> u64 {
    (card / 10).min(1 << 30)
}

/// What is in [`FOLDER`], by its name. Whatever else is there is not ours.
#[derive(Clone, Copy)]
pub(crate) enum Entry {
    Thing(u32),
    Record { id: u32, bytes: u64 },
}

impl Entry {
    pub(crate) fn of(name: &str, is_folder: bool) -> Option<Self> {
        let entry = match name.strip_suffix(".txt").and_then(|name| name.split_once('-')) {
            Some((id, bytes)) if !is_folder => Self::Record { id: id.parse().ok()?, bytes: bytes.parse().ok()? },
            None if is_folder => Self::Thing(name.parse().ok()?),
            _ => return None,
        };
        // "012" is not the one with the number 12.
        (split(entry.path().as_str()).1 == name).then_some(entry)
    }

    pub(crate) fn path(self) -> Line {
        // There is room for all of it.
        let mut path = Line::of(FOLDER);
        _ = path.push('/') && path.push_number(self.id().into());
        if let Self::Record { bytes, .. } = self {
            _ = path.push('-') && path.push_number(bytes) && path.push_all(".txt");
        }
        path
    }

    pub(crate) const fn id(self) -> u32 {
        match self {
            Self::Thing(id) | Self::Record { id, .. } => id,
        }
    }
}

/// Goes over all of it once, in no order.
async fn scan(files: &mut Files<'_>, mut each: impl FnMut(Entry)) -> Result<(), Error> {
    let end = files.list(Path::named(FOLDER)?, Place::START, |listed| {
        if let Some(entry) = Entry::of(listed.name, listed.info.is_folder).filter(|_| !listed.is_cut) {
            each(entry);
        }
        ControlFlow::Continue(())
    });
    match end.await {
        // Nothing was ever deleted on this card.
        Ok(_) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

/// How many bytes its record says that it has, which is a part of the name of the record.
async fn size_of(files: &mut Files<'_>, of: u32) -> Result<Option<u64>, Error> {
    let mut size = None;
    scan(files, |entry| match entry {
        Entry::Record { id, bytes } if id == of => size = Some(bytes),
        _ => {}
    })
    .await?;
    Ok(size)
}

pub async fn totals(files: &mut Files<'_>) -> Result<Totals, Error> {
    let mut all = Totals::default();
    scan(files, |entry| match entry {
        Entry::Thing(_) => all.things += 1,
        Entry::Record { bytes, .. } => all.bytes = all.bytes.saturating_add(bytes),
    })
    .await?;
    Ok(all)
}

/// The numbers of what is in the trash, the last one first, from the one before this number on. Gives how many there
/// are, which is less than there is room for only at the end.
pub async fn page(files: &mut Files<'_>, before: u32, into: &mut [u32]) -> Result<usize, Error> {
    let mut count = 0;
    scan(files, |entry| {
        let Entry::Thing(id) = entry else { return };
        let at = into[..count].iter().position(|other| *other < id).unwrap_or(count);
        if id >= before || at == into.len() {
            return;
        }
        count = into.len().min(count + 1);
        into[at..count].rotate_right(1);
        into[at] = id;
    })
    .await?;
    Ok(count)
}

/// Puts a thing in the trash with all its files, and gives its number there. It is in its place or in the trash, and never
/// in both. Then the oldest things go for good, as many as there have to for the trash to have [`MOST`] things and
/// `room` bytes.
///
/// What is larger than the trash is [`Error::TooLarge`], and what is in it already [`Error::Protected`].
pub async fn put(files: &mut Files<'_>, thing: Put<'_>, room: u64) -> Result<u32, Error> {
    for path in [Some(thing.path), thing.with].into_iter().flatten() {
        if is_in(path, FOLDER) || Path::named(path)?.rest().is_empty() {
            return Err(Error::Protected);
        }
    }
    if thing.bytes > room {
        return Err(Error::TooLarge);
    }
    files.stat(Path::named(thing.path)?).await?;
    let mut last = 0;
    scan(files, |entry| last = last.max(entry.id())).await?;
    let id = last.checked_add(1).ok_or(Error::FolderFull)?;
    make_way(files, FOLDER).await?;

    // The record goes first. One whose thing never came is swept away.
    let record = Entry::Record { id, bytes: thing.bytes }.path();
    write(files, record.as_str(), &thing).await?;
    let place = Entry::Thing(id).path();
    if let Err(error) = carry(files, &thing, place.as_str()).await {
        // What matters is why it did not work, and not what became of the tidying up.
        let _ = files.delete(Path::named(place.as_str())?).await;
        let _ = files.delete(Path::named(record.as_str())?).await;
        return Err(error);
    }
    // It is in the trash, so what goes wrong from here on is for the next one to do again.
    let _ = trim(files, room, id).await;
    Ok(id)
}

/// Takes all the files of a thing there, or none.
async fn carry(files: &mut Files<'_>, thing: &Put<'_>, place: &str) -> Result<(), Error> {
    let all = || family(thing.path, thing.parts).chain(thing.with.map(Line::whole));
    files.make_folder(Path::named(place)?).await?;
    for (at, from) in all().enumerate() {
        let from = from.ok_or(Error::BadName)?;
        let to = join(place, split(from.as_str()).1).ok_or(Error::BadName)?;
        let error = match files.rename(Path::named(from.as_str())?, Path::named(to.as_str())?).await {
            Ok(()) => continue,
            // Not every thing has all of its parts.
            Err(Error::NotFound) if at > 0 => continue,
            Err(error) => error,
        };
        for from in all().take(at).flatten() {
            let to = join(place, split(from.as_str()).1).ok_or(Error::BadName)?;
            let _ = files.rename(Path::named(to.as_str())?, Path::named(from.as_str())?).await;
        }
        return Err(error);
    }
    Ok(())
}

async fn write(files: &mut Files<'_>, path: &str, thing: &Put<'_>) -> Result<(), Error> {
    let (folder, name) = split(thing.path);
    let Stamp { year, month, day, hour, minute, second } = thing.when;
    let when = [year.into(), month.into(), day.into(), hour.into(), minute.into(), second.into()];
    let (by, who) = match thing.who {
        Who::Person => ("person", ""),
        Who::Program(name) => ("program", name.as_str()),
        Who::Unknown => ("", ""),
    };
    let mut parts = Text::<64>::default();
    for end in thing.parts {
        let space = if parts.as_str().is_empty() { "" } else { " " };
        write!(parts, "{space}{end}").map_err(|_| Error::BadName)?;
    }
    let fields = [
        Written::Field("Name", Data::Text(name)),
        Written::Field("Was in", Data::Text(folder)),
        Written::Field("Deleted", Data::Numbers(&when)),
        Written::Field("By", Data::Text(by)),
        Written::Field("Who", Data::Text(who)),
        Written::Field("Parts", Data::Text(parts.as_str())),
    ];
    let with = thing.with.map(|path| Written::Field("With", Data::Text(path)));
    let favorite = thing.favorite.map(|row| Written::Field("Favorite", Data::Number(row)));
    let mut saving = files.save(Path::named(path)?).await?;
    saving.write_text(header("Oxiflipper trash", 1).into_iter().chain(fields).chain(with).chain(favorite)).await?;
    saving.finish().await
}

/// What is known about the thing with this number. [`Error::NotFound`] when there is none, and what was left of it is swept
/// away then.
pub async fn read(files: &mut Files<'_>, id: u32) -> Result<Kept, Error> {
    let place = Entry::Thing(id).path();
    let (Some(First { name, info, .. }), _) = first(files, place.as_str(), Place::START).await? else {
        remove(files, id, &mut |_| {}).await?;
        return Err(Error::NotFound);
    };
    let mut kept = Kept {
        name,
        is_folder: info.is_folder,
        was_in: None,
        when: None,
        who: Who::Unknown,
        bytes: size_of(files, id).await?,
        favorite: None,
        parts: Text::default(),
        with: None,
    };
    let Some(bytes) = kept.bytes else { return Ok(kept) };
    let mut file = files.open(Path::named(Entry::Record { id, bytes }.path().as_str())?).await?;
    let mut name = Line::default();
    let mut by = Text::<16>::default();
    let mut who = Text::<32>::default();
    let read = files.read_text::<()>(&mut file, TextPlace::START, |part| {
        let Some(field) = part.field else { return ControlFlow::Continue(()) };
        let text = field.value.text().unwrap_or_default();
        match field.key {
            "Name" => name = Line::of(text),
            "Was in" => kept.was_in = Line::whole(text).filter(|folder| Path::named(folder.as_str()).is_ok()),
            "Deleted" => {
                kept.when = field.value.numbers::<u16>().all().ok().map(|[year, rest @ ..]: [u16; 6]| {
                    let [month, day, hour, minute, second] = rest.map(|number| number.min(99) as u8);
                    Stamp { year, month, day, hour, minute, second }
                });
            }
            "By" => by = Text::of(text),
            "Who" => who = Text::of(text),
            "Parts" => kept.parts = Text::of(text),
            "With" => kept.with = Line::whole(text).filter(|path| Path::named(path.as_str()).is_ok()),
            "Favorite" => kept.favorite = field.value.numbers().one().ok(),
            _ => {}
        }
        ControlFlow::Continue(())
    });
    let _ = read.await?;
    kept.who = match by.as_str() {
        "person" => Who::Person,
        "program" => Who::Program(who),
        _ => Who::Unknown,
    };
    // Of several files, the one that the record names is what the person deleted.
    if let Some(path) = join(place.as_str(), name.as_str())
        && !name.as_str().is_empty()
        && files.stat(Path::named(path.as_str())?).await.is_ok()
    {
        kept.name = name;
    }
    Ok(kept)
}

/// Puts a thing back where it was, or at the root when nobody knows where that is. The folders on the way are made again,
/// and a taken name gets a number.
pub async fn restore(files: &mut Files<'_>, id: u32) -> Result<Back, Error> {
    let kept = read(files, id).await?;
    let folder = kept.was_in.clone().unwrap_or_else(|| Line::of("/ext"));
    make_way(files, folder.as_str()).await?;
    let mut parts = [""; PARTS];
    let count = parts.iter_mut().zip(kept.parts.as_str().split_ascii_whitespace()).map(|(to, end)| *to = end).count();
    let parts = &parts[..count];
    let place = Entry::Thing(id).path();
    let old = join(place.as_str(), kept.name.as_str()).ok_or(Error::BadName)?;
    let record = kept.bytes.filter(|_| parts.len() > 1).map(|bytes| Entry::Record { id, bytes }.path());
    let begun = match &record {
        Some(record) => goes_to(files, record.as_str(), old.as_str(), parts).await?,
        None => None,
    };
    let path = match begun {
        Some(path) => path,
        None => free_place(files, folder.as_str(), kept.name.as_str(), parts, record.as_ref()).await?,
    };
    others_go(files, old.as_str(), path.as_str(), parts).await?;
    if let Some(with) = &kept.with {
        let (folder, name) = split(with.as_str());
        let from = join(place.as_str(), name).ok_or(Error::BadName)?;
        make_way(files, folder).await?;
        let to = find_free(files, folder, name, &[]).await?;
        match files.rename(Path::named(from.as_str())?, Path::named(to.as_str())?).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    files.rename(Path::named(old.as_str())?, Path::named(path.as_str())?).await?;
    // Whatever a computer put beside it comes back too.
    while let (Some(First { name, .. }), _) = first(files, place.as_str(), Place::START).await? {
        let from = join(place.as_str(), name.as_str()).ok_or(Error::BadName)?;
        let to = find_free(files, folder.as_str(), name.as_str(), &[]).await?;
        files.rename(Path::named(from.as_str())?, Path::named(to.as_str())?).await?;
    }
    // It is back, whatever becomes of the place that it had.
    let _ = remove(files, id, &mut |_| {}).await;
    Ok(Back { path, is_folder: kept.is_folder, favorite: kept.favorite })
}

/// Puts back what only just went there with this number, when what was to have its name did not come. As [`restore`], and
/// nothing has to be read for it.
pub(crate) async fn take_back(files: &mut Files<'_>, id: u32, thing: Put<'_>) -> Result<(), Error> {
    let Put { path, parts, with, bytes, .. } = thing;
    let (folder, name) = split(path);
    let place = Entry::Thing(id).path();
    let old = join(place.as_str(), name).ok_or(Error::BadName)?;
    let record = (parts.len() > 1).then(|| Entry::Record { id, bytes }.path());
    let path = free_place(files, folder, name, parts, record.as_ref()).await?;
    others_go(files, old.as_str(), path.as_str(), parts).await?;
    if let Some(with) = with {
        let from = join(place.as_str(), split(with).1).ok_or(Error::BadName)?;
        files.rename(Path::named(from.as_str())?, Path::named(with)?).await?;
    }
    files.rename(Path::named(old.as_str())?, Path::named(path.as_str())?).await?;
    remove(files, id, &mut |_| {}).await
}

/// The path that a thing gets in this folder. When it has several files its record says so, before the first one goes.
async fn free_place(
    files: &mut Files<'_>,
    folder: &str,
    name: &str,
    parts: &[&str],
    record: Option<&Line>,
) -> Result<Line, Error> {
    let path = find_free(files, folder, name, parts).await?;
    if let Some(record) = record {
        // It only matters if this is cut, and a card without room for it still gives the thing back.
        let _ = note(files, record.as_str(), path.as_str()).await;
    }
    Ok(path)
}

/// The other parts go first, and the one that the person knows is the last to come back.
async fn others_go(files: &mut Files<'_>, old: &str, path: &str, parts: &[&str]) -> Result<(), Error> {
    for (from, to) in family(old, parts).zip(family(path, parts)).skip(1) {
        let (Some(from), Some(to)) = (from, to) else { return Err(Error::BadName) };
        match files.rename(Path::named(from.as_str())?, Path::named(to.as_str())?).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// The field of a record that says where the parts of a thing went when it was given back and that was cut. The rest of
/// them have to go there too, although some of its names are taken now.
const GOES_TO: &str = "Goes to";

/// Where a thing was on its way to, unless another one took a name there since.
async fn goes_to(files: &mut Files<'_>, record: &str, old: &str, parts: &[&str]) -> Result<Option<Line>, Error> {
    let mut path = None;
    let mut file = files.open(Path::named(record)?).await?;
    let read = files.read_text::<()>(&mut file, TextPlace::START, |part| {
        if let Some(field) = part.field.filter(|field| field.key == GOES_TO) {
            path = field.value.text().ok().and_then(Line::whole).filter(|path| Path::named(path.as_str()).is_ok());
        }
        ControlFlow::Continue(())
    });
    let _ = read.await?;
    let Some(path) = path else { return Ok(None) };
    for (from, to) in family(old, parts).zip(family(path.as_str(), parts)) {
        let (Some(from), Some(to)) = (from, to) else { return Ok(None) };
        if is_taken(files, to.as_str(), &[]).await? && is_taken(files, from.as_str(), &[]).await? {
            return Ok(None);
        }
    }
    Ok(Some(path))
}

async fn note(files: &mut Files<'_>, record: &str, path: &str) -> Result<(), Error> {
    let record = Path::named(record)?;
    let mut old = files.open(record).await?;
    let mut saving = files.save(record).await?;
    let size = old.size();
    saving.copy(&mut old, 0..size).await?;
    saving.write_text([Written::Field(GOES_TO, Data::Text(path))]).await?;
    saving.finish().await
}

/// Deletes one for good. `gone` hears how many of its files are gone.
pub async fn remove(files: &mut Files<'_>, id: u32, gone: &mut dyn FnMut(u32)) -> Result<(), Error> {
    let was_there = match clear(files, Entry::Thing(id).path().as_str(), gone).await {
        Ok(()) => true,
        Err(Error::NotFound) => false,
        Err(error) => return Err(error),
    };
    match size_of(files, id).await? {
        Some(bytes) => files.delete(Path::named(Entry::Record { id, bytes }.path().as_str())?).await,
        None if was_there => Ok(()),
        None => Err(Error::NotFound),
    }
}

/// Deletes all of it for good, beginning with the oldest. `each` hears how many things are gone and how many there were.
/// One that cannot be deleted does not stop the others. Gives how many are left.
pub async fn empty(files: &mut Files<'_>, each: &mut dyn FnMut(u32, u32)) -> Result<u32, Error> {
    let all = totals(files).await?.things;
    let (mut after, mut done) = (0, 0);
    each(0, all);
    while let Some(id) = oldest(files, after).await? {
        match remove(files, id, &mut |_| {}).await {
            Ok(()) => done += 1,
            Err(error @ Error::Gone) => return Err(error),
            Err(_) => {}
        }
        after = id;
        each(done.min(all), all);
    }
    Ok(totals(files).await?.things)
}

/// The lowest number after this one. A record alone counts, so that it goes away as well.
async fn oldest(files: &mut Files<'_>, after: u32) -> Result<Option<u32>, Error> {
    let mut least = None;
    scan(files, |entry| {
        let id = entry.id();
        if id > after && least.is_none_or(|least| id < least) {
            least = Some(id);
        }
    })
    .await?;
    Ok(least)
}

async fn trim(files: &mut Files<'_>, room: u64, newest: u32) -> Result<(), Error> {
    let fits = |all: Totals| all.things <= MOST && all.bytes <= room;
    if fits(totals(files).await?) {
        return Ok(());
    }
    // A record without its thing takes no room, and nothing real goes for it.
    sweep(files).await?;
    let mut after = 0;
    while !fits(totals(files).await?)
        && let Some(id) = oldest(files, after).await?.filter(|id| *id != newest)
    {
        if let Err(error @ Error::Gone) = remove(files, id, &mut |_| {}).await {
            return Err(error);
        }
        after = id;
    }
    Ok(())
}

async fn sweep(files: &mut Files<'_>) -> Result<(), Error> {
    let mut after = 0;
    while let Some(id) = oldest(files, after).await? {
        match files.stat(Path::named(Entry::Thing(id).path().as_str())?).await {
            Err(Error::NotFound) => remove(files, id, &mut |_| {}).await?,
            Ok(_) => {}
            Err(error) => return Err(error),
        }
        after = id;
    }
    Ok(())
}
