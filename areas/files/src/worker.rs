// SPDX-License-Identifier: GPL-3.0-only

//! Does each [`Work`] with the files of the card. Each part of the area has a function of its own for its works, so that it
//! brings the code of no other one.

use core::{ops::ControlFlow, pin::pin};

use oxiflipper_app::Tell;
use oxiflipper_archive::WINDOW;
use oxiflipper_design::Line;
use oxiflipper_ports::{Card, Clock, Files, Images, Path, Slot, Stop, apart, close_image, open_image};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place, Space};
use oxiflipper_trash::{self as trash, Measured, Put, Who, is_in, split};
use oxiflipper_ui::{Ending, Permit, card_code};

use crate::{
    ANSWERS, BROWSER, CARD, DELETING, ERRANDS, JOBS, MAKING, UNPACKING, follow,
    names::{ends_with, split_image},
    rows::{From, Row},
    work::{Found, Held, Show, Work},
};

mod answer;
mod delete;
mod errands;
mod jobs;
mod look;
mod make;
mod unpack;

/// Whether the works of a part need the window where a packed archive comes out.
pub const fn needs_window(part: u8) -> bool {
    part == UNPACKING
}

/// Whoever has the card, the time and the ears of the screens.
#[derive(Clone, Copy)]
pub struct Worker<'a> {
    pub card: &'a dyn Card,
    /// For what is in a disk image. When there is none, the image is in use: another job has one open, or there is no
    /// memory left for it.
    pub images: Option<&'a dyn Images>,
    pub clock: &'a dyn Clock,
    pub stop: &'a Stop,
    pub tell: &'a Tell<'a, Found>,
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

/// Of another part, or without the yes that it needs. The shell starts no such work.
const NOT_OURS: Cut = Cut::Failed(ProblemCode::Refused);

/// It is not the card that cannot be read.
fn of_image(cut: Cut) -> Cut {
    match cut {
        Cut::Failed(ProblemCode::CardUnreadable) => Cut::Failed(ProblemCode::Damaged),
        Cut::Failed(ProblemCode::InTheWay) => Cut::Failed(ProblemCode::Failed),
        cut => cut,
    }
}

impl Worker<'_> {
    /// Does a work of this part of the area, for whoever has the code of all of them. Only what [needs a
    /// window](needs_window) is lent one.
    pub async fn run(
        &self,
        part: u8,
        work: &Work,
        held: &mut Held,
        permit: Option<&Permit>,
        window: Option<&mut [u8; WINDOW]>,
    ) -> Ending {
        match (part, window) {
            (BROWSER, _) => pin!(self.look(work, held)).await,
            (ERRANDS, _) => pin!(self.run_errand(work, held, permit)).await,
            (JOBS, _) => pin!(self.run_job(work, permit)).await,
            (UNPACKING, Some(window)) => pin!(self.run_unpacking(work, permit, window)).await,
            (DELETING, _) => pin!(self.run_deleting(work, permit)).await,
            (MAKING, _) => pin!(self.run_making(work, permit)).await,
            (ANSWERS, _) => pin!(self.answer(work)).await,
            _ => ending(Err(NOT_OURS)),
        }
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

    fn images(&self) -> Result<&dyn Images, Error> {
        self.images.ok_or(Error::InUse)
    }

    /// The files of the card itself.
    pub(crate) fn outside(&self) -> On<'_> {
        let Self { card, clock, stop, tell, .. } = *self;
        On { card, image: None, clock, stop, tell }
    }

    /// The files that are in an image, or those of the card.
    async fn open<'a>(&'a self, image: Option<&'a str>) -> Result<On<'a>, Error> {
        let outside = self.outside();
        let Some(image) = image else { return Ok(outside) };
        let images = self.images()?;
        open_image(images, Path::named(image)?).await?;
        Ok(On { card: images, image: Some(image), ..outside })
    }

    async fn close(&self, image: Option<&str>) -> Result<(), Error> {
        if image.is_some() { close_image(self.images()?).await } else { Ok(()) }
    }

    /// Does something with the files that are in an image, or with those of the card.
    async fn with(&self, image: Option<&str>, work: impl AsyncFnOnce(On<'_>) -> Done) -> Done {
        let done = match self.open(image).await {
            Ok(on) => {
                let done = apart(|| work(on)).await;
                let closed = self.close(image).await;
                done.and_then(|()| Ok(closed?))
            }
            Err(error) => Err(error.into()),
        };
        if image.is_some() { done.map_err(of_image) } else { done }
    }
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

    async fn now(&self, path: &str, is_folder: bool) {
        let path = self.known(path).unwrap_or_default();
        self.tell.fact(Found::Now { path, is_folder, favorite: None }).await;
    }

    /// All files of a thing.
    async fn measure(&self, files: &mut Files<'_>, path: &str, parts: &[&str]) -> Result<Measured, Cut> {
        let mut all = Measured::default();
        for (at, part) in trash::family(path, parts).enumerate() {
            let part = part.ok_or(Error::BadName)?;
            let measure = async || trash::measure(files, part.as_str(), &mut |_| {}).await;
            match self.stop.race(measure).await.map_err(|_| Cut::Stopped)? {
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

    async fn to_trash(
        self,
        files: &mut Files<'_>,
        path: &str,
        parts: &[&str],
        favorite: Option<u32>,
        permit: &Permit,
    ) -> Result<u32, Cut> {
        let InTrash { bytes, room } = self.trash_for(files, path, parts).await?;
        let thing = Put { path, parts, with: None, who: &who(permit), when: self.clock.date(), bytes, favorite };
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

    async fn delete(&self, files: &mut Files<'_>, path: &str, parts: &[&str]) -> Done {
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
        self.takes_along(files, path, None).await;
        Ok(())
    }

    /// The thing is where it has to be, whatever happens to the lists of the others.
    async fn takes_along(&self, files: &mut Files<'_>, from: &str, to: Option<&str>) {
        if self.image.is_none() {
            let _ = follow::goes(files, from, to).await;
        }
    }
}

/// The path that something has in an image, or on the card when there is none.
fn inside(image: Option<&str>, path: &str) -> Line {
    match image.and_then(|image| path.strip_prefix(image)) {
        Some(rest) => Line::from_format(format_args!("{CARD}{rest}")),
        None => Line::of(path),
    }
}

/// The path that everybody else knows it by. There is none when it is too long.
fn known(image: Option<&str>, path: &str) -> Option<Line> {
    let Some(image) = image else { return Line::whole(path) };
    let rest = path.strip_prefix(CARD).unwrap_or(path);
    let known = Line::from_format(format_args!("{image}{rest}"));
    (known.as_str().len() == image.len() + rest.len()).then_some(known)
}

/// How large a thing is that goes to the trash, and how much that may have.
struct InTrash {
    bytes: u64,
    room: u64,
}

fn who(permit: &Permit) -> Who {
    permit.program().map_or(Who::Person, |name| Who::Program(name.clone()))
}

/// What belongs together goes together, unless the new name makes it another kind of thing.
fn parts_for<'a>(to: &str, parts: &'a [&'a str]) -> &'a [&'a str] {
    if parts.iter().any(|end| ends_with(to, end)) { parts } else { &[] }
}
