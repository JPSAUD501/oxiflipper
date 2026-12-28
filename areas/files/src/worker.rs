// SPDX-License-Identifier: GPL-3.0-only

//! Does each [`Work`] with the files of the card.

use core::{
    cell::{Cell, RefCell},
    ops::ControlFlow,
};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_hash::Md5;
use oxiflipper_ports::{Card, Clock, Files, Path, Slot, Stop, disk::Disk};
use oxiflipper_protocol::oxi::{Effect, OnTaken, ProblemCode};
use oxiflipper_storage::{Error, Info, Place, Space};
use oxiflipper_trash::{
    self as trash, Between, End, Kept, Measured, Over, Put, Seen, Walk, Watch, Who, is_in, is_same, split,
};
use oxiflipper_ui::{Ending, Permit, Work as _, card_code};
use oxiflipper_update::Workspace;

use crate::{
    CARD, Lends,
    disk::{self, inside, known},
    follow,
    names::{ends_with, has, split_image},
    rows::{From, MOST, Row},
    work::{ANSWER, About, Ends, Found, Held, PIECE, Show, Size, WORD, Work, told},
};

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
    /// The one of the device, for all who do such a work. It is busy for as long as one of them lends something.
    pub disk: &'a RefCell<dyn Disk + 'a>,
}

/// Why it is over before its end.
pub(crate) enum Cut {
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

pub(crate) type Done = Result<(), Cut>;

pub(crate) fn ending(done: Done) -> Ending {
    match done {
        Ok(()) => Ending::Done,
        Err(Cut::Stopped) => Ending::Stopped,
        Err(Cut::Failed(code)) => Ending::Failed(code),
    }
}

impl Worker<'_> {
    /// What changes something on the card is only done with a permit. There is one [`Workspace`] on the device, and it is
    /// lent for as long as this takes, because a packed archive needs it.
    pub async fn run(&self, work: &Work, held: &mut Held, permit: Option<&Permit>, space: &mut Workspace) -> Ending {
        ending(self.begin(work, held, permit, Some(space)).await)
    }

