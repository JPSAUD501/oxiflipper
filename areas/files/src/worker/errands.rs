// SPDX-License-Identifier: GPL-3.0-only

//! What is done for the other areas: a list to pick from, another name and another place.

use core::pin::pin;

use oxiflipper_design::Line;
use oxiflipper_ports::{Files, Path};
use oxiflipper_protocol::oxi::OnTaken;
use oxiflipper_trash::{self as trash, is_same};
use oxiflipper_ui::{Ending, Permit};

use super::{Done, NOT_OURS, On, Worker, ending, parts_for};
use crate::work::{Ends, Held, Work};

impl Worker<'_> {
    /// The works of the second part. What changes something on the card is only done with a permit.
    pub async fn run_errand(self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Ending {
        ending(pin!(self.begin_errand(work, held, permit)).await)
    }

    async fn begin_errand(&self, work: &Work, held: &mut Held, permit: Option<&Permit>) -> Done {
        let image = match work {
            Work::List { folder: path, .. } => self.image_of(path.as_str(), true).await?,
            Work::MakeFolder { path } | Work::Move { from: path, .. } => self.image_of(path.as_str(), false).await?,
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
            (Work::MakeFolder { path }, Some(_)) => self.make_folder(files, inside(path).as_str()).await,
            (Work::Move { from, to, parts, on_taken: OnTaken::Refuse, merges: false }, Some(_)) => {
                self.rename(files, inside(from).as_str(), inside(to).as_str(), &Ends::of(parts)).await
            }
            _ => Err(NOT_OURS),
        }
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
        if !is_same(from, to) {
            self.refuse_taken(files, to, parts).await?;
        }
        trash::move_to(files, from, to, parts, None).await?;
        self.takes_along(files, from, Some(to)).await;
        self.now(to, info.is_folder).await;
        Ok(())
    }
}
