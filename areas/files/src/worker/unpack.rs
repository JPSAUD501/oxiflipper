// SPDX-License-Identifier: GPL-3.0-only

//! What takes a tar archive apart, packed or not. It is a part of its own, because a packed one needs a window of 32 KB
//! beside its code.

use core::pin::pin;

use oxiflipper_archive::WINDOW;
use oxiflipper_ports::{Path, apart};
use oxiflipper_trash::{self as trash, Between, Watch};
use oxiflipper_ui::{Ending, Permit};

use super::{Cut, Done, NOT_OURS, Worker, ending, inside, jobs::ImagesOf};
use crate::work::{Found, Work};

impl Worker<'_> {
    /// The work of the last part. The window is for one that [needs it](Work::needs_window), for as long as this takes.
    pub async fn run_unpacking(
        self,
        work: &Work,
        permit: Option<&Permit>,
        window: Option<&mut [u8; WINDOW]>,
    ) -> Ending {
        let (Work::Unpack { from, to }, Some(_)) = (work, permit) else { return ending(Err(NOT_OURS)) };
        let images = match self.images_of(from, to).await {
            Ok(images) => images,
            Err(cut) => return ending(Err(cut)),
        };
        ending(images.blame(pin!(self.unpack(images, from.as_str(), to.as_str(), window)).await))
    }

    async fn unpack(&self, images: ImagesOf<'_>, from: &str, to: &str, mut window: Option<&mut [u8; WINDOW]>) -> Done {
        let (from, to) = (inside(images.from, from), inside(images.to, to));
        let (from, to) = (from.as_str(), to.as_str());
        let (on, there) = self.open_both(images).await?;
        let prepare = async || {
            pin!(there.refuse_taken(&mut there.files(), to, &[])).await?;
            there.check_room(pin!(trash::unpacked_size(&mut on.files(), from)).await?).await?;
            Ok::<_, Cut>(on.files().stat(Path::named(from)?).await?.size)
        };
        let prepared = apart(prepare).await;
        let closed = self.close(images.any()).await;
        let size = prepared?;
        closed?;
        let mut count = 0;
        let unpack = async |between: Between<'_, '_>, watch: Watch<'_>| {
            let end;
            (end, count) = pin!(trash::unpack(between, from, to, window.as_deref_mut(), watch)).await?;
            Ok(end)
        };
        apart(|| self.through(images, size, unpack)).await?;
        self.tell.fact(Found::Count(count)).await;
        self.now_in(images.to, to, true).await;
        Ok(())
    }
}
