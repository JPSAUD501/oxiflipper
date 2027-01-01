// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt::Write as _, future::Future, ops::ControlFlow};

use oxiflipper_design::{Line, inside, is_same_name};
use oxiflipper_kit::{DateTime, Entry, Over, Right, Rights, Space, Trouble, shipped_name};
use oxiflipper_ports::{Files as Card, Folder, Path, ROOM};
use oxiflipper_storage::{Error, File, Place, Stamp};

use crate::shipped::{Shelf, Shipped};

/// The files that an app may have, as it knows them from [`oxiflipper_kit::Files`]. A name that it gives is a text from
/// anywhere, and whoever has the files decides whether there is something of the app behind it.
pub trait Files {
    /// From an [`Entry::place`] on, or from 0.
    fn list(
        &mut self,
        folder: &str,
        from: u32,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> impl Future<Output = Result<(), Trouble>>;

    /// Less than there is room for is the end.
    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> impl Future<Output = Result<usize, Trouble>>;

    /// Asks for pieces until the end, and only then is the file there. When there is a trouble it asks no more.
    fn save(&mut self, name: &str, over: Over, pieces: &mut impl Pieces) -> impl Future<Output = Result<(), Trouble>>;

    fn size(&mut self, name: &str) -> impl Future<Output = Result<u32, Trouble>>;

    /// Writes over what the file has, and says how much of `bytes` that was. The file gets no longer.
    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> impl Future<Output = Result<usize, Trouble>>;

    /// Up to 512 bytes, which are there whole or not at all. It makes the file when there is none.
    fn add(&mut self, name: &str, bytes: &[u8]) -> impl Future<Output = Result<(), Trouble>>;

    /// Puts up to `most` bytes of another file at the end of this one, and says how many there were.
    fn add_from(&mut self, name: &str, from: &str, at: u32, most: u16) -> impl Future<Output = Result<u16, Trouble>>;

    /// Takes away what a file has after this size.
    fn shorten(&mut self, name: &str, size: u32) -> impl Future<Output = Result<(), Trouble>>;

    /// Does a part of making a file longer, with zeros, up to this size, and says how long it is now.
    fn lengthen(&mut self, name: &str, size: u32) -> impl Future<Output = Result<u32, Trouble>>;

    fn replace(&mut self, name: &str, to: &str) -> impl Future<Output = Result<(), Trouble>>;

    fn rename(&mut self, name: &str, to: &str) -> impl Future<Output = Result<(), Trouble>>;

    fn delete(&mut self, name: &str) -> impl Future<Output = Result<(), Trouble>>;

    /// With those that it is in. One that is there is fine.
    fn make_folder(&mut self, name: &str) -> impl Future<Output = Result<(), Trouble>>;

    fn space(&mut self) -> impl Future<Output = Result<Space, Trouble>>;

    /// Where on the card this is, as a path from its root, for a driver that reads or writes a file by itself. Whoever has
    /// no such place refuses it. For one that `is_written` the folders are there then.
    fn place(&mut self, _name: &str, _is_written: bool) -> impl Future<Output = Result<Line, Trouble>> {
        async { Err(Trouble::NotAllowed) }
    }
}

/// What is saved comes from the app, a piece at a time.
pub trait Pieces {
    fn next(&mut self) -> impl Future<Output = Piece<'_>>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    /// That was all of it.
    End,
    /// The app is over. The file from before stays.
    Nobody,
}

/// The folder of an app on the card, the file that the person chose last, and the rest of the card as far as they allowed
/// it.
///
/// While it saves, nobody else has the card. That ends with the time that the app has for an event.
pub struct Home<'c> {
    card: Card<'c>,
    /// From the root of the card: `apps_data/` and what its package says.
    folder: Line,
    rights: Rights,
    /// As the app hears of it. It may always read this one.
    chosen: Option<Line>,
    shipped: Option<Shipped>,
}

const ALL: &str = "apps_data";
/// What a name starts with that is from the root of the card.
const TOP: &str = "/ext";

impl<'c> Home<'c> {
    /// `folder` is from a [`Card`](oxiflipper_calls::Card), so it is one name. `rights` are those that the person gave.
    /// `chosen` is the file that they opened the app with: `/ext/nfc/Casa.nfc`.
    pub fn new(card: Card<'c>, folder: &str, rights: Rights, chosen: Option<&str>) -> Option<Self> {
        let mut home = Line::default();
        write!(home, "{ALL}/{folder}").ok().filter(|()| !folder.is_empty() && !folder.contains('/'))?;
        let chosen = match chosen {
            Some(chosen) => Some(Line::whole(chosen)?),
            None => None,
        };
        Some(Self { card, folder: home, rights, chosen, shipped: None })
    }

