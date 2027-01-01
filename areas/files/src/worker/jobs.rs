// SPDX-License-Identifier: GPL-3.0-only

//! What takes long, or is only done for a program: copies, and moves between the card and a disk image.

use core::{cell::Cell, pin::pin};

use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, Files, Path, apart};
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

impl<'a> ImagesOf<'a> {
    /// There is never more than one that is open.
    pub fn any(self) -> Option<&'a str> {
        self.from.or(self.to)
    }

    pub fn blame(self, done: Done) -> Done {
        if self.any().is_some() { done.map_err(of_image) } else { done }
    }
}

impl Worker<'_> {
    /// The works of the third part. Nothing of it is done without a permit.
    pub async fn run_job(self, work: &Work, permit: Option<&Permit>) -> Ending {
        let Some(permit) = permit else { return ending(Err(NOT_OURS)) };
        ending(pin!(self.begin_job(work, permit)).await)
    }

    async fn begin_job(&self, work: &Work, permit: &Permit) -> Done {
        let (from, to) = match work {
            Work::Copy { from, to, .. } | Work::Move { from, to, .. } => (from, to),
            _ => return Err(NOT_OURS),
        };
        let images = self.images_of(from, to).await?;
        let paths = (from.as_str(), to.as_str());
        images.blame(match work {
            Work::Copy { parts, on_taken, .. } => {
                let parts = Ends::of(parts);
                apart(|| self.copy(images, paths, &parts, *on_taken, permit)).await
            }
            Work::Move { parts, on_taken, merges, .. } => {
                let parts = Ends::of(parts);
                apart(|| self.move_to(images, paths, &parts, (*on_taken, *merges), permit)).await
            }
            _ => Err(NOT_OURS),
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
            let (on, _) = self.open_both(images).await?;
            let done = apart(|| on.move_to((from, to), parts, on_taken, merges, permit)).await;
            return done.and(self.close(images.any()).await.map_err(Cut::from));
        }
        if merges {
            return Err(Cut::Failed(ProblemCode::Unsupported));
        }
        // What is deleted is what was copied, and nothing more.
        let parts = parts_for(to, parts);
        apart(|| self.copy(images, (from, to), parts, on_taken, permit)).await?;
        let images = ImagesOf { to: images.from, ..images };
        let (on, _) = self.open_both(images).await?;
        let done = apart(async || on.delete(&mut on.files(), on.inside(from).as_str(), parts).await).await;
        done.and(self.close(images.any()).await.map_err(Cut::from))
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

    /// The files that something comes from, and those that it goes to. Whoever asks [closes](Self::close) the image
    /// afterwards, whatever came of it. What went wrong first is what counts.
    pub(super) async fn open_both<'a>(&'a self, images: ImagesOf<'a>) -> Result<(On<'a>, On<'a>), Error> {
        let (outside, inside) = (self.outside(), self.open(images.any()).await?);
        let of = |image: Option<&str>| if image.is_some() { inside } else { outside };
        Ok((of(images.from), of(images.to)))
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
        let (on, there) = self.open_both(images).await?;
        let prepare = async || {
            let is_folder = on.files().stat(Path::named(from)?).await?.is_folder;
            // In an image nothing is the thing itself.
            let itself = (images.from == images.to).then_some(from);
            let (mut here, mut files) = (on.files(), there.files());
            let place = apart(|| there.place_for(&mut files, itself, to.as_str(), parts, on_taken)).await?;
            let all = apart(|| on.measure(&mut here, from, parts)).await?;
            there.check_room(all.bytes).await?;
            Ok::<_, Cut>((place, is_folder, all.bytes))
        };
        let prepared = apart(prepare).await;
        let closed = self.close(images.any()).await;
        let (place, is_folder, bytes) = prepared?;
        closed?;
        let (to, who) = (&place.to, who(permit));
        let over = place.over(parts, &who, self.clock);
        let copy = async |between: Between<'_, '_>, watch: Watch<'_>| {
            apart(|| trash::copy(between, from, to.as_str(), parts, over, watch)).await
        };
        apart(|| self.through(images, bytes, copy)).await?;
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
            let done = match self.open_both(images).await {
                Ok((from, to)) => {
                    let watch = Watch { stop: self.stop, each: &mut each, has_begun: &has_begun };
                    let (mut one, mut other) = (from.files(), to.files());
                    let between = match images.from == images.to {
                        true => Between::One(&mut one),
                        false => Between::Two { from: &mut one, to: &mut other },
                    };
                    let done = job(between, watch).await;
                    let closed = self.close(images.any()).await;
                    done.and_then(|end| closed.map(|()| end))
                }
                Err(error) => Err(error),
            };
            match done {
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

    pub(crate) async fn now_in(&self, image: Option<&str>, path: &str, is_folder: bool) {
        let path = known(image, path).unwrap_or_default();
        self.tell.fact(Found::Now { path, is_folder, favorite: None }).await;
    }
}

impl On<'_> {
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
                    over = Some(pin!(self.trash_for(files, to, parts)).await?);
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
            let count = apart(|| trash::merge(files, from, to)).await?;
            // Nobody knows any more which ones got a number.
            if count == 0 {
                pin!(self.takes_along(files, from, Some(to))).await;
            }
            self.tell.fact(Found::Count(count)).await;
            self.now(to, true).await;
            return Ok(());
        }
        // Only its capitals are other ones, so the name that is taken is its own.
        let place = match is_same(from, to) {
            true => Taking { to: Line::of(to), over: None },
            false => apart(|| self.place_for(files, Some(from), to, parts, on_taken)).await?,
        };
        let (to, who) = (&place.to, who(permit));
        match place.over(parts, &who, self.clock) {
            Some(over) => trash::move_over(files, from, to.as_str(), parts, over).await?,
            None => trash::move_to(files, from, to.as_str(), parts).await?,
        }
        apart(|| self.takes_along(files, from, Some(to.as_str()))).await;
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
