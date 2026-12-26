// SPDX-License-Identifier: GPL-3.0-only

//! Does each [`Work`] with the files of the card.

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text, is_same_name};
use oxiflipper_hash::Md5;
use oxiflipper_ports::{Card, Clock, Files, Path, Slot, Stop};
use oxiflipper_protocol::oxi::{OnTaken, ProblemCode};
use oxiflipper_storage::{Error, Info, Place, Space};
use oxiflipper_trash::{self as trash, Between, End, Kept, Measured, Put, Seen, Walk, Watch, Who, split};
use oxiflipper_ui::{By, Ending, Permit, card_code};
use oxiflipper_update::Workspace;

use crate::{
    names::{ends_with, has},
    rows::{From, MOST, Row},
    work::{ANSWER, About, Found, Held, PIECE, Parts, Show, Size, WORD, Work, told},
};

const CARD: &str = "/ext";

/// Where things are saved, so a search looks there first.
const FIRST: [&str; 6] = ["/ext/subghz", "/ext/nfc", "/ext/infrared", "/ext/lfrfid", "/ext/ibutton", "/ext/badusb"];

/// What the firmware keeps on the card for itself, which nobody looks for.
const OURS: [&str; 2] = ["/ext/oxiflipper", "/ext/asset_packs"];

/// A file under this fits in the trash of any card there is, so nobody waits for the size of the card.
const SMALL: u64 = 1 << 20;

/// How often a job that waits for the card looks whether it is back.
const LOOKS_MS: u64 = 400;

/// Whoever has the card, the time and the ears of the screens.
pub struct Worker<'a> {
    pub card: &'a dyn Card,
    pub clock: &'a dyn Clock,
    pub stop: &'a Stop,
    pub tell: &'a Tell<'a, Found>,
}

/// Why it is over before its end.
enum Cut {
    Stopped,
    Failed(ProblemCode),
}

impl core::convert::From<Error> for Cut {
    fn from(error: Error) -> Self {
        Self::Failed(match error {
            Error::Corrupt => ProblemCode::Damaged,
            Error::BadName | Error::IsAFolder | Error::NotEmpty | Error::Inside | Error::TooLarge => {
                ProblemCode::Invalid
            }
            error => card_code(error),
        })
    }
}

type Done = Result<(), Cut>;

