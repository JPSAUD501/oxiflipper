// SPDX-License-Identifier: GPL-3.0-only

use core::{alloc::Layout, pin::pin};

use embassy_futures::select::{Either, select};
use oxiflipper_app::Tell;
use oxiflipper_archive::WINDOW;
use oxiflipper_area_files::{Found, Held, Work, Worker};
use oxiflipper_ports::{Card, ImageSlot, Images, Sheet, Stop, serve_image};
use oxiflipper_storage::sd;
use oxiflipper_ui::{Ending, Permit, oxi::ProblemCode};

use crate::{
    arena::Arena,
    card::{Keeper, Socket},
    placed::Placed,
    ports::{clock::Ticking, files::turn},
};

/// Does one work of the area, until it is done, or until `stop` says so. The card and the arena have nothing of it when
/// this is over, also when it is dropped halfway.
///
/// `part` is the one of the ticket, and each does its own works and refuses any other. `permit` is the one of the order,
/// `held` is the room of its area, and `stop` and `tell` are of the job. `card` is the desk of the one who asked, and
/// a disk image has the card itself for each of its calls, from `keeper`.
#[expect(clippy::too_many_arguments, reason = "each is lent by somebody else")]
pub async fn work(
    part: u8,
    work: &Work,
    permit: Option<&Permit>,
    card: &dyn Card,
    keeper: &'static Keeper,
    arena: &Arena,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    // Without a gap for something, the person has too much open. It is asked for before anything else, and in this order,
    // because the window is the larger one.
    let mut window = None;
    if part == 3 {
        window = arena.block(Layout::new::<[u8; WINDOW]>());
        if window.is_none() {
            return Ending::Failed(ProblemCode::Busy);
        }
    }
    let sheet = Sheet::new();
    let slot = ImageSlot::new();
    let disk = if work.may_open_image(held) { Placed::new(arena, || open(&slot, &sheet, keeper)) } else { None };
    let images = disk.is_some().then_some(&slot as &dyn Images);
    let worker = Worker { card, images, clock: &Ticking, stop, tell };
    let works = async {
        match (part, window.as_mut().and_then(|window| window.bytes().as_mut_array())) {
            (0, _) => pin!(worker.look(work, held)).await,
            (1, _) => pin!(worker.run_errand(work, held, permit)).await,
            (2, _) => pin!(worker.run_job(work, permit)).await,
            (3, Some(window)) => pin!(worker.run_unpacking(work, permit, window)).await,
            _ => Ending::Failed(ProblemCode::Refused),
        }
    };
    let Some(disk) = disk else { return works.await };
    match select(works, disk).await {
        Either::First(ending) => ending,
        // It answers for as long as somebody can ask.
        Either::Second(()) => Ending::Stopped,
    }
}

/// Answers what is asked of the disk image in the slot, with the code that is there for the card.
async fn open<'s>(slot: &ImageSlot<'s>, sheet: &'s Sheet, keeper: &'static Keeper) {
    serve_image::<sd::Card<Socket>, _, _>(slot, async || turn(keeper).await, sheet, &Ticking).await
}
