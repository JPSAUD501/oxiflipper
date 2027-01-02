// SPDX-License-Identifier: GPL-3.0-only

//! What goes to the trash, and what goes for good.

use core::pin::pin;

use oxiflipper_design::Line;
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::Info;
use oxiflipper_trash::{self as trash, is_in};
use oxiflipper_ui::{Ending, Permit};

use super::{Cut, Done, NOT_OURS, On, Worker, ending};
use crate::work::{Ends, Found, Work};

/// A file under this fits in the trash of any card there is, so nobody waits for the size of the card.
const SMALL: u64 = 1 << 20;

impl Worker<'_> {
    /// The works of the part that deletes. What changes something on the card is only done with a permit.
    pub async fn run_deleting(self, work: &Work, permit: Option<&Permit>) -> Ending {
        ending(pin!(self.begin_deleting(work, permit)).await)
    }

    async fn begin_deleting(&self, work: &Work, permit: Option<&Permit>) -> Done {
        let image = match work {
            Work::Weigh { path } | Work::ToTrash { path, .. } | Work::Delete { path, .. } => {
                self.image_of(path.as_str(), false).await?
            }
            _ => None,
        };
        pin!(self.with(image, async |on| pin!(on.run_deleting(work, permit)).await)).await
    }
}

impl On<'_> {
    async fn run_deleting(&self, work: &Work, permit: Option<&Permit>) -> Done {
        let files = &mut self.files();
        let inside = |path: &Line| self.inside(path.as_str());
        match (work, permit) {
            (Work::Weigh { path }, _) => self.weigh(files, inside(path).as_str()).await,
            (Work::ToTrash { path, parts, favorite }, Some(permit)) => {
                let id = self.to_trash(files, inside(path).as_str(), &Ends::of(parts), *favorite, permit).await?;
                self.tell.fact(Found::Trashed(id)).await;
                Ok(())
            }
            (Work::Delete { path, parts }, Some(_)) => {
                self.delete(files, inside(path).as_str(), &Ends::of(parts)).await
            }
            (Work::Remove { id }, Some(_)) => self.free(files, Some(*id)).await,
            (Work::Empty, Some(_)) => self.free(files, None).await,
            _ => Err(NOT_OURS),
        }
    }

    /// Deletes one thing in the trash for good, or all of them.
    async fn free(&self, files: &mut Files<'_>, id: Option<u32>) -> Done {
        let before = trash::totals(files).await?.bytes;
        let free = async || match id {
            Some(id) => trash::remove(files, id, &mut |gone| self.tell.progress(gone, 0)).await,
            None => trash::empty(files, &mut |done, all| self.tell.progress(done, all)).await.map(drop),
        };
        self.stop.race(free).await.map_err(|_| Cut::Stopped)??;
        let all = trash::totals(files).await?;
        self.tell.fact(Found::Freed { bytes: before.saturating_sub(all.bytes), left: all.things }).await;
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
}