    /// As [`Worker::run`], where nobody has a [`Workspace`] now. Only [`Work::Unpack`] needs one, and is refused here.
    pub async fn run_without_space(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Ending {
        ending(self.begin(work, held, permit, None).await)
    }

    async fn begin(
        &self,
        work: &Work,
        held: &mut Held,
        permit: Option<&Permit>,
        space: Option<&mut Workspace>,
    ) -> Done {
        if permit.is_none() && work.effect() > Effect::Listens {
            return Err(Cut::Failed(ProblemCode::Refused));
        }
        let found;
        let (from, to) = match work {
            Work::List { folder: path, .. }
            | Work::Find { folder: path, .. }
            | Work::Answer { about: About::Find { folder: path, .. } | About::Tree { folder: path, .. }, .. } => {
                (self.image_of(path.as_str(), true).await?, None)
            }
            Work::FoundAgain => {
                found = held.found.get(0).map(|row| Line::of(row.name)).unwrap_or_default();
                (self.image_of(found.as_str(), false).await?, None)
            }
            Work::Read { path, .. }
            | Work::Details { path, id: None }
            | Work::Weigh { path }
            | Work::MakeFolder { path }
            | Work::ToTrash { path, .. }
            | Work::Delete { path, .. } => (self.image_of(path.as_str(), false).await?, None),
            Work::Move { from, to, .. }
            | Work::Copy { from, to, .. }
            | Work::Unpack { from, to }
            | Work::Pack { from, to } => {
                let (one, other) =
                    (self.image_of(from.as_str(), false).await?, self.image_of(to.as_str(), false).await?);
                let has = |path: &Line, image: Option<&str>| image.is_some_and(|image| is_in(image, path.as_str()));
                // An image would go into itself, or into what it has.
                if one != other && (has(from, other) || has(to, one)) {
                    return Err(Cut::Failed(ProblemCode::Invalid));
                }
                if one.is_some() && other.is_some() && one != other {
                    return Err(Cut::Failed(ProblemCode::Unsupported));
                }
                (one, Some(other))
            }
            Work::Trash { .. }
            | Work::Answer { about: About::Trash, .. }
            | Work::Details { id: Some(_), .. }
            | Work::Restore { .. }
            | Work::Remove { .. }
            | Work::Empty
            | Work::MakeImage { .. }
            | Work::Lend { .. } => (None, None),
        };
        let images = Images { from, to: to.unwrap_or(from) };
        let done = match (work, permit) {
            (Work::Copy { from, to, parts, on_taken }, Some(permit)) => {
                self.copy(images, (from.as_str(), to.as_str()), &Ends::of(parts), *on_taken, permit).await
            }
            (Work::Move { from, to, parts, on_taken, merges }, Some(permit)) if images.from != images.to => {
                if *merges {
                    return Err(Cut::Failed(ProblemCode::Unsupported));
                }
                let parts = Ends::of(parts);
                // What is deleted is what was copied, and nothing more.
                let parts = parts_for(to.as_str(), &parts);
                self.copy(images, (from.as_str(), to.as_str()), parts, *on_taken, permit).await?;
                // The copy is whole, so to stop now would only leave both.
                let stop = Stop::new();
                let source = Images { to: images.from, ..images };
                self.with(source, async |on, _| {
                    on.delete(&mut on.files(), on.inside(from.as_str()).as_str(), parts, &stop).await
                })
                .await
            }
            (Work::MakeImage { path, megabytes }, _) => self.make_image(path.as_str(), *megabytes).await,
            (Work::Lend { .. }, _) => {
                let Self { clock, stop, tell, disk, .. } = *self;
                Lends { clock, stop, tell, disk }.lend(work, permit).await
            }
            (Work::Unpack { from, to }, _) => {
                let space = space.ok_or(Cut::Failed(ProblemCode::Busy))?;
                self.unpack(images, from.as_str(), to.as_str(), space).await
            }
            (Work::Pack { from, to }, _) => self.pack(images, from.as_str(), to.as_str()).await,
            _ => self.with(images, async |on, _| on.run(work, held, permit).await).await,
        };
        let has_image = images.from.is_some() || images.to.is_some();
        done.map_err(|cut| match cut {
            // It is not the card that cannot be read.
            Cut::Failed(ProblemCode::CardUnreadable) if has_image => Cut::Failed(ProblemCode::Damaged),
            Cut::Failed(ProblemCode::InTheWay) if has_image => Cut::Failed(ProblemCode::Failed),
            cut => cut,
        })
    }

    /// The disk image that something is in. A list can be of all that is in one. A folder can have such a name too.
    async fn image_of<'p>(&self, path: &'p str, opens: bool) -> Result<Option<&'p str>, Error> {
        let Some((image, _)) = split_image(path).filter(|(_, rest)| opens || rest.len() > 1) else { return Ok(None) };
        match Files::new(self.card).stat(Path::named(image)?).await {
            Ok(info) if !info.is_folder => Ok(Some(image)),
            Ok(_) | Err(Error::NotFound | Error::NotAFolder) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Does something with the files that it comes from and those that it goes to.
    async fn with<T, E: core::convert::From<Error>>(
        &self,
        images: Images<'_>,
        work: impl AsyncFnOnce(On<'_>, On<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        let outside = self.outside();
        let Self { card, clock, .. } = *self;
        let Some(image) = images.from.or(images.to) else { return work(outside, outside).await };
        disk::open(card, clock, image, async |card| {
            let inside = On { card, image: Some(image), ..outside };
            let of = |image: Option<&str>| if image.is_some() { inside } else { outside };
            work(of(images.from), of(images.to)).await
        })
        .await
    }

    /// The files of the card itself.
    pub(crate) fn outside(&self) -> On<'_> {
        let Self { card, clock, stop, tell, .. } = *self;
        On { card, image: None, clock, stop, tell }
    }

    async fn copy(
        &self,
        images: Images<'_>,
        (from, to): (&str, &str),
        parts: &[&str],
        on_taken: OnTaken,
        permit: &Permit,
    ) -> Done {
        let parts = parts_for(to, parts);
        let (from, to) = (inside(images.from, from), inside(images.to, to));
        let from = from.as_str();
        let prepare = async |on: On<'_>, there: On<'_>| {
            let is_folder = on.files().stat(Path::named(from)?).await?.is_folder;
            // In an image nothing is the thing itself.
            let itself = (images.from == images.to).then_some(from);
            let place = there.place_for(&mut there.files(), itself, to.as_str(), parts, on_taken).await?;
            let all = on.measure(&mut on.files(), from, parts).await?;
            there.check_room(all.bytes).await?;
            Ok::<_, Cut>((place, is_folder, all.bytes))
        };
        let (place, is_folder, bytes) = self.with(images, prepare).await?;
        let (to, who) = (&place.to, who(permit));
        let over = place.over(parts, &who, self.clock);
        let copy = async |between: Between<'_, '_>, watch: Watch<'_>| {
            trash::copy(between, from, to.as_str(), parts, over, watch).await
        };
        self.through(images, bytes, copy).await?;
        self.now(images.to, to.as_str(), is_folder).await;
        Ok(())
    }

