// SPDX-License-Identifier: GPL-3.0-only

//! What is done for the other areas: another name, another place, the trash, and what goes for good.

use core::pin::pin;

use oxiflipper_design::Line;
use oxiflipper_ports::{Files, Path};
use oxiflipper_protocol::oxi::OnTaken;
use oxiflipper_storage::Info;
use oxiflipper_trash as trash;
use oxiflipper_ui::{Ending, Permit};

use super::{Done, NOT_OURS, On, Worker, ending, is_itself, parts_for};
use crate::{
    names::is_in,
    work::{Ends, Found, Held, Work},
};

/// A file under this fits in the trash of any card there is, so nobody waits for the size of the card.
const SMALL: u64 = 1 << 20;

impl Worker<'_> {
    /// The works of the second part. What changes something on the card is only done with a permit.
    pub async fn run_errand(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Ending {
        ending(pin!(self.begin_errand(work, held, permit)).await)
    }

    async fn begin_errand(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Done {
        let image = match work {
            Work::List { folder: path, .. } => self.image_of(path.as_str(), true).await?,
            Work::Weigh { path }
            | Work::MakeFolder { path }
            | Work::Move { from: path, .. }
            | Work::ToTrash { path, .. }
            | Work::Delete { path, .. } => self.image_of(path.as_str(), false).await?,
            _ => None,
        };
        pin!(self.with(image, async |on| pin!(on.run_errand(work, held, permit)).await)).await
    }
}

impl On<'_> {
    async fn run_errand(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Done {
        let files = &mut self.files();
        let inside = |path: &Line| self.inside(path.as_str());
        match (work, permit) {
            (Work::List { folder, from, show }, _) => self.list(files, inside(folder).as_str(), from, show, held).await,
            (Work::Weigh { path }, _) => self.weigh(files, inside(path).as_str()).await,
            (Work::MakeFolder { path }, Some(_)) => self.make_folder(files, inside(path).as_str()).await,
            (Work::Move { from, to, parts, on_taken: OnTaken::Refuse, merges: false }, Some(_)) => {
                self.rename(files, inside(from).as_str(), inside(to).as_str(), &Ends::of(parts)).await
            }
            (Work::ToTrash { path, parts, favorite }, Some(permit)) => {
                let id = self.to_trash(files, inside(path).as_str(), &Ends::of(parts), *favorite, permit).await?;
                self.tell.fact(Found::Trashed(id)).await;
                Ok(())
            }
            (Work::Delete { path, parts }, Some(_)) => {
                self.delete(files, inside(path).as_str(), &Ends::of(parts), self.stop).await
            }
            (Work::Remove { id }, Some(_)) => self.free(files, Some(*id)).await,
            (Work::Empty, Some(_)) => self.free(files, None).await,
            _ => Err(NOT_OURS),
        }
    }

    /// Deletes one thing in the trash for good, or all of them.
    async fn free(&self, files: &mut Files<'_>, id: Option<u32>) -> Done {
        let before = trash::totals(files).await?.bytes;
        match id {
            Some(id) => trash::remove(files, id, &mut |gone| self.tell.progress(gone, 0)).await?,
            None => _ = trash::empty(files, &mut |done, all| self.tell.progress(done, all)).await?,
        }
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

    async fn make_folder(&self, files: &mut Files<'_>, path: &str) -> Done {
        self.refuse_taken(files, path, &[]).await?;
        files.make_folder(Path::named(path)?).await?;
        self.now(path, true).await;
        Ok(())
    }

    /// Another name, another place, or both.
    async fn rename(&self, files: &mut Files<'_>, from: &str, to: &str, parts: &[&str]) -> Done {
        let parts = parts_for(to, parts);
        let info = files.stat(Path::named(from)?).await?;
        if !is_itself(from, to) {
            self.refuse_taken(files, to, parts).await?;
        }
        trash::move_to(files, from, to, parts).await?;
        self.takes_along(files, from, Some(to)).await;
        self.now(to, info.is_folder).await;
        Ok(())
    }
}
