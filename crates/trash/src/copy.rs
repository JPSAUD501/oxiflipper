// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, ops::ControlFlow, pin::pin};

use oxiflipper_archive::WINDOW;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Files, Path, ROOM, Stop, apart};
use oxiflipper_storage::{Error, File, Info};

use crate::{
    archive::Archive,
    folders::{Seen, Walk, clear, family, find_free, first, is_ours, is_same, is_taken, join, make_way, split},
    tar,
    trash::{Put, put, take_back},
};

/// Where a copy is until it is whole, so that no half of one is ever in the folder that the person chose. What was left
/// there when the power went is cleared before the next one.
pub(crate) const HALF: &str = "/ext/.copy";

/// Between two looks at the stop, and two steps of the bar.
pub(crate) const PIECE: u64 = 16 * 1024;

/// After so many bytes, what there is of a file is [kept](oxiflipper_ports::Saving::keep), so that no more than this is lost
/// on a card that is pulled out. With larger clusters it is one of those.
pub(crate) const KEPT: u64 = 64 * 1024;

/// How a long job ended when nothing went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Whole,
    /// It was told to, and nothing of it is left.
    Stopped,
}

/// Who looks after a long job.
pub struct Watch<'a> {
    pub stop: &'a Stop,
    /// Hears how many bytes are done by now.
    pub each: &'a mut dyn FnMut(u64),
    /// Set once the job has its place on the card. When it is still set after [`Error::Gone`] or [`Error::Changed`], the
    /// card was out, and the same job goes on with it when it is back: each file that was done is still there and is not
    /// done twice. Another card ends it with [`Error::Changed`] and this not set.
    pub has_begun: &'a Cell<bool>,
}

/// Where a thing comes from and where it goes.
pub enum Between<'a, 'f> {
    One(&'a mut Files<'f>),
    /// The card, and a disk image that is on it.
    Two {
        from: &'a mut Files<'f>,
        to: &'a mut Files<'f>,
    },
}

impl<'f> Between<'_, 'f> {
    fn from(&mut self) -> &mut Files<'f> {
        match self {
            Self::One(files) | Self::Two { from: files, .. } => files,
        }
    }

    fn to(&mut self) -> &mut Files<'f> {
        match self {
            Self::One(files) | Self::Two { to: files, .. } => files,
        }
    }
}

/// What has the name that another thing is to get. It stays in its place until the other one can take it, and is back there
/// when that fails.
#[derive(Clone, Copy, Debug)]
pub struct Over<'a> {
    pub old: Put<'a>,
    /// How many bytes the trash may have.
    pub room: u64,
}

/// Copies a file, or a folder with all that is in it, and what belongs to it. Nothing may have the new name but what is in
/// `over`, which goes to the trash. It is there whole, or not at all.
pub async fn copy(
    mut files: Between<'_, '_>,
    from: &str,
    to: &str,
    parts: &[&str],
    over: Option<Over<'_>>,
    watch: Watch<'_>,
) -> Result<End, Error> {
    let goes_on = apart(|| begin(files.to(), watch.has_begun)).await?;
    let half = join(HALF, split(from).1).ok_or(Error::BadName)?;
    let mut end = apart(|| copy_beside(&mut files, from, parts, Job { watch, goes_on, done: 0 })).await;
    if end == Ok(End::Whole) {
        let half = half.as_str();
        let done = match over {
            Some(over) => apart(|| take_name(files.to(), half, to, parts, over)).await,
            None => apart(|| carry(files.to(), half, to, parts)).await,
        };
        end = done.map(|()| End::Whole);
    }
    apart(|| tidy(files.to(), end)).await
}