    /// Lets the app read what comes with it. `package` is the file that it was loaded from: `/ext/apps/Tools/totp.oxi`.
    pub fn with_shipped(self, package: &str, shelf: Shelf) -> Option<Self> {
        let package = Line::whole(package.strip_prefix(TOP)?.strip_prefix('/')?)?;
        Some(Self { shipped: Some(Shipped { package, shelf }), ..self })
    }

    /// The whole path of a file that the app wants to have opened next, as [`Did::Open`](oxiflipper_calls::Did::Open) has
    /// it: `/ext/apps_data/totp/keys.txt` for `keys.txt`. It is one that the app may read itself, and nobody knows yet
    /// whether it is there.
    pub fn whole(&self, file: &str) -> Result<Line, Trouble> {
        let mut inner = Line::default();
        let place = self.place_to_read(file, &mut inner)?;
        let mut whole = Line::default();
        write!(whole, "{TOP}/{}", place.rest()).map(|()| whole).map_err(|_| Trouble::BadName)
    }

    /// What comes with the app, and the name there. None is that the name is of something on the card.
    fn shipped<'n>(&mut self, name: &'n str) -> Option<Result<(&Shipped, &mut Card<'c>, &'n str), Trouble>> {
        let name = shipped_name(name)?;
        Some(self.shipped.as_ref().map(|shipped| (shipped, &mut self.card, name)).ok_or(Trouble::Gone))
    }

    pub(crate) fn may(&self, right: Right) -> bool {
        self.rights.has(right)
    }

    /// The person chose this file in a list of the whole card. From now on the app may read this one, and not the one from
    /// before.
    pub fn choose(&mut self, file: &Line) {
        self.chosen = Some(file.clone());
    }

    /// Where a name of the app is on the card. There is none for what it has no right to. Without a `right` it is not the
    /// app that wants to know, but the person who chooses a file.
    fn path<'n>(&self, name: &str, right: Option<Right>, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        *whole = Line::default();
        if name.starts_with('/') {
            let rest = name.strip_prefix(TOP).ok_or(Trouble::BadName)?;
            let inner = if rest.is_empty() { rest } else { rest.strip_prefix('/').ok_or(Trouble::BadName)? };
            whole.write_str(inner).map_err(|_| Trouble::BadName)?;
            let path = on_card(whole)?;
            let may = right.is_none_or(|right| self.rights.has(right)) || self.is_own(path.rest());
            return if may { Ok(path) } else { Err(Trouble::NotAllowed) };
        }
        let between = if name.is_empty() { "" } else { "/" };
        // It has to be a path by itself. Behind the folder, one that starts with a `/` would only look like it.
        Folder::CARD.path(name).map_err(trouble)?;
        write!(whole, "{}{between}{name}", self.folder.as_str()).map_err(|_| Trouble::BadName)?;
        on_card(whole)
    }

    /// Whether this is the folder of the app, or something in it.
    fn is_own(&self, path: &str) -> bool {
        inside(path, self.folder.as_str()).is_some()
    }

    /// The same for something that is read, which the person may have chosen.
    fn place_to_read<'n>(&self, name: &str, whole: &'n mut Line) -> Result<Path<'n>, Trouble> {
        if self.chosen.as_ref().is_some_and(|chosen| is_same_name(chosen.as_str(), name)) {
            *whole = Line::default();
            let path = name.strip_prefix(TOP).and_then(|name| name.strip_prefix('/')).ok_or(Trouble::BadName)?;
            whole.write_str(path).map_err(|_| Trouble::BadName)?;
            return on_card(whole);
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

    /// Opens a file, or makes one, and says where it ends.
    async fn open_to_add(&mut self, place: Path<'_>) -> Result<(File, u64), Trouble> {
        match self.card.open(place).await {
            Ok(file) => Ok((file, self.card.stat(place).await.map_err(trouble)?.size)),
            Err(Error::NotFound) => {
                self.make_way_to(place).await?;
                Ok((self.card.create(place).await.map_err(trouble)?, 0))
            }
            Err(error) => Err(trouble(error)),
        }
    }

    async fn is_free(&mut self, place: Path<'_>) -> Result<(), Trouble> {
        match self.card.stat(place).await {
            Ok(_) => Err(Trouble::Taken),
            Err(Error::NotFound) => Ok(()),
            Err(error) => Err(trouble(error)),
        }
    }

    /// Makes the folders that this file is in, as far as they are not there.
    async fn make_way_to(&mut self, file: Path<'_>) -> Result<(), Trouble> {
        let file = file.rest();
        let Some((parent, _)) = file.rsplit_once('/') else { return Ok(()) };
        if self.card.stat(Folder::CARD.path(parent).map_err(trouble)?).await != Err(Error::NotFound) {
            return Ok(());
        }
        for (end, _) in file.match_indices('/') {
            match self.card.make_folder(Folder::CARD.path(&file[..end]).map_err(trouble)?).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(trouble(error)),
            }
        }
        Ok(())
    }
}