    /// Does a long job with so many bytes. When the card comes out in the middle, it waits for it and goes on.
    async fn through(
        &self,
        images: Images<'_>,
        bytes: u64,
        mut job: impl AsyncFnMut(Between<'_, '_>, Watch<'_>) -> Result<End, Error>,
    ) -> Done {
        let mut each = |done| self.tell.progress(kilobytes(done), kilobytes(bytes).max(1));
        let has_begun = Cell::new(false);
        loop {
            let watch = Watch { stop: self.stop, each: &mut each, has_begun: &has_begun };
            let end = self.with(images, async |from, to| {
                let (mut one, mut other) = (from.files(), to.files());
                let between = match images.from == images.to {
                    true => Between::One(&mut one),
                    false => Between::Two { from: &mut one, to: &mut other },
                };
                job(between, watch).await
            });
            match end.await {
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

    async fn unpack(&self, images: Images<'_>, from: &str, to: &str, space: &mut Workspace) -> Done {
        let (from, to) = (inside(images.from, from), inside(images.to, to));
        let (from, to) = (from.as_str(), to.as_str());
        let prepare = async |on: On<'_>, there: On<'_>| {
            there.refuse_taken(&mut there.files(), to, &[]).await?;
            there.check_room(trash::unpacked_size(&mut on.files(), from).await?).await?;
            Ok::<_, Cut>(on.files().stat(Path::named(from)?).await?.size)
        };
        let size = self.with(images, prepare).await?;
        let mut count = 0;
        let unpack = async |between: Between<'_, '_>, watch: Watch<'_>| {
            let end;
            (end, count) = trash::unpack(between, from, to, space, watch).await?;
            Ok(end)
        };
        self.through(images, size, unpack).await?;
        self.tell.fact(Found::Count(count)).await;
        self.now(images.to, to, true).await;
        Ok(())
    }

    async fn pack(&self, images: Images<'_>, from: &str, to: &str) -> Done {
        // The head of each thing and what fills its last block, at most.
        const MORE: u64 = 1024;
        let (from, to) = (inside(images.from, from), inside(images.to, to));
        let (from, to) = (from.as_str(), to.as_str());
        let prepare = async |on: On<'_>, there: On<'_>| {
            there.refuse_taken(&mut there.files(), to, &[]).await?;
            let all = on.measure(&mut on.files(), from, &[]).await?;
            let heads = (u64::from(all.files) + u64::from(all.folders) + 2) * MORE;
            there.check_room(all.bytes.saturating_add(heads)).await?;
            Ok::<_, Cut>(all)
        };
        let all = self.with(images, prepare).await?;
        let pack = async |between: Between<'_, '_>, watch: Watch<'_>| trash::pack(between, from, to, watch).await;
        self.through(images, all.bytes, pack).await?;
        self.tell.fact(Found::Count(all.files)).await;
        self.now(images.to, to, false).await;
        Ok(())
    }

    pub(crate) async fn now(&self, image: Option<&str>, path: &str, is_folder: bool) {
        let path = known(image, path).unwrap_or_default();
        self.tell.fact(Found::Now { path, is_folder, favorite: None }).await;
    }
}

/// Where a thing comes from and where it goes, when that is in a disk image. For all but a few works it is the same place.
#[derive(Clone, Copy)]
struct Images<'a> {
    from: Option<&'a str>,
    to: Option<&'a str>,
}

/// The files that a work is done with: those of the card, or those in a disk image, where each path begins with "/ext" too.
#[derive(Clone, Copy)]
pub(crate) struct On<'a> {
    card: &'a dyn Card,
    /// Where it is on the card, when it is an image.
    image: Option<&'a str>,
    clock: &'a dyn Clock,
    stop: &'a Stop,
    tell: &'a Tell<'a, Found>,
}

impl<'a> On<'a> {
    pub(crate) fn files(self) -> Files<'a> {
        Files::new(self.card)
    }

    fn inside(self, path: &str) -> Line {
        inside(self.image, path)
    }

