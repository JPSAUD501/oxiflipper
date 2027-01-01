// SPDX-License-Identifier: GPL-3.0-only

//! What makes something new on the card: an archive, an empty disk image, and what comes back from the trash.

use oxiflipper_ports::apart;
use oxiflipper_trash::{self as trash, Between, Watch};
use oxiflipper_ui::{Ending, Permit};

use super::{Cut, Done, NOT_OURS, Worker, ending, inside, jobs::ImagesOf};
use crate::work::{Found, Work};

impl Worker<'_> {
    /// Nothing of it is done without a permit.
    pub async fn run_making(self, work: &Work, permit: Option<&Permit>) -> Ending {
        let Some(_) = permit else { return ending(Err(NOT_OURS)) };
        ending(match work {
            Work::MakeImage { path, megabytes } => apart(|| self.make_image(path.as_str(), *megabytes)).await,
            Work::Restore { id } => apart(|| self.restore(*id)).await,
            Work::Pack { from, to } => match self.images_of(from, to).await {
                Ok(images) => images.blame(apart(|| self.pack(images, from.as_str(), to.as_str())).await),
                Err(cut) => Err(cut),
            },
            _ => Err(NOT_OURS),
        })
    }

    async fn pack(&self, images: ImagesOf<'_>, from: &str, to: &str) -> Done {
        // The head of each thing and what fills its last block, at most.
        const MORE: u64 = 1024;
        let (from, to) = (inside(images.from, from), inside(images.to, to));
        let (from, to) = (from.as_str(), to.as_str());
        let (on, there) = self.open_both(images).await?;
        let prepare = async || {
            there.refuse_taken(&mut there.files(), to, &[]).await?;
            let all = on.measure(&mut on.files(), from, &[]).await?;
            let heads = (u64::from(all.files) + u64::from(all.folders) + 2) * MORE;
            there.check_room(all.bytes.saturating_add(heads)).await?;
            Ok::<_, Cut>(all)
        };
        let prepared = apart(prepare).await;
        let closed = self.close(images.any()).await;
        let all = prepared?;
        closed?;
        let pack = async |between: Between<'_, '_>, watch: Watch<'_>| trash::pack(between, from, to, watch).await;
        apart(|| self.through(images, all.bytes, pack)).await?;
        self.tell.fact(Found::Count(all.files)).await;
        self.now_in(images.to, to, false).await;
        Ok(())
    }

    async fn restore(&self, id: u32) -> Done {
        let trash::Back { path, is_folder, favorite } = trash::restore(&mut self.outside().files(), id).await?;
        self.tell.fact(Found::Now { path, is_folder, favorite }).await;
        Ok(())
    }
}