async fn copy_beside(files: &mut Between<'_, '_>, from: &str, parts: &[&str], mut job: Job<'_>) -> Result<End, Error> {
    let folder = split(from).0.len();
    for (at, part) in family(from, parts).enumerate() {
        let part = part.ok_or(Error::BadName)?;
        let info = match files.from().stat(Path::named(part.as_str())?).await {
            // Not every thing has all of its parts.
            Err(Error::NotFound) if at > 0 => continue,
            info => info?,
        };
        if !info.is_folder {
            if pin!(job.copy_file(files, part.as_str(), &half_of(part.as_str(), folder)?)).await? == End::Stopped {
                return Ok(End::Stopped);
            }
            continue;
        }
        make_way(files.to(), half_of(part.as_str(), folder)?.as_str()).await?;
        let mut walk = Walk::new(part);
        while let Some(seen) = walk.next(files.from()).await? {
            let half = match seen {
                Seen::Left => continue,
                Seen::TooLong(_) => return Err(Error::BadName),
                Seen::File(_) | Seen::Folder(_) => half_of(walk.path(), folder)?,
            };
            if job.watch.stop.is_stopped() {
                return Ok(End::Stopped);
            }
            if let Seen::Folder(_) = seen {
                if is_ours(walk.path()) {
                    walk.skip();
                    continue;
                }
                make_way(files.to(), half.as_str()).await?;
            } else if pin!(job.copy_file(files, walk.path(), &half)).await? == End::Stopped {
                return Ok(End::Stopped);
            }
        }
    }
    Ok(End::Whole)
}

/// Where a path of the thing is while it is copied. `folder` is how long the path of the folder is that the thing is in.
fn half_of(path: &str, folder: usize) -> Result<Line, Error> {
    join(HALF, path.get(folder + 1..).unwrap_or_default()).ok_or(Error::BadName)
}

