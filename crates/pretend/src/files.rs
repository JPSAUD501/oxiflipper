// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{RefCell, RefMut};

use embassy_futures::join::join;
use oxiflipper_ports::{Clock, Desk, ImageSlot, Sheet, serve, serve_image};
use oxiflipper_storage::{Blocks, Storage};

use crate::Pause;

/// Answers the desks of a card, and whoever wants the files of a disk image on it. On the device those are two tasks that
/// take turns with the card.
pub async fn serve_with_images<B: Blocks>(
    card: B,
    desks: &[&Desk],
    images: &ImageSlot<'static>,
    clock: &dyn Clock,
) -> ! {
    let storage = RefCell::new(Storage::new(card));
    let sheet = || -> &'static Sheet { Box::leak(Box::default()) };
    let answers = serve(async || turn(&storage).await, desks, sheet(), clock);
    join(answers, serve_image::<B, _, _>(images, async || Ok(turn(&storage).await), sheet(), clock)).await.0
}

async fn turn<T>(part: &RefCell<T>) -> RefMut<'_, T> {
    loop {
        if let Ok(part) = part.try_borrow_mut() {
            return part;
        }
        Pause::default().await;
    }
}