impl Worker<'_> {
    /// What changes something on the card is only done with a permit. There is one [`Workspace`] on the device, and it is
    /// lent for as long as this takes, because a packed archive needs it.
    pub async fn run(
        &self,
        work: &Work,
        held: &mut Held,
        permit: Option<&Permit>,
        space: &mut Workspace,
    ) -> Ending {
        let files = &mut Files::new(self.card);
        let done = match (work, permit) {
            (Work::List { folder, from, show }, _) => self.list(files, folder.as_str(), from, show, held).await,
            (Work::Trash { row }, _) => self.list_trash(files, *row).await,
            (Work::Find { word, folder, hidden }, _) => {
                self.find(files, word.as_str(), folder.as_str(), *hidden, held).await
            }
            (Work::FoundAgain, _) => self.find_again(files, held).await,
            (Work::Answer { about, from }, _) => self.answer(files, about, *from).await,
            (Work::Read { path, from, length }, _) => self.read(files, path.as_str(), *from, *length).await,
            (Work::Details { path, id }, _) => self.details(files, path.as_str(), *id).await,
            (Work::Weigh { path }, _) => self.weigh(files, path.as_str()).await,
            (_, Some(permit)) => self.change(files, work, permit, space).await,
            (_, None) => Err(Cut::Failed(ProblemCode::Refused)),
        };
        match done {
            Ok(()) => Ending::Done,
            Err(Cut::Stopped) => Ending::Stopped,
            Err(Cut::Failed(code)) => Ending::Failed(code),
        }
    }

    async fn change(&self, files: &mut Files<'_>, work: &Work, permit: &Permit, space: &mut Workspace) -> Done {
        match work {
            Work::MakeFolder { path } => self.make_folder(files, path.as_str()).await,
            Work::Move { from, to, parts, on_taken, merges } => {
                self.move_to(files, (from.as_str(), to.as_str()), parts, *on_taken, *merges, permit).await
            }
            Work::Copy { from, to, parts, on_taken } => {
                self.copy(files, (from.as_str(), to.as_str()), parts, *on_taken, permit).await
            }
            Work::Unpack { from, to } => self.unpack(files, from.as_str(), to.as_str(), space).await,
            Work::Pack { from, to } => self.pack(files, from.as_str(), to.as_str()).await,
            Work::ToTrash { path, parts, favorite } => {
                let id = self.to_trash(files, path.as_str(), parts, *favorite, permit).await?;
                self.tell.fact(Found::Trashed(id)).await;
                Ok(())
            }
            Work::Restore { id } => {
                let back = trash::restore(files, *id).await?;
                let now = Found::Now { path: back.path, is_folder: back.is_folder, favorite: back.favorite };
                self.tell.fact(now).await;
                Ok(())
            }
            Work::Delete { path, parts } => self.delete(files, path.as_str(), parts).await,
            Work::Remove { id } => {
                let before = trash::totals(files).await?.bytes;
                trash::remove(files, *id, &mut |gone| self.tell.progress(gone, 0)).await?;
                self.freed(files, before).await
            }
            Work::Empty => {
                let before = trash::totals(files).await?.bytes;
                trash::empty(files, &mut |done, all| self.tell.progress(done, all)).await?;
                self.freed(files, before).await
            }
            Work::List { .. }
            | Work::Trash { .. }
            | Work::Find { .. }
            | Work::FoundAgain
            | Work::Answer { .. }
            | Work::Read { .. }
            | Work::Details { .. }
            | Work::Weigh { .. } => Ok(()),
        }
    }

    async fn list(&self, files: &mut Files<'_>, folder: &str, from: &From, show: &Show, held: &mut Held) -> Done {
        // So much is at hand on each side of a row, or nothing more is there.
        const AIR: usize = 8;
        let named = |Row { name, is_folder, .. }: Row<'_>| From::Name { name: Line::of(name), is_folder };
        let Held { window, folder: last, .. } = held;
        let wanted = if let From::Row(row) = from { Some(*row) } else { None };
        // A row by its number is near one of those that were at hand last.
        let known = wanted.filter(|_| last.as_str() == folder).and_then(|row| window.at_row(row)).map(named);
        let mut is_last = wanted.is_none() || known.is_some();
        let mut from = known.unwrap_or_else(|| if wanted.is_some() { From::Start } else { from.clone() });
        *last = Line::of(folder);
        loop {
            window.clear();
            let each = files.list(Path::named(folder)?, Place::START, |listed| {
                let Info { is_folder, is_hidden, .. } = listed.info;
                // A name that begins with a dot is one that a computer hides.
                let is_shown = (show.hidden || !is_hidden && !listed.name.starts_with('.'))
                    && (is_folder || show.files.have(listed.name))
                    && trash::join(folder, listed.name).as_ref() != Some(&show.without);
                if is_shown && !listed.is_cut {
                    window.see(Row { name: listed.name, is_folder, id: 0 }, &from, show.order);
                    if window.total.is_multiple_of(64) {
                        self.tell.progress(window.total as u32, 0);
                    }
                }
                ControlFlow::Continue(())
            });
            match each.await {
                // Whoever asked for it may not have known that it is a file.
                Err(Error::NotAFolder) => return Err(Cut::Failed(ProblemCode::Unsupported)),
                each => each?,
            };
            let end = window.first() + window.rows.count();
            let has_air =
                |row| (window.first() == 0 || row >= window.first() + AIR) && (end == window.total || row + AIR < end);
            let Some(row) = wanted.filter(|row| !is_last && !has_air(*row) && window.total > 0) else { break };
            let row = row.min(window.total - 1);
            is_last = window.at_row(row).is_some();
            let Some(next) = window.at_row(row).or_else(|| window.at_row(end.saturating_sub(1))) else { break };
            from = named(next);
        }
        let (first, total, at) = (window.first(), window.total, wanted.unwrap_or(window.at()));
        self.tell.fact(Found::Window { first, total, at }).await;
        for Row { name, is_folder, id } in (0..window.rows.count()).filter_map(|at| window.rows.get(at)) {
            self.tell.fact(Found::Row { name: Line::of(name), is_folder, id }).await;
        }
        Ok(())
    }

    /// Gives the numbers of what is in the trash, the last one first, after this many, until `each` breaks.
    async fn each_in_trash(
        &self,
        files: &mut Files<'_>,
        after: usize,
        mut each: impl AsyncFnMut(&mut Files<'_>, u32) -> Result<ControlFlow<()>, Cut>,
    ) -> Done {
        let (mut before, mut skip) = (u32::MAX, after);
        loop {
            let mut ids = [0; 24];
            let count = trash::page(files, before, &mut ids).await?;
            let Some(last) = ids[..count].last() else { return Ok(()) };
            before = *last;
            for id in ids[..count].iter().skip(skip) {
                if each(files, *id).await?.is_break() {
                    return Ok(());
                }
            }
            skip = skip.saturating_sub(count);
        }
    }

    async fn list_trash(&self, files: &mut Files<'_>, row: usize) -> Done {
        // Each of them is a file to be read, so there are fewer than in a folder.
        const ROWS: usize = MOST / 2;
        let all = trash::totals(files).await?;
        let total = all.things as usize;
        let first = row.min(total).saturating_sub(ROWS / 2);
        self.tell.fact(Found::Trash { things: all.things, bytes: all.bytes }).await;
        self.tell.fact(Found::Window { first, total, at: row }).await;
        let mut left = ROWS;
        self.each_in_trash(files, first, async |files, id| {
            let (name, is_folder) = match trash::read(files, id).await {
                Ok(kept) => (was_at(&kept), kept.is_folder),
                Err(Error::Gone) => return Err(Error::Gone.into()),
                // One that cannot be read can still be deleted.
                Err(_) => (Line::of("?"), false),
            };
            self.tell.fact(Found::Row { name, is_folder, id }).await;
            left -= 1;
            Ok(if left == 0 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) })
        })
        .await
    }

    async fn find(&self, files: &mut Files<'_>, word: &str, folder: &str, hidden: bool, held: &mut Held) -> Done {
        held.found.clear();
        let first = if folder == CARD { &FIRST[..] } else { &[] };
        for folder in first.iter().copied().chain([folder]) {
            let mut walk = Walk::new(Line::whole(folder).ok_or(Error::BadName)?);
            loop {
                if self.stop.is_stopped() {
                    return Err(Cut::Stopped);
                }
                let is_folder = match walk.next(files).await {
                    // Not every card has all of the first ones.
                    Err(Error::NotFound) if first.contains(&folder) => break,
                    seen => match seen? {
                        None => break,
                        Some(Seen::Left | Seen::TooLong(_)) => continue,
                        Some(Seen::File(_)) => false,
                        Some(Seen::Folder(_)) => true,
                    },
                };
                let path = Line::of(walk.path());
                let path = path.as_str();
                let name = split(path).1;
                if path == trash::FOLDER || !hidden && (name.starts_with('.') || OURS.contains(&path)) {
                    walk.skip();
                    continue;
                }
                if first.contains(&path) {
                    walk.skip();
                }
                if !has(name, word) {
                    continue;
                }
                if !held.found.push(Row { name: path, is_folder, id: 0 }) {
                    self.tell.fact(Found::More).await;
                    return Ok(());
                }
                self.tell.fact(Found::Row { name: Line::of(path), is_folder, id: 0 }).await;
            }
        }
        Ok(())
    }

    async fn find_again(&self, files: &mut Files<'_>, held: &Held) -> Done {
        for Row { name, is_folder, id } in (0..held.found.count()).filter_map(|at| held.found.get(at)) {
            match files.stat(Path::named(name)?).await {
                Ok(_) => self.tell.fact(Found::Row { name: Line::of(name), is_folder, id }).await,
                Err(Error::NotFound) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    async fn answer(&self, files: &mut Files<'_>, about: &About, from: u32) -> Done {
        let mut rows = Rows { tell: self.tell, from, used: 0, seen: 0 };
        let (folder, word, depth): (_, Text<WORD>, _) = match about {
            About::Find { word, folder } => (folder, word.clone(), 0),
            About::Tree { folder, depth } => (folder, Text::default(), *depth),
            About::Trash => {
                let each = async |files: &mut Files<'_>, id| {
                    let kept = match trash::read(files, id).await {
                        Err(error @ Error::Gone) => return Err(error.into()),
                        Err(_) => return Ok(ControlFlow::Continue(())),
                        Ok(kept) => kept,
                    };
                    let size = kept.bytes.map_or(Size::Unknown, Size::Bytes);
                    Ok(rows.give(was_at(&kept), kept.when, size, id).await)
                };
                return self.each_in_trash(files, 0, each).await;
            }
        };
        let mut walk = Walk::new(folder.clone());
        while let Some(seen) = walk.next(files).await? {
            let (Seen::File(info) | Seen::Folder(info)) = seen else { continue };
            let path = Line::of(walk.path());
            let rest = path.as_str().strip_prefix(folder.as_str()).unwrap_or_default();
            let is_trash = path.as_str() == trash::FOLDER;
            if is_trash || depth > 0 && rest.matches('/').count() >= depth as usize {
                walk.skip();
            }
            if is_trash || !has(split(path.as_str()).1, word.as_str()) {
                continue;
            }
            let size = if info.is_folder { Size::Folder } else { Size::Bytes(info.size) };
            if rows.give(path, Some(info.modified), size, 0).await.is_break() {
                break;
            }
        }
        Ok(())
    }

    async fn read(&self, files: &mut Files<'_>, path: &str, from: u32, length: u32) -> Done {
        let mut file = files.open(Path::named(path)?).await?;
        self.tell.fact(Found::Length(file.size().min(u32::MAX.into()) as u32)).await;
        let mut at = from;
        while at < from.saturating_add(length) {
            let mut bytes = [0; PIECE];
            let count = files.read(&mut file, at.into(), &mut bytes).await?;
            if count == 0 {
                break;
            }
            self.tell.fact(Found::Bytes { at, bytes, count: count as u8 }).await;
            at = at.saturating_add(count as u32);
        }
        Ok(())
    }

    async fn details(&self, files: &mut Files<'_>, path: &str, id: Option<u32>) -> Done {
        let in_trash;
        let path = match id {
            Some(id) => {
                let kept = trash::read(files, id).await?;
                in_trash = Line::from_format(format_args!("{}/{id}/{}", trash::FOLDER, kept.name.as_str()));
                self.tell.fact(Found::Kept(kept)).await;
                in_trash.as_str()
            }
            None => path,
        };
        let info = files.stat(Path::named(path)?).await?;
        self.tell.fact(Found::Info(info)).await;
        if !info.is_folder {
            let mut file = files.open(Path::named(path)?).await?;
            let (mut sum, mut at) = (Md5::new(), 0);
            loop {
                let mut bytes = [0; 512];
                let count = files.read(&mut file, at, &mut bytes).await?;
                if count == 0 {
                    self.tell.fact(Found::Md5(sum.finish())).await;
                    return Ok(());
                }
                sum.update(&bytes[..count]);
                at += count as u64;
            }
        }
        let mut all = Measured::default();
        let mut walk = Walk::new(Line::whole(path).ok_or(Error::BadName)?);
        while let Some(seen) = walk.next(files).await? {
            let (Seen::File(info) | Seen::Folder(info) | Seen::TooLong(info)) = seen else { continue };
            if info.is_folder {
                all.folders += 1;
            } else {
                all.files += 1;
                all.bytes = all.bytes.saturating_add(info.size);
            }
            if (all.files + all.folders).is_multiple_of(32) {
                self.tell.fact(Found::Measured(all)).await;
            }
        }
        self.tell.fact(Found::Measured(all)).await;
        Ok(())
    }

    async fn weigh(&self, files: &mut Files<'_>, path: &str) -> Done {
        let Info { is_folder, size, .. } = files.stat(Path::named(path)?).await?;
        let has_something = is_folder && trash::has_something(files, path).await?;
        let is_in_trash = path.strip_prefix(trash::FOLDER).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        // A folder is only measured when it is to go there, so that the question comes at once.
        let fits = is_folder || size < SMALL || size <= trash::room(self.space().await?.total);
        self.tell.fact(Found::Weighed { is_folder, has_something, fits_trash: fits && !is_in_trash }).await;
        Ok(())
    }

    async fn space(&self) -> Result<Space, Error> {
        Slot::new(self.card).space().await
    }

    /// Nothing is done when the name is taken, and the screen hears one that is free.
    async fn refuse_taken(&self, files: &mut Files<'_>, path: &str, parts: Parts) -> Done {
        if trash::is_taken(files, path, parts).await? {
            let (folder, name) = split(path);
            let free = trash::find_free(files, folder, name, parts).await?;
            self.tell.fact(Found::Free(free)).await;
            return Err(Cut::Failed(ProblemCode::Exists));
        }
        Ok(())
    }

    /// The path that something gets when it wants this one.
    async fn place_for(
        &self,
        files: &mut Files<'_>,
        to: &str,
        parts: Parts,
        on_taken: OnTaken,
        permit: &Permit,
    ) -> Result<Line, Cut> {
        match on_taken {
            OnTaken::Refuse => self.refuse_taken(files, to, parts).await?,
            OnTaken::Number => {
                let (folder, name) = split(to);
                return Ok(trash::find_free(files, folder, name, parts).await?);
            }
            OnTaken::Replace => {
                if trash::is_taken(files, to, &[]).await? {
                    self.to_trash(files, to, parts, None, permit).await?;
                }
            }
        }
        Line::whole(to).ok_or(Error::BadName.into())
    }

    async fn make_folder(&self, files: &mut Files<'_>, path: &str) -> Done {
        self.refuse_taken(files, path, &[]).await?;
        files.make_folder(Path::named(path)?).await?;
        self.now(path, true).await;
        Ok(())
    }

    async fn now(&self, path: &str, is_folder: bool) {
        self.tell.fact(Found::Now { path: Line::of(path), is_folder, favorite: None }).await;
    }

    async fn move_to(
        &self,
        files: &mut Files<'_>,
        (from, to): (&str, &str),
        parts: Parts,
        on_taken: OnTaken,
        merges: bool,
        permit: &Permit,
    ) -> Done {
        let parts = parts_for(to, parts);
        let info = files.stat(Path::named(from)?).await?;
        if merges && info.is_folder && files.stat(Path::named(to)?).await.is_ok_and(|other| other.is_folder) {
            let count = trash::merge(files, from, to).await?;
            self.tell.fact(Found::Count(count)).await;
            self.now(to, true).await;
            return Ok(());
        }
        // Only its capitals are other ones, so the name that is taken is its own.
        let is_itself = split(from).0 == split(to).0 && is_same_name(split(from).1, split(to).1);
        let to = match is_itself {
            true => Line::of(to),
            false => self.place_for(files, to, parts, on_taken, permit).await?,
        };
        trash::move_to(files, from, to.as_str(), parts).await?;
        self.now(to.as_str(), info.is_folder).await;
        Ok(())
    }

    async fn copy(
        &self,
        files: &mut Files<'_>,
        (from, to): (&str, &str),
        parts: Parts,
        on_taken: OnTaken,
        permit: &Permit,
    ) -> Done {
        let parts = parts_for(to, parts);
        let info = files.stat(Path::named(from)?).await?;
        let to = self.place_for(files, to, parts, on_taken, permit).await?;
        let all = self.measure(files, from, parts).await?;
        self.check_room(all.bytes).await?;
        let copy = async |watch: Watch<'_>| {
            trash::copy(Between::One(&mut Files::new(self.card)), from, to.as_str(), parts, watch).await
        };
        self.through(all.bytes, copy).await?;
        self.now(to.as_str(), info.is_folder).await;
        Ok(())
    }

    /// Does a long job with so many bytes. When the card comes out in the middle, it waits for it and goes on.
    async fn through(&self, bytes: u64, mut job: impl AsyncFnMut(Watch<'_>) -> Result<End, Error>) -> Done {
        let mut each = |done| self.tell.progress(kilobytes(done), kilobytes(bytes).max(1));
        let has_begun = Cell::new(false);
        loop {
            match job(Watch { stop: self.stop, each: &mut each, has_begun: &has_begun }).await {
                Ok(End::Whole) => return Ok(()),
                Ok(End::Stopped) => return Err(Cut::Stopped),
                Err(Error::Gone | Error::Changed) if has_begun.get() => self.wait_for_card().await?,
                Err(error) => return Err(error.into()),
            }
        }
    }

    async fn wait_for_card(&self) -> Done {
        let mut files = Files::new(self.card);
        let mut is_told = false;
        while let Err(Error::Gone) = files.stat(Path::named(CARD)?).await {
            if !core::mem::replace(&mut is_told, true) {
                self.tell.fact(Found::Waits(true)).await;
            }
            self.stop.race(|| self.clock.sleep(LOOKS_MS)).await.map_err(|_| Cut::Stopped)?;
        }
        if is_told {
            self.tell.fact(Found::Waits(false)).await;
        }
        Ok(())
    }

    async fn unpack(&self, files: &mut Files<'_>, from: &str, to: &str, space: &mut Workspace) -> Done {
        self.refuse_taken(files, to, &[]).await?;
        self.check_room(trash::unpacked_size(files, from).await?).await?;
        let size = files.stat(Path::named(from)?).await?.size;
        let mut count = 0;
        let unpack = async |watch: Watch<'_>| {
            let end;
            (end, count) = trash::unpack(&mut Files::new(self.card), from, to, space, watch).await?;
            Ok(end)
        };
        self.through(size, unpack).await?;
        self.tell.fact(Found::Count(count)).await;
        self.now(to, true).await;
        Ok(())
    }

    async fn pack(&self, files: &mut Files<'_>, from: &str, to: &str) -> Done {
        // The head of each thing and what fills its last block, at most.
        const MORE: u64 = 1024;
        self.refuse_taken(files, to, &[]).await?;
        let all = self.measure(files, from, &[]).await?;
        self.check_room(all.bytes.saturating_add((u64::from(all.files) + u64::from(all.folders) + 2) * MORE)).await?;
        let pack = async |watch: Watch<'_>| {
            trash::pack(Between::One(&mut Files::new(self.card)), from, to, watch).await
        };
        self.through(all.bytes, pack).await?;
        self.tell.fact(Found::Count(all.files)).await;
        self.now(to, false).await;
        Ok(())
    }

    /// All files of a thing.
    async fn measure(&self, files: &mut Files<'_>, path: &str, parts: Parts) -> Result<Measured, Cut> {
        let mut all = Measured::default();
        for (at, part) in trash::family(path, parts).enumerate() {
            let part = part.ok_or(Error::BadName)?;
            match trash::measure(files, part.as_str(), &mut |_| {}).await {
                Ok(one) => {
                    all.bytes = all.bytes.saturating_add(one.bytes);
                    (all.files, all.folders) = (all.files + one.files, all.folders + one.folders);
                }
                Err(Error::NotFound) if at > 0 => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(all)
    }

    async fn check_room(&self, bytes: u64) -> Done {
        let free = self.space().await?.free;
        if bytes <= free {
            return Ok(());
        }
        self.tell.fact(Found::Missing(bytes - free)).await;
        Err(Cut::Failed(ProblemCode::Full))
    }

    async fn to_trash(
        &self,
        files: &mut Files<'_>,
        path: &str,
        parts: Parts,
        favorite: Option<u32>,
        permit: &Permit,
    ) -> Result<u32, Cut> {
        let bytes = self.measure(files, path, parts).await?.bytes;
        let room = trash::room(self.space().await?.total);
        let who = match permit.by() {
            By::Person => Who::Person,
            // The permit does not say its name.
            By::Agent => Who::Program(Text::default()),
        };
        let thing = Put { path, parts, who: &who, when: self.clock.date(), bytes, favorite };
        match trash::put(files, thing, room).await {
            // The trash cannot take this one, whatever is done.
            Err(Error::TooLarge | Error::Protected) => Err(Cut::Failed(ProblemCode::Unsupported)),
            id => Ok(id?),
        }
    }

    /// What went for good, and what is still there.
    async fn freed(&self, files: &mut Files<'_>, before: u64) -> Done {
        let all = trash::totals(files).await?;
        self.tell.fact(Found::Freed { bytes: before.saturating_sub(all.bytes), left: all.things }).await;
        Ok(())
    }

    async fn delete(&self, files: &mut Files<'_>, path: &str, parts: Parts) -> Done {
        let all = self.measure(files, path, parts).await?;
        let mut before = 0;
        for (at, part) in trash::family(path, parts).enumerate() {
            let part = part.ok_or(Error::BadName)?;
            let mut gone = 0;
            let mut each = |count| {
                gone = count;
                // The folder itself goes too.
                self.tell.progress(before + count, all.files + all.folders + 1);
            };
            let cleared = self.stop.race(|| trash::clear(files, part.as_str(), &mut each)).await;
            match cleared.map_err(|_| Cut::Stopped)? {
                Ok(()) => before += gone,
                Err(Error::NotFound) if at > 0 => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

/// The rows of one answer to a program.
struct Rows<'a> {
    tell: &'a Tell<'a, Found>,
    /// How many it has already.
    from: u32,
    used: usize,
    seen: u32,
}

impl Rows<'_> {
    /// Breaks when there is no room for it. The program hears where to go on.
    async fn give(
        &mut self,
        path: Line,
        when: Option<oxiflipper_storage::Stamp>,
        size: Size,
        id: u32,
    ) -> ControlFlow<()> {
        self.seen += 1;
        if self.seen <= self.from {
            return ControlFlow::Continue(());
        }
        self.used += told(path.as_str(), when, size, id).as_str().len() + 1;
        if self.used > ANSWER {
            self.tell.fact(Found::Next(self.seen - 1)).await;
            return ControlFlow::Break(());
        }
        self.tell.fact(Found::Told { path, when, size, id }).await;
        ControlFlow::Continue(())
    }
}

/// The path that a thing in the trash had, or its name when nobody knows.
fn was_at(kept: &Kept) -> Line {
    let path = kept.was_in.as_ref().and_then(|folder| trash::join(folder.as_str(), kept.name.as_str()));
    path.unwrap_or_else(|| kept.name.clone())
}

/// What belongs together goes together, unless the new name makes it another kind of thing.
fn parts_for(to: &str, parts: Parts) -> Parts {
    if parts.iter().any(|end| ends_with(to, end)) { parts } else { &[] }
}

fn kilobytes(bytes: u64) -> u32 {
    bytes.div_ceil(1024).min(u32::MAX.into()) as u32
}