    /// The path that everybody else knows something by. There is none when it is too long.
    fn known(self, path: &str) -> Option<Line> {
        known(self.image, path)
    }

    async fn run(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Done {
        let files = &mut self.files();
        let inside = |path: &Line| self.inside(path.as_str());
        match (work, permit) {
            (Work::List { folder, from, show }, _) => self.list(files, inside(folder).as_str(), from, show, held).await,
            (Work::Trash { row }, _) => self.list_trash(files, *row).await,
            (Work::Find { word, folder, hidden }, _) => {
                self.find(files, word.as_str(), inside(folder).as_str(), *hidden, held).await
            }
            (Work::FoundAgain, _) => self.find_again(files, held).await,
            (Work::Answer { about, from }, _) => self.answer(files, about, *from).await,
            (Work::Read { path, from, length }, _) => self.read(files, inside(path).as_str(), *from, *length).await,
            (Work::Details { path, id }, _) => self.details(files, inside(path).as_str(), *id).await,
            (Work::Weigh { path }, _) => self.weigh(files, inside(path).as_str()).await,
            (_, Some(permit)) => self.change(files, work, permit).await,
            (_, None) => Err(Cut::Failed(ProblemCode::Refused)),
        }
    }

    async fn change(&self, files: &mut Files<'_>, work: &Work, permit: &Permit) -> Done {
        let inside = |path: &Line| self.inside(path.as_str());
        match work {
            Work::MakeFolder { path } => self.make_folder(files, inside(path).as_str()).await,
            Work::Move { from, to, parts, on_taken, merges } => {
                let (from, to) = (inside(from), inside(to));
                let paths = (from.as_str(), to.as_str());
                self.move_to(files, paths, &Ends::of(parts), *on_taken, *merges, permit).await
            }
            Work::ToTrash { path, parts, favorite } => {
                let id = self.to_trash(files, inside(path).as_str(), &Ends::of(parts), *favorite, permit).await?;
                self.tell.fact(Found::Trashed(id)).await;
                Ok(())
            }
            Work::Restore { id } => {
                let back = trash::restore(files, *id).await?;
                let now = Found::Now { path: back.path, is_folder: back.is_folder, favorite: back.favorite };
                self.tell.fact(now).await;
                Ok(())
            }
            Work::Delete { path, parts } => {
                self.delete(files, inside(path).as_str(), &Ends::of(parts), self.stop).await
            }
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
            | Work::Weigh { .. }
            | Work::Copy { .. }
            | Work::Unpack { .. }
            | Work::Pack { .. }
            | Work::MakeImage { .. }
            | Work::Lend { .. } => Ok(()),
        }
    }

    async fn list(&self, files: &mut Files<'_>, folder: &str, from: &From, show: &Show, held: &mut Held) -> Done {
        // So much is at hand on each side of a row, or nothing more is there.
        const AIR: usize = 8;
        let named = |Row { name, is_folder, .. }: Row<'_>| From::Name { name: Line::of(name), is_folder };
        let Held { window, folder: last, .. } = held;
        let wanted = if let From::Row(row) = from { Some(*row) } else { None };
        // A row by its number is near one of those that were at hand last.
        let outside = self.known(folder).unwrap_or_default();
        let known = wanted.filter(|_| *last == outside).and_then(|row| window.at_row(row)).map(named);
        let mut is_last = wanted.is_none() || known.is_some();
        let mut from = known.unwrap_or_else(|| if wanted.is_some() { From::Start } else { from.clone() });
        *last = outside;
        loop {
            window.clear();
            let each = files.list(Path::named(folder)?, Place::START, |listed| {
                let Info { is_folder, is_hidden, .. } = listed.info;
                // A name that begins with a dot is one that a computer hides.
                let is_shown = (show.hidden || !is_hidden && !listed.name.starts_with('.'))
                    && (is_folder || show.files.have(listed.name))
                    && trash::join(last.as_str(), listed.name).as_ref() != Some(&show.without);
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
        let first = if folder == CARD && self.image.is_none() { &FIRST[..] } else { &[] };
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
                let is_ours = path == trash::FOLDER || !hidden && OURS.contains(&path);
                if is_ours && self.image.is_none() || !hidden && name.starts_with('.') {
                    walk.skip();
                    continue;
                }
                if first.contains(&path) {
                    walk.skip();
                }
                if !has(name, word) {
                    continue;
                }
                // Nobody could ask for one whose path is too long.
                let Some(path) = self.known(path) else { continue };
                if !held.found.push(Row { name: path.as_str(), is_folder, id: 0 }) {
                    self.tell.fact(Found::More).await;
                    return Ok(());
                }
                self.tell.fact(Found::Row { name: path, is_folder, id: 0 }).await;
            }
        }
        Ok(())
    }

    async fn find_again(&self, files: &mut Files<'_>, held: &Held) -> Done {
        for Row { name, is_folder, id } in (0..held.found.count()).filter_map(|at| held.found.get(at)) {
            match files.stat(Path::named(self.inside(name).as_str())?).await {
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
        let folder = self.inside(folder.as_str());
        let mut walk = Walk::new(folder.clone());
        while let Some(seen) = walk.next(files).await? {
            let (Seen::File(info) | Seen::Folder(info)) = seen else { continue };
            let path = Line::of(walk.path());
            let rest = path.as_str().strip_prefix(folder.as_str()).unwrap_or_default();
            let is_trash = self.image.is_none() && path.as_str() == trash::FOLDER;
            if is_trash || depth > 0 && rest.matches('/').count() >= depth as usize {
                walk.skip();
            }
            if is_trash || !has(split(path.as_str()).1, word.as_str()) {
                continue;
            }
            let Some(path) = self.known(path.as_str()) else { continue };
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
                    self.tell.fact(Found::Md5(sum.sum())).await;
                    return Ok(());
                }
                sum.add(&bytes[..count]);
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
        // An image has none.
        let has_no_trash = self.image.is_some() || is_in(path, trash::FOLDER);
        // A folder is only measured when it is to go there, so that the question comes at once.
        let fits_trash = !has_no_trash && (is_folder || size < SMALL || size <= trash::room(self.space().await?.total));
        self.tell.fact(Found::Weighed { is_folder, has_something, fits_trash }).await;
        Ok(())
    }

    async fn space(&self) -> Result<Space, Error> {
        Slot::new(self.card).space().await
    }

    /// Nothing is done when the name is taken, and the screen hears one that is free.
    pub(crate) async fn refuse_taken(&self, files: &mut Files<'_>, path: &str, parts: &[&str]) -> Done {
        if trash::is_taken(files, path, parts).await? {
            let (folder, name) = split(path);
            let free = trash::find_free(files, folder, name, parts).await?;
            self.tell.fact(Found::Free(self.known(free.as_str()).unwrap_or_default())).await;
            return Err(Cut::Failed(ProblemCode::Exists));
        }
        Ok(())
    }

    /// The place that something gets when it wants this path. `itself` is the path that it has, in the same files.
    async fn place_for(
        &self,
        files: &mut Files<'_>,
        itself: Option<&str>,
        to: &str,
        parts: &[&str],
        on_taken: OnTaken,
    ) -> Result<Taking, Cut> {
        let mut over = None;
        match on_taken {
            OnTaken::Refuse => self.refuse_taken(files, to, parts).await?,
            OnTaken::Number => {
                let (folder, name) = split(to);
                return Ok(Taking { to: trash::find_free(files, folder, name, parts).await?, over });
            }
            OnTaken::Replace => {
                if trash::is_taken(files, to, &[]).await? {
                    // It would go to the trash itself.
                    if itself.is_some_and(|itself| is_in(itself, to)) {
                        return Err(Error::Inside.into());
                    }
                    over = Some(self.trash_for(files, to, parts).await?);
                }
            }
        }
        Ok(Taking { to: Line::whole(to).ok_or(Error::BadName)?, over })
    }

    async fn make_folder(&self, files: &mut Files<'_>, path: &str) -> Done {
        self.refuse_taken(files, path, &[]).await?;
        files.make_folder(Path::named(path)?).await?;
        self.now(path, true).await;
        Ok(())
    }

    async fn now(&self, path: &str, is_folder: bool) {
        let path = self.known(path).unwrap_or_default();
        self.tell.fact(Found::Now { path, is_folder, favorite: None }).await;
    }

    async fn move_to(
        &self,
        files: &mut Files<'_>,
        (from, to): (&str, &str),
        parts: &[&str],
        on_taken: OnTaken,
        merges: bool,
        permit: &Permit,
    ) -> Done {
        let parts = parts_for(to, parts);
        let info = files.stat(Path::named(from)?).await?;
        if merges && info.is_folder && files.stat(Path::named(to)?).await.is_ok_and(|other| other.is_folder) {
            let count = trash::merge(files, from, to).await?;
            // Nobody knows any more which ones got a number.
            if count == 0 {
                self.takes_along(files, from, Some(to)).await;
            }
            self.tell.fact(Found::Count(count)).await;
            self.now(to, true).await;
            return Ok(());
        }
        // Only its capitals are other ones, so the name that is taken is its own.
        let place = match is_same(from, to) {
            true => Taking { to: Line::of(to), over: None },
            false => self.place_for(files, Some(from), to, parts, on_taken).await?,
        };
        let (to, who) = (&place.to, who(permit));
        trash::move_to(files, from, to.as_str(), parts, place.over(parts, &who, self.clock)).await?;
        self.takes_along(files, from, Some(to.as_str())).await;
        self.now(to.as_str(), info.is_folder).await;
        Ok(())
    }

    /// The thing is where it has to be, whatever happens to the lists of the others.
    async fn takes_along(&self, files: &mut Files<'_>, from: &str, to: Option<&str>) {
        if self.image.is_none() {
            let _ = follow::goes(files, from, to).await;
        }
    }

    /// All files of a thing.
    async fn measure(&self, files: &mut Files<'_>, path: &str, parts: &[&str]) -> Result<Measured, Cut> {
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

    pub(crate) async fn check_room(&self, bytes: u64) -> Done {
        let free = self.space().await?.free;
        if bytes <= free {
            return Ok(());
        }
        self.tell.fact(Found::Missing(bytes - free)).await;
        Err(Cut::Failed(ProblemCode::Full))
    }

    async fn to_trash(
        self,
        files: &mut Files<'_>,
        path: &str,
        parts: &[&str],
        favorite: Option<u32>,
        permit: &Permit,
    ) -> Result<u32, Cut> {
        let InTrash { bytes, room } = self.trash_for(files, path, parts).await?;
        let thing = Put { path, parts, who: &who(permit), when: self.clock.date(), bytes, favorite };
        Ok(trash::put(files, thing, room).await?)
    }

    /// What it takes for a thing to go to the trash, or that it cannot go there, whatever is done.
    async fn trash_for(&self, files: &mut Files<'_>, path: &str, parts: &[&str]) -> Result<InTrash, Cut> {
        let is_none = self.image.is_some() || is_in(path, trash::FOLDER) || path == CARD;
        if !is_none {
            let bytes = self.measure(files, path, parts).await?.bytes;
            let room = trash::room(self.space().await?.total);
            if bytes <= room {
                return Ok(InTrash { bytes, room });
            }
        }
        Err(Cut::Failed(ProblemCode::Unsupported))
    }

    /// What went for good, and what is still there.
    async fn freed(&self, files: &mut Files<'_>, before: u64) -> Done {
        let all = trash::totals(files).await?;
        self.tell.fact(Found::Freed { bytes: before.saturating_sub(all.bytes), left: all.things }).await;
        Ok(())
    }

    async fn delete(&self, files: &mut Files<'_>, path: &str, parts: &[&str], stop: &Stop) -> Done {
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
            let cleared = stop.race(|| trash::clear(files, part.as_str(), &mut each)).await;
            match cleared.map_err(|_| Cut::Stopped)? {
                Ok(()) => before += gone,
                Err(Error::NotFound) if at > 0 => {}
                Err(error) => return Err(error.into()),
            }
        }
        self.takes_along(files, path, None).await;
        Ok(())
    }
}

/// How large a thing is that goes to the trash, and how much that may have.
struct InTrash {
    bytes: u64,
    room: u64,
}

/// The path that a thing gets, and what has it now.
struct Taking {
    to: Line,
    over: Option<InTrash>,
}

impl Taking {
    fn over<'a>(&'a self, parts: &'a [&'a str], who: &'a Who, clock: &dyn Clock) -> Option<Over<'a>> {
        let InTrash { bytes, room } = *self.over.as_ref()?;
        let old = Put { path: self.to.as_str(), parts, who, when: clock.date(), bytes, favorite: None };
        Some(Over { old, room })
    }
}

fn who(permit: &Permit) -> Who {
    permit.program().map_or(Who::Person, |name| Who::Program(name.clone()))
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
fn parts_for<'a>(to: &str, parts: &'a [&'a str]) -> &'a [&'a str] {
    if parts.iter().any(|end| ends_with(to, end)) { parts } else { &[] }
}

fn kilobytes(bytes: u64) -> u32 {
    bytes.div_ceil(1024).min(u32::MAX.into()) as u32
}