impl Home<'_> {
    /// The same as [`Files::list`], for the person: what they see to choose from does not depend on what the app may do.
    pub(crate) async fn look(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        self.list_for(folder, None, 0, each).await
    }

    /// Whether there is something with this name of the app.
    pub(crate) async fn has(&mut self, name: &str) -> Result<bool, Trouble> {
        let mut whole = Line::default();
        match self.card.stat(self.path(name, None, &mut whole)?).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound) => Ok(false),
            Err(error) => Err(trouble(error)),
        }
    }

    async fn list_for(
        &mut self,
        folder: &str,
        right: Option<Right>,
        from: u32,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.path(folder, right, &mut whole)?;
        let is_home = is_same_name(place.rest(), self.folder.as_str());
        let found = self.card.list(place, Place::at(from), |listed| {
            let entry = Entry {
                name: listed.name,
                is_folder: listed.info.is_folder,
                size: u32::try_from(listed.info.size).unwrap_or(u32::MAX),
                changed: date(listed.info.modified),
                place: listed.place.number(),
            };
            if each(entry) { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
        });
        match found.await {
            // An app that never saved has no folder yet.
            Err(Error::NotFound) if is_home => Ok(()),
            found => found.map(drop).map_err(trouble),
        }
    }
}

impl Files for Home<'_> {
    async fn list(&mut self, folder: &str, from: u32, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        if let Some(shipped) = self.shipped(folder) {
            let (shipped, card, folder) = shipped?;
            return shipped.list(card, folder, from, each).await;
        }
        self.list_for(folder, Some(Right::AllFiles), from, each).await
    }

    async fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        if let Some(shipped) = self.shipped(name) {
            let (shipped, card, name) = shipped?;
            return shipped.read(card, name, from, into).await;
        }
        let mut whole = Line::default();
        let mut file = self.card.open(self.place_to_read(name, &mut whole)?).await.map_err(trouble)?;
        self.card.read(&mut file, from.into(), into).await.map_err(trouble)
    }

    async fn save(&mut self, name: &str, over: Over, pieces: &mut impl Pieces) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place_to_change(name, &mut whole)?;
        if over == Over::Nothing {
            self.is_free(place).await?;
        }
        self.make_way_to(place).await?;
        let mut saving = self.card.save(place).await.map_err(trouble)?;
        loop {
            match pieces.next().await {
                Piece::Bytes(bytes) => saving.write(bytes).await.map_err(trouble)?,
                Piece::End => return saving.finish().await.map_err(trouble),
                // Nobody hears this any more.
                Piece::Nobody => return Err(Trouble::Gone),
            }
        }
    }

    async fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        if let Some(shipped) = self.shipped(name) {
            let (shipped, card, name) = shipped?;
            return shipped.size(card, name).await;
        }
        let mut whole = Line::default();
        let info = self.card.stat(self.place_to_read(name, &mut whole)?).await.map_err(trouble)?;
        if info.is_folder { Err(Trouble::BadName) } else { Ok(u32::try_from(info.size).unwrap_or(u32::MAX)) }
    }

    async fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        let mut whole = Line::default();
        let place = self.place_to_change(name, &mut whole)?;
        let mut file = self.card.open(place).await.map_err(trouble)?;
        let left = self.card.stat(place).await.map_err(trouble)?.size.saturating_sub(at.into());
        let count = usize::try_from(left).unwrap_or(usize::MAX).min(bytes.len());
        self.card.write(&mut file, at.into(), &bytes[..count]).await.map_err(trouble)?;
        Ok(count)
    }

    async fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place_to_change(name, &mut whole)?;
        let (mut file, end) = self.open_to_add(place).await?;
        self.card.write(&mut file, end, bytes).await.map_err(trouble)
    }

    async fn add_from(&mut self, name: &str, from: &str, at: u32, most: u16) -> Result<u16, Trouble> {
        let mut whole = Line::default();
        let mut other = self.card.open(self.place_to_read(from, &mut whole)?).await.map_err(trouble)?;
        let place = self.place_to_change(name, &mut whole)?;
        let (mut file, end) = self.open_to_add(place).await?;
        let (mut piece, mut done) = ([0; ROOM], 0);
        while done < usize::from(most) {
            let room = piece.len().min(usize::from(most) - done);
            let from = u64::from(at) + done as u64;
            let count = self.card.read(&mut other, from, &mut piece[..room]).await.map_err(trouble)?;
            self.card.write(&mut file, end + done as u64, &piece[..count]).await.map_err(trouble)?;
            done += count;
            if count < room {
                break;
            }
        }
        // It is never more than `most`.
        Ok(done as u16)
    }

    async fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let mut file = self.card.open(self.place_to_change(name, &mut whole)?).await.map_err(trouble)?;
        self.card.shorten(&mut file, size.into()).await.map_err(trouble)
    }

    async fn lengthen(&mut self, name: &str, size: u32) -> Result<u32, Trouble> {
        /// To find the end of a large file takes a while, so that is not done for each part of 8 KB. These take a third
        /// of a second or so, and others have the card between them.
        const PARTS: u32 = 32;
        let mut whole = Line::default();
        let mut file = self.card.open(self.place_to_change(name, &mut whole)?).await.map_err(trouble)?;
        let mut length = 0;
        for _ in 0..PARTS {
            length = self.card.lengthen(&mut file, size.into()).await.map_err(trouble)?;
            if length >= size.into() {
                break;
            }
        }
        Ok(u32::try_from(length).unwrap_or(u32::MAX))
    }

    async fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        let (mut from, mut into) = (Line::default(), Line::default());
        let (from, to) = (self.place_to_change(name, &mut from)?, self.place_to_change(to, &mut into)?);
        self.card.replace(from, to).await.map_err(trouble)
    }

    async fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        let (mut from, mut into) = (Line::default(), Line::default());
        let (from, to) = (self.place_to_change(name, &mut from)?, self.place_to_change(to, &mut into)?);
        self.card.rename(from, to).await.map_err(trouble)
    }

    async fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        let mut whole = Line::default();
        let place = self.place_to_change(name, &mut whole)?;
        self.card.delete(place).await.map_err(trouble)
    }

    async fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        let mut whole = Line::default();
        // Its own folder may be missing too.
        let place = self.path(name, Some(Right::Write), &mut whole)?;
        if place.rest().is_empty() {
            return Ok(());
        }
        self.make_way_to(place).await?;
        match self.card.make_folder(place).await {
            Err(Error::Exists) if self.card.stat(place).await.is_ok_and(|info| info.is_folder) => Ok(()),
            made => made.map_err(trouble),
        }
    }

    async fn space(&mut self) -> Result<Space, Trouble> {
        let found = self.card.space().await.map_err(trouble)?;
        Ok(Space { total: found.total, free: found.free })
    }

    async fn place(&mut self, name: &str, is_written: bool) -> Result<Line, Trouble> {
        let mut whole = Line::default();
        if is_written {
            let place = self.place_to_change(name, &mut whole)?;
            self.make_way_to(place).await?;
        } else {
            self.place_to_read(name, &mut whole)?;
        }
        Ok(whole)
    }
}

