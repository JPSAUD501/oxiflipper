// SPDX-License-Identifier: GPL-3.0-only

//! What takes long, or is only done for a program: copies, moves between the card and a disk image, archives, and the way
//! back from the trash.

use core::{cell::Cell, pin::pin};

use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, Files, Path};
use oxiflipper_protocol::oxi::{OnTaken, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_trash::{self as trash, Between, End, Over, Put, Watch, Who, is_in, is_same, split};
use oxiflipper_ui::{Ending, Permit};

use super::{Cut, Done, InTrash, NOT_OURS, On, Worker, ending, inside, known, of_image, parts_for, who};
use crate::{
    CARD,
    work::{Ends, Found, Work},
};

/// How often a job that waits for the card looks whether it is back.
const LOOKS_MS: u64 = 400;

/// Where a thing comes from and where it goes, when that is in a disk image. For all but a few works it is the same place.
#[derive(Clone, Copy)]
pub(super) struct ImagesOf<'a> {
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
}

impl ImagesOf<'_> {
    pub fn blame(self, done: Done) -> Done {
        if self.from.or(self.to).is_some() { done.map_err(of_image) } else { done }
    }
}

impl Worker<'_> {
    /// The works of the third part. Nothing of it is done without a permit.
    pub async fn run_job(&self, work: &Work, permit: Option<&Permit>) -> Ending {
        let Some(permit) = permit else { return ending(Err(NOT_OURS)) };
        ending(pin!(self.begin_job(work, permit)).await)
    }

    async fn begin_job(&self, work: &Work, permit: &Permit) -> Done {
        let (from, to) = match work {
            Work::Copy { from, to, .. } | Work::Move { from, to, .. } | Work::Pack { from, to } => (from, to),
            Work::MakeImage { path, megabytes } => return self.make_image(path.as_str(), *megabytes).await,
            Work::Restore { id } => return self.outside().restore(*id).await,
            _ => return Err(NOT_OURS),
        };
        let images = self.images_of(from, to).await?;
        let paths = (from.as_str(), to.as_str());
        images.blame(match work {
            Work::Copy { parts, on_taken, .. } => {
                pin!(self.copy(images, paths, &Ends::of(parts), *on_taken, permit)).await
            }
            Work::Move { parts, on_taken, merges, .. } => {
                pin!(self.move_to(images, paths, &Ends::of(parts), (*on_taken, *merges), permit)).await
            }
            _ => pin!(self.pack(images, paths.0, paths.1)).await,
        })
    }

    async fn move_to(
        &self,
        images: ImagesOf<'_>,
        (from, to): (&str, &str),
        parts: &[&str],
        (on_taken, merges): (OnTaken, bool),
        permit: &Permit,
    ) -> Done {
        if images.from == images.to {
            let paths = (from, to);
            let change = async |on: On<'_>, _: On<'_>| on.move_to(paths, parts, on_taken, merges, permit).await;
            return pin!(self.with_both(images, change)).await;
        }
        if merges {
            return Err(Cut::Failed(ProblemCode::Unsupported));
        }
        // What is deleted is what was copied, and nothing more.
        let parts = parts_for(to, parts);
        pin!(self.copy(images, (from, to), parts, on_taken, permit)).await?;
        let delete = async |on: On<'_>, _: On<'_>| on.delete(&mut on.files(), on.inside(from).as_str(), parts).await;
        pin!(self.with_both(ImagesOf { to: images.from, ..images }, delete)).await
    }

    /// The images that something comes from and goes to.
    pub(super) async fn images_of<'p>(&self, from: &'p Line, to: &'p Line) -> Result<ImagesOf<'p>, Cut> {
        let (from, to) = (from.as_str(), to.as_str());
        let images = ImagesOf { from: self.image_of(from, false).await?, to: self.image_of(to, false).await? };
        let has = |path: &str, image: Option<&str>| image.is_some_and(|image| is_in(image, path));
        // An image would go into itself, or into what it has.
        if images.from != images.to && (has(from, images.to) || has(to, images.from)) {
            return Err(Cut::Failed(ProblemCode::Invalid));
        }
        if images.from.is_some() && images.to.is_some() && images.from != images.to {
            return Err(Cut::Failed(ProblemCode::Unsupported));
        }
        Ok(images)
    }

    /// Does something with the files that it comes from and those that it goes to.
    pub(super) async fn with_both<T, E: From<Error>>(
        &self,
        images: ImagesOf<'_>,
        work: impl AsyncFnOnce(On<'_>, On<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        let (outside, image) = (self.outside(), images.from.or(images.to));
        let inside = self.open(image).await?;
        let of = |image: Option<&str>| if image.is_some() { inside } else { outside };
        let done = pin!(work(of(images.from), of(images.to))).await;
        let closed = self.close(image).await;
        done.and_then(|done| closed.map(|()| done).map_err(E::from))
    }

    async fn copy(
        &self,
        images: ImagesOf<'_>,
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
        let (place, is_folder, bytes) = pin!(self.with_both(images, prepare)).await?;
        let (to, who) = (&place.to, who(permit));
        let over = place.over(parts, &who, self.clock);
        let copy = async |between: Between<'_, '_>, watch: Watch<'_>| {
            trash::copy(between, from, to.as_str(), parts, over, watch).await
        };
        pin!(self.through(images, bytes, copy)).await?;
        self.now_in(images.to, to.as_str(), is_folder).await;
        Ok(())
    }

    /// Does a long job with so many bytes. When the card comes out in the middle, it waits for it and goes on.
    pub(super) async fn through(
        &self,
        images: ImagesOf<'_>,
        bytes: u64,
        mut job: impl AsyncFnMut(Between<'_, '_>, Watch<'_>) -> Result<End, Error>,
    ) -> Done {
        let mut each = |done| self.tell.progress(kilobytes(done), kilobytes(bytes).max(1));
        let has_begun = Cell::new(false);
        loop {
            let watch = Watch { stop: self.stop, each: &mut each, has_begun: &has_begun };
            let end = self.with_both(images, async |from, to| {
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

    async fn pack(&self, images: ImagesOf<'_>, from: &str, to: &str) -> Done {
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
        let all = pin!(self.with_both(images, prepare)).await?;
        let pack = async |between: Between<'_, '_>, watch: Watch<'_>| trash::pack(between, from, to, watch).await;
        pin!(self.through(images, all.bytes, pack)).await?;
        self.tell.fact(Found::Count(all.files)).await;
        self.now_in(images.to, to, false).await;
        Ok(())
    }

    pub(crate) async fn now_in(&self, image: Option<&str>, path: &str, is_folder: bool) {
        let path = known(image, path).unwrap_or_default();
        self.tell.fact(Found::Now { path, is_folder, favorite: None }).await;
    }
}

impl On<'_> {
    async fn restore(&self, id: u32) -> Done {
        let trash::Back { path, is_folder, favorite } = trash::restore(&mut self.files(), id).await?;
        self.tell.fact(Found::Now { path, is_folder, favorite }).await;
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

    async fn move_to(
        &self,
        (from, to): (&str, &str),
        parts: &[&str],
        on_taken: OnTaken,
        merges: bool,
        permit: &Permit,
    ) -> Done {
        let files = &mut self.files();
        let (from, to) = (self.inside(from), self.inside(to));
        let (from, to) = (from.as_str(), to.as_str());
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

    pub(crate) async fn check_room(&self, bytes: u64) -> Done {
        let free = self.space().await?.free;
        if bytes <= free {
            return Ok(());
        }
        self.tell.fact(Found::Missing(bytes - free)).await;
        Err(Cut::Failed(ProblemCode::Full))
    }
}

/// The path that a thing gets, and what has it now.
struct Taking {
    to: Line,
    over: Option<InTrash>,
}

impl Taking {
    fn over<'a>(&'a self, parts: &'a [&'a str], who: &'a Who, clock: &dyn Clock) -> Option<Over<'a>> {
        let InTrash { bytes, room } = *self.over.as_ref()?;
        let old = Put { path: self.to.as_str(), parts, who, when: clock.date(), bytes, favorite: None, with: None };
        Some(Over { old, room })
    }
}

fn kilobytes(bytes: u64) -> u32 {
    bytes.div_ceil(1024).min(u32::MAX.into()) as u32
}