/// The size of a file that was made before the card was out.
async fn size_before(files: &mut Files<'_>, path: Path<'_>, goes_on: bool) -> Result<Option<u64>, Error> {
    if !goes_on {
        return Ok(None);
    }
    match files.stat(path).await {
        Ok(info) => Ok(Some(info.size)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

struct Job<'a> {
    watch: Watch<'a>,
    goes_on: bool,
    done: u64,
}

impl Job<'_> {
    fn add(&mut self, bytes: u64) {
        self.done += bytes;
        (self.watch.each)(self.done);
    }

    async fn copy_file(&mut self, files: &mut Between<'_, '_>, from: &str, to: &Line) -> Result<End, Error> {
        let to = Path::named(to.as_str())?;
        let mut file = files.from().open(Path::named(from)?).await?;
        let size = file.size();
        let before = size_before(files.to(), to, self.goes_on).await?;
        if before == Some(size) {
            self.add(size);
            return Ok(End::Whole);
        }
        let mut at = 0;
        match files {
            Between::One(files) => {
                let mut saving = files.save(to).await?;
                while at < size {
                    if self.watch.stop.is_stopped() {
                        return Ok(End::Stopped);
                    }
                    let next = size.min(at + PIECE);
                    saving.copy(&mut file, at..next).await?;
                    self.add(next - at);
                    at = next;
                    // The last part is not, so a file that has its size is whole.
                    if at < size && at.is_multiple_of(KEPT) {
                        saving.keep().await?;
                    }
                }
                saving.finish().await?;
            }
            // The blocks of the image are in a file of the card. Whoever saves has the card for itself until that is over,
            // and the image would never answer.
            Between::Two { from, to: other } => {
                if before.is_some() {
                    other.delete(to).await?;
                }
                let mut new = other.create(to).await?;
                let mut bytes = [0; ROOM];
                while at < size {
                    if self.watch.stop.is_stopped() {
                        return Ok(End::Stopped);
                    }
                    let count = from.read(&mut file, at, &mut bytes).await?;
                    if count == 0 {
                        return Err(Error::Corrupt);
                    }
                    other.write(&mut new, at, &bytes[..count]).await?;
                    self.add(count as u64);
                    at += count as u64;
                }
            }
        }
        Ok(End::Whole)
    }

    async fn pack_file(
        &mut self,
        files: &mut Between<'_, '_>,
        path: &str,
        folder: usize,
        info: Info,
        new: &mut New,
    ) -> Result<End, Error> {
        let mut file = files.from().open(Path::named(path)?).await?;
        new.head(files.to(), &path[folder + 1..], Some(info.size)).await?;
        let mut at = 0;
        while at < info.size {
            if self.watch.stop.is_stopped() {
                return Ok(End::Stopped);
            }
            // Zeros fill the last block.
            let mut bytes = [0; ROOM];
            let count = files.from().read(&mut file, at, &mut bytes).await? as u64;
            if count < info.size.min(at + ROOM as u64) - at {
                return Err(Error::Corrupt);
            }
            new.write(files.to(), &bytes).await?;
            self.add(count);
            at += count;
        }
        Ok(End::Whole)
    }
}

/// Puts a file, or a folder with all that is in it, into a new .tar archive, which is there whole or not at all.
pub async fn pack(mut files: Between<'_, '_>, from: &str, to: &str, watch: Watch<'_>) -> Result<End, Error> {
    let goes_on = apart(|| begin(files.to(), watch.has_begun)).await?;
    let half = join(HALF, split(to).1).ok_or(Error::BadName)?;
    let mut end = apart(|| pack_beside(&mut files, from, half.as_str(), Job { watch, goes_on, done: 0 })).await;
    if end == Ok(End::Whole) {
        end = apart(|| carry(files.to(), half.as_str(), to, &[])).await.map(|()| End::Whole);
    }
    apart(|| tidy(files.to(), end)).await
}

async fn pack_beside(files: &mut Between<'_, '_>, from: &str, half: &str, mut job: Job<'_>) -> Result<End, Error> {
    let half = Path::named(half)?;
    // It is one file, so it begins again.
    if size_before(files.to(), half, job.goes_on).await?.is_some() {
        files.to().delete(half).await?;
    }
    let mut new = New { file: files.to().create(half).await?, at: 0 };
    let folder = split(from).0.len();
    let path = Path::named(from)?;
    let info = if path.rest().is_empty() { None } else { Some(files.from().stat(path).await?) };
    if let Some(info) = info.filter(|info| !info.is_folder) {
        if pin!(job.pack_file(files, from, folder, info, &mut new)).await? == End::Stopped {
            return Ok(End::Stopped);
        }
        return new.finish(files.to()).await;
    }
    new.head(files.to(), &from[folder + 1..], None).await?;
    let mut walk = Walk::new(Line::whole(from).ok_or(Error::BadName)?);
    while let Some(seen) = walk.next(files.from()).await? {
        if job.watch.stop.is_stopped() {
            return Ok(End::Stopped);
        }
        match seen {
            Seen::Left => {}
            Seen::TooLong(_) => return Err(Error::BadName),
            Seen::Folder(_) if is_ours(walk.path()) => walk.skip(),
            Seen::Folder(_) => new.head(files.to(), &walk.path()[folder + 1..], None).await?,
            Seen::File(info) => {
                if pin!(job.pack_file(files, walk.path(), folder, info, &mut new)).await? == End::Stopped {
                    return Ok(End::Stopped);
                }
            }
        }
    }
    new.finish(files.to()).await
}

/// An archive that is being written.
struct New {
    file: File,
    at: u64,
}

impl New {
    async fn write(&mut self, files: &mut Files<'_>, block: &tar::Block) -> Result<(), Error> {
        files.write(&mut self.file, self.at, block).await?;
        self.at += block.len() as u64;
        Ok(())
    }

    async fn head(&mut self, files: &mut Files<'_>, name: &str, size: Option<u64>) -> Result<(), Error> {
        let (long, head) = tar::heads(name, size)?;
        for block in long.iter().flatten().chain([&head]) {
            self.write(files, block).await?;
        }
        Ok(())
    }

    /// Two blocks of zeros say that it is over.
    async fn finish(&mut self, files: &mut Files<'_>) -> Result<End, Error> {
        for _ in 0..2 {
            self.write(files, &[0; ROOM]).await?;
        }
        Ok(End::Whole)
    }
}

/// Gives a thing its new name with all its files, or leaves it as it was.
async fn carry(files: &mut Files<'_>, from: &str, to: &str, parts: &[&str]) -> Result<(), Error> {
    for (at, (old, new)) in family(from, parts).zip(family(to, parts)).enumerate() {
        let (Some(old), Some(new)) = (old, new) else { return Err(Error::BadName) };
        let error = match files.rename(Path::named(old.as_str())?, Path::named(new.as_str())?).await {
            Ok(()) => continue,
            Err(Error::NotFound) if at > 0 => continue,
            Err(error) => error,
        };
        for (old, new) in family(from, parts).zip(family(to, parts)).take(at) {
            let (Some(old), Some(new)) = (old, new) else { continue };
            let _ = files.rename(Path::named(new.as_str())?, Path::named(old.as_str())?).await;
        }
        return Err(error);
    }
    Ok(())
}

/// As [`carry`], after what has the name now went to the trash.
async fn take_name(
    files: &mut Files<'_>,
    from: &str,
    to: &str,
    parts: &[&str],
    Over { old, room }: Over<'_>,
) -> Result<(), Error> {
    // It is in the trash already when the card was out in between.
    let id = match apart(|| is_taken(files, old.path, &[])).await? {
        true => Some(apart(|| put(files, old, room)).await?),
        false => None,
    };
    let done = apart(|| carry(files, from, to, parts)).await;
    if let Some(id) = id.filter(|_| done.is_err()) {
        // What matters is why it did not work. What does not come back now is still in the trash.
        let _ = apart(|| take_back(files, id, old)).await;
    }
    done
}

/// Puts a thing in another place, or gives it another name, with all its files. Nothing may have that name.
pub async fn move_to(files: &mut Files<'_>, from: &str, to: &str, parts: &[&str]) -> Result<(), Error> {
    files.stat(Path::named(from)?).await?;
    apart(|| carry(files, from, to, parts)).await
}

/// As [`move_to`], with the name of what is in `over`, which goes to the trash.
pub async fn move_over(
    files: &mut Files<'_>,
    from: &str,
    to: &str,
    parts: &[&str],
    over: Over<'_>,
) -> Result<(), Error> {
    files.stat(Path::named(from)?).await?;
    apart(|| take_name(files, from, to, parts, over)).await
}

/// Puts all that is in a folder into another one that is there. What has a name that is taken there gets a number, and this
/// gives how many did. When it stops halfway, each thing is in one of the two folders.
pub async fn merge(files: &mut Files<'_>, from: &str, to: &str) -> Result<u32, Error> {
    // The card knows best whether both names are of the same folder, which then only gets the other one.
    match files.rename(Path::named(from)?, Path::named(to)?).await {
        Err(Error::Exists) => {}
        done => return done.map(|()| 0),
    }
    let mut renamed = 0;
    let mut from = Line::whole(from).ok_or(Error::BadName)?;
    let (mut here, mut there) = (from.clone(), Line::whole(to).ok_or(Error::BadName)?);
    loop {
        // What went is not there any more, so the next one is always the first.
        let (Some(found), _) = first(files, here.as_str(), oxiflipper_storage::Place::START).await? else {
            files.delete(Path::named(here.as_str())?).await?;
            if here == from {
                return Ok(renamed);
            }
            here = Line::of(split(here.as_str()).0);
            there = Line::of(split(there.as_str()).0);
            continue;
        };
        if found.is_cut {
            return Err(Error::BadName);
        }
        let name = found.name.as_str();
        let new = join(there.as_str(), name).ok_or(Error::BadName)?;
        if is_same(new.as_str(), from.as_str()) {
            // It is in the folder that it goes to, and what is in it wants its place there.
            let (folder, name) = split(from.as_str());
            let aside = find_free(files, folder, name, &[]).await?;
            files.rename(Path::named(from.as_str())?, Path::named(aside.as_str())?).await?;
            let rest = &here.as_str()[from.as_str().len()..];
            here = Line::whole(Text::<300>::from_format(format_args!("{}{rest}", aside.as_str())).as_str())
                .ok_or(Error::BadName)?;
            from = aside;
        }
        let old = join(here.as_str(), name).ok_or(Error::BadName)?;
        let taken: Option<Info> = match files.stat(Path::named(new.as_str())?).await {
            Ok(info) => Some(info),
            Err(Error::NotFound) => None,
            Err(error) => return Err(error),
        };
        if found.info.is_folder && taken.is_some_and(|other| other.is_folder) {
            (here, there) = (old, new);
            continue;
        }
        let new = match taken {
            Some(_) => {
                renamed += 1;
                find_free(files, there.as_str(), name, &[]).await?
            }
            None => new,
        };
        files.rename(Path::named(old.as_str())?, Path::named(new.as_str())?).await?;
    }
}

/// Takes the files out of an archive into a new folder, which is there whole or not at all, and gives how many they were.
/// It is a .tar, and [`archive_end`](crate::archive_end) says which ones can be packed as well. Those are unpacked in
/// `window`, whatever is in it. What `watch` hears is how much of the archive is done.
///
/// [`Error::Corrupt`] is for what is no archive or is not whole, and [`Error::BadName`] for one with a name that the card
/// cannot have, or that leads out of the folder.
pub async fn unpack(
    mut files: Between<'_, '_>,
    archive: &str,
    to: &str,
    window: &mut [u8; WINDOW],
    watch: Watch<'_>,
) -> Result<(End, u32), Error> {
    let goes_on = apart(|| begin(files.to(), watch.has_begun)).await?;
    let half = join(HALF, split(to).1).ok_or(Error::BadName)?;
    let mut count = 0;
    let mut end =
        apart(|| unpack_beside(&mut files, archive, half.as_str(), window, (watch, goes_on), &mut count)).await;
    if end == Ok(End::Whole) {
        end = apart(|| carry(files.to(), half.as_str(), to, &[])).await.map(|()| End::Whole);
    }
    Ok((apart(|| tidy(files.to(), end)).await?, count))
}

async fn unpack_beside(
    files: &mut Between<'_, '_>,
    archive: &str,
    half: &str,
    window: &mut [u8; WINDOW],
    (watch, goes_on): (Watch<'_>, bool),
    count: &mut u32,
) -> Result<End, Error> {
    let file = files.from().open(Path::named(archive)?).await?;
    let mut archive = Archive::of(file, archive, window);
    make_way(files.to(), half).await?;
    let mut at = 0;
    while let Some((member, next)) = tar::next(files.from(), &mut archive, at).await? {
        if !member.is_safe() {
            return Err(Error::BadName);
        }
        at = next;
        let name = member.name.as_str().trim_start_matches("./").trim_end_matches('/');
        if matches!(name, "" | ".") {
            continue;
        }
        let path = join(half, name).ok_or(Error::BadName)?;
        if member.is_folder {
            make_way(files.to(), path.as_str()).await?;
            continue;
        }
        make_way(files.to(), split(path.as_str()).0).await?;
        *count += 1;
        let path = Path::named(path.as_str())?;
        let before = size_before(files.to(), path, goes_on).await?;
        if before == Some(member.size) {
            continue;
        }
        let (mut from, end) = (member.at, member.at + member.size);
        let files = match files {
            Between::One(files) => files,
            // As with a copy.
            Between::Two { from: files, to } => {
                if before.is_some() {
                    to.delete(path).await?;
                }
                let mut new = to.create(path).await?;
                while from < end {
                    if watch.stop.is_stopped() {
                        return Ok(End::Stopped);
                    }
                    let mut bytes = [0; ROOM];
                    let room = bytes.len().min(usize::try_from(end - from).unwrap_or(ROOM));
                    let count = archive.read(*files, from, &mut bytes[..room]).await?;
                    if count == 0 {
                        return Err(Error::Corrupt);
                    }
                    to.write(&mut new, from - member.at, &bytes[..count]).await?;
                    from += count as u64;
                    (watch.each)(archive.done(from));
                }
                continue;
            }
        };
        let mut saving = files.save(path).await?;
        while from < end {
            if watch.stop.is_stopped() {
                return Ok(End::Stopped);
            }
            let kept = member.at + (from - member.at).next_multiple_of(KEPT);
            let next = if kept > from { kept } else { from + KEPT };
            from = archive.copy(&mut saving, from..end.min(next)).await?;
            (watch.each)(archive.done(from));
            if from < end && from == next {
                saving.keep().await?;
            }
        }
        saving.finish().await?;
    }
    if at == 0 { Err(Error::Corrupt) } else { archive.finish(files.from(), watch.stop).await }
}

/// Makes the place where the job is until it is whole, or finds the one that it has. It says whether it goes on there.
async fn begin(files: &mut Files<'_>, has_begun: &Cell<bool>) -> Result<bool, Error> {
    let half = Path::named(HALF)?;
    if has_begun.get() {
        return match files.stat(half).await {
            Err(Error::NotFound) => {
                has_begun.set(false);
                Err(Error::Changed)
            }
            found => found.map(|_| true),
        };
    }
    sweep(files).await?;
    files.make_folder(half).await?;
    has_begun.set(true);
    Ok(false)
}

async fn sweep(files: &mut Files<'_>) -> Result<(), Error> {
    match clear(files, HALF, &mut |_| {}).await {
        Ok(()) | Err(Error::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Takes away what is left of it. How it ended matters more than whether that worked. What a card has that is out waits
/// there for the job to go on.
async fn tidy(files: &mut Files<'_>, end: Result<End, Error>) -> Result<End, Error> {
    if !matches!(end, Err(Error::Gone | Error::Changed)) {
        let _ = sweep(files).await;
    }
    end
}

/// Whether a folder has something in it.
pub async fn has_something(files: &mut Files<'_>, folder: &str) -> Result<bool, Error> {
    let mut has = false;
    let each = files.list(Path::named(folder)?, oxiflipper_storage::Place::START, |_| {
        has = true;
        ControlFlow::Break(())
    });
    each.await?;
    Ok(has)
}
