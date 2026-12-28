// SPDX-License-Identifier: GPL-3.0-only

//! What a program gets to know, some rows at a time.

use core::{ops::ControlFlow, pin::pin};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::Files;
use oxiflipper_storage::{Error, Stamp};
use oxiflipper_trash::{self as trash, Seen, Walk, split};
use oxiflipper_ui::Ending;

use super::{Done, NOT_OURS, On, Worker, ending, look::was_at};
use crate::{
    names::has,
    work::{ANSWER, About, Found, Size, WORD, Work, told},
};

impl Worker<'_> {
    pub async fn answer(&self, work: &Work) -> Ending {
        ending(pin!(self.begin_to_answer(work)).await)
    }

    async fn begin_to_answer(&self, work: &Work) -> Done {
        let Work::Answer { about, from } = work else { return Err(NOT_OURS) };
        let image = match about {
            About::Find { folder, .. } | About::Tree { folder, .. } => self.image_of(folder.as_str(), true).await?,
            About::Trash => None,
        };
        pin!(self.with(image, async |on| pin!(on.answer(&mut on.files(), about, *from)).await)).await
    }
}

impl On<'_> {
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
    async fn give(&mut self, path: Line, when: Option<Stamp>, size: Size, id: u32) -> ControlFlow<()> {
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
