// SPDX-License-Identifier: GPL-3.0-only

//! What only reads.

use core::{ops::ControlFlow, pin::pin};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_hash::Md5;
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::Error;
use oxiflipper_trash::{self as trash, Kept, Measured, Seen, Walk, split};
use oxiflipper_ui::Ending;

use super::{Cut, Done, NOT_OURS, On, Worker, ending};
use crate::{
    CARD,
    names::has,
    rows::{MOST, Row},
    work::{ANSWER, About, Found, Held, PIECE, Size, WORD, Work, told},
};

/// Where things are saved, so a search looks there first.
const FIRST: [&str; 6] = ["/ext/subghz", "/ext/nfc", "/ext/infrared", "/ext/lfrfid", "/ext/ibutton", "/ext/badusb"];

/// What the firmware keeps on the card for itself, which nobody looks for.
const OURS: [&str; 2] = ["/ext/oxiflipper", "/ext/asset_packs"];

impl Worker<'_> {
    /// The works of the first part. None of them changes anything.
    pub async fn look(&self, work: &Work, held: &mut Held) -> Ending {
        ending(pin!(self.begin_to_look(work, held)).await)
    }

    async fn begin_to_look(&self, work: &Work, held: &mut Held) -> Done {
        let found;
        let image = match work {
            Work::List { folder: path, .. }
            | Work::Find { folder: path, .. }
            | Work::Answer { about: About::Find { folder: path, .. } | About::Tree { folder: path, .. }, .. } => {
                self.image_of(path.as_str(), true).await?
            }
            Work::FoundAgain => {
                found = held.found.get(0).map(|row| Line::of(row.name)).unwrap_or_default();
                self.image_of(found.as_str(), false).await?
            }
            Work::Read { path, .. } | Work::Details { path, id: None } => self.image_of(path.as_str(), false).await?,
            _ => None,
        };
        pin!(self.with(image, async |on| pin!(on.look(work, held)).await)).await
    }
}

impl On<'_> {
    async fn look(&self, work: &Work, held: &mut Held) -> Done {
        let files = &mut self.files();
        let inside = |path: &Line| self.inside(path.as_str());
        match work {
            Work::List { folder, from, show } => self.list(files, inside(folder).as_str(), from, show, held).await,
            Work::Trash { row } => self.list_trash(files, *row).await,
            Work::Find { word, folder, hidden } => {
                self.find(files, word.as_str(), inside(folder).as_str(), *hidden, held).await
            }
            Work::FoundAgain => self.find_again(files, held).await,
            Work::Answer { about, from } => self.answer(files, about, *from).await,
            Work::Read { path, from, length } => self.read(files, inside(path).as_str(), *from, *length).await,
            Work::Details { path, id } => self.details(files, inside(path).as_str(), *id).await,
            _ => Err(NOT_OURS),
        }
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