/// None is what a file gets when nobody knows the time, or a date that no calendar has.
fn date(stamp: Stamp) -> Option<DateTime> {
    let Stamp { year, month, day, hour, minute, second } = stamp;
    let date = DateTime::new([year, month.into(), day.into()], [hour, minute, second]);
    date.filter(|_| stamp != Stamp::EARLIEST)
}

/// A place on the card, unless there are keys of the person's phones and computers. No right opens those.
fn on_card(path: &Line) -> Result<Path<'_>, Trouble> {
    let path = Folder::CARD.path(path.as_str()).map_err(trouble)?;
    if has_pairings(path.rest()) { Err(Trouble::NotAllowed) } else { Ok(path) }
}

/// Whether this is a file of pairings, as Momentum and we name them, or in the folder of the system. FAT gives each file a
/// short name too, such as `BT_HID~1.KEY`.
fn has_pairings(path: &str) -> bool {
    let begins = |name: &str, with: &str| name.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    let ends = |name: &str, with: &str| {
        name.len()
            .checked_sub(with.len())
            .and_then(|at| name.get(at..))
            .is_some_and(|end| end.eq_ignore_ascii_case(with))
    };
    let top = path.split('/').next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default().trim_start_matches('.');
    let is_short = name.contains('~') && (ends(name, ".key") || ends(name, ".bad"));
    let is_keys = ends(name, ".keys") || ends(name, ".keys.bad") || is_short;
    top.eq_ignore_ascii_case(".int") || begins(top, "int~") || begins(name, "bt") && is_keys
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
