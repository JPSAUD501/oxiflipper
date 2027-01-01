// SPDX-License-Identifier: GPL-3.0-only

//! As `src/jobs/diagnostics.rs`, with the code of the area on the card, and that of its drivers too. Nobody else has those,
//! so each of the files here is a piece for some of the works, and comes beside the part that has the work.

use core::{
    convert::Infallible,
    pin::Pin as Pinned,
    task::{Context, Poll},
};

use oxiflipper_app::Tell;
use oxiflipper_area_diagnostics::{Diagnostics, What, job::refuse};
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Errand, Lent, Line, Seen, Told};
use oxiflipper_ports::{
    Card, Stop, Stopped,
    bench::{Refused, Wave},
};
use oxiflipper_ui::{Ending, Permit, oxi::ProblemCode};

use crate::{
    header::owner::{self, Ask, Loan, Parts},
    people::World,
    piece::{Piece, piece},
    ports::{
        bench::{NAME, inside::Within, take},
        clock::Ticking,
        nothing::Nothing,
    },
    turns::{Rest, Turn, Turns},
    works::{Doing, Going, over},
};

#[path = "diagnostics/air.rs"]
mod air;
#[path = "diagnostics/own.rs"]
mod own;
#[path = "diagnostics/reach.rs"]
mod reach;

/// What is inside of the device: its memory, its log, its chips, its lamps and what makes noise.
struct Own;
piece!(Own, "bench-own.piece", owns "firmware/examples/whole/diagnostics/own.rs" "firmware/src/ports/bench/body.rs");

/// What goes out of it, but for Sub-GHz: the cable, Bluetooth, the coils and the infrared light.
struct Reach;
piece!(
    Reach,
    "bench-reach.piece",
    owns "firmware/examples/whole/diagnostics/reach.rs" "firmware/src/ports/bench/coil.rs"
        "firmware/src/ports/bench/bluetooth.rs"
);

/// Sub-GHz, inside and on top.
struct Air;
piece!(Air, "bench-air.piece", owns "firmware/examples/whole/diagnostics/air.rs" "firmware/src/ports/bench/air.rs");

macro_rules! pieces {
    ($($Piece:ident => $does:path;)*) => {
        // SAFETY: all that it takes of the device goes back when it ends, and that is before its code goes. What it tells
        // the screen is a copy.
        $(unsafe impl Piece for $Piece {
            type Job<'j> = (Doing<'j>, &'j dyn Card);
            type Done = Ending;

            async fn perform((doing, card): Self::Job<'_>) -> Ending {
                let (permit, stop, line) = (doing.errand.permit, doing.errand.stop, doing.errand.line);
                let Some(work) = doing.work::<Diagnostics>() else { return Ending::Failed(ProblemCode::Failed) };
                let inside = Within::new(doing.world.arena, doing.world.roles);
                let Doing { part, errand: Errand { work: seen, held, .. }, world } = doing;
                let test = Test { part, what: &work.what, seen, permit, world, inside: &inside, card, stop, line };
                test.ends($does(&test, held).await).await
            }
        })*
    };
}
pieces! {
    Own => own::run;
    Reach => reach::run;
    Air => air::run;
}

pub async fn work(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let Some(work) = doing.work::<Diagnostics>() else { return Ending::Failed(ProblemCode::Failed) };
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let job = (doing, card);
    let done = async {
        Ok(match work.what {
            What::Listen(Wave::Subghz { .. }) | What::Send(Wave::Subghz { .. }) => {
                sets.load::<Air>(stop).await?.perform(job).await
            }
            What::Cable
            | What::Usb(_)
            | What::Card { .. }
            | What::Hop { .. }
            | What::Signals
            | What::Bursts
            | What::Field(_)
            | What::Listen(_)
            | What::Send(_) => sets.load::<Reach>(stop).await?.perform(job).await,
            _ => sets.load::<Own>(stop).await?.perform(job).await,
        })
    };
    over(done.await)
}

/// Why it ended without being done.
enum End {
    /// The person did not wait for a part.
    Stopped,
    /// A part is not to be had, which nobody was told yet.
    Refused(Refused),
}

impl From<Refused> for End {
    fn from(why: Refused) -> Self {
        Self::Refused(why)
    }
}

impl From<Stopped> for End {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

struct Test<'t> {
    part: u8,
    what: &'t What,
    seen: Seen<'t>,
    permit: Option<&'t Permit>,
    world: &'static World,
    inside: &'t Within,
    card: &'t dyn Card,
    stop: &'t Stop,
    line: &'t dyn Line,
}

/// The job itself, and what goes on beside it or takes something away from it. There is one poll for whatever that is.
struct Goes<'j, 'b> {
    does: Going<'j>,
    beside: Option<Beside<'b>>,
}

type Beside<'b> = Pinned<&'b mut dyn Future<Output = End>>;

impl Future for Goes<'_, '_> {
    type Output = Result<Ending, End>;

    #[inline(never)]
    fn poll(mut self: Pinned<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Poll::Ready(ending) = Pinned::new(&mut self.does).poll(cx) {
            return Poll::Ready(Ok(ending));
        }
        match &mut self.beside {
            Some(beside) => beside.as_mut().poll(cx).map(Err),
            None => Poll::Pending,
        }
    }
}

/// What is never over by itself.
async fn endless(work: impl Future<Output = Infallible>) -> End {
    match work.await {}
}

impl Test<'_> {
    async fn ends(&self, done: Result<Ending, End>) -> Ending {
        match done {
            Ok(ending) => ending,
            Err(End::Stopped) => Ending::Stopped,
            Err(End::Refused(why)) => {
                let told = Told::<Diagnostics>::new(self.line);
                Ending::Failed(refuse(why, self.inside, &Tell::new(&told)).await)
            }
        }
    }

    #[inline(never)]
    fn go<'j, 'b>(&'j self, ports: Ports<'j>, held: Lent<'j>, beside: Option<Beside<'b>>) -> Goes<'j, 'b> {
        let Self { part, seen: work, permit, stop, line, world, .. } = *self;
        let does = Going(world.shelves.begin::<Diagnostics>(part, Errand { work, held, permit, stop, line }, ports));
        Goes { does, beside }
    }

    async fn take<T: Rest>(&self, turns: &'static Turns<T>) -> Result<Turn<'static, T>, End> {
        Ok(self.stop.race(|| take(turns)).await??)
    }

    async fn pins(&self, parts: Parts) -> Result<Loan, End> {
        let wish = Ask::new(NAME, parts).lend().map_err(|taken| Refused::Busy(taken.by))?;
        let loan = self.stop.race(|| wish).await?;
        Ok(loan.map_err(|_| Refused::Busy(owner::user(parts).unwrap_or_default()))?)
    }
}

/// Another job took these pins of the header.
async fn lost(pins: &Loan, parts: Parts) -> End {
    pins.lost().await;
    Refused::Busy(owner::user(parts).unwrap_or_default()).into()
}

/// One for each port that a work does not use.
struct Idle {
    body: Nothing,
    air: Nothing,
    coil: Nothing,
    cable: Nothing,
    reader: Nothing,
    ear: Nothing,
    pin: Nothing,
}

impl Default for Idle {
    fn default() -> Self {
        Self { body: Nothing, air: Nothing, coil: Nothing, cable: Nothing, reader: Nothing, ear: Nothing, pin: Nothing }
    }
}

impl Idle {
    #[inline(never)]
    fn ports<'p>(&'p mut self, test: &'p Test<'_>) -> Ports<'p> {
        Ports {
            clock: &Ticking,
            inside: test.inside,
            card: test.card,
            body: &mut self.body,
            air: &mut self.air,
            coil: &mut self.coil,
            cable: &mut self.cable,
            reader: &mut self.reader,
            ear: &mut self.ear,
            pin: &mut self.pin,
        }
    }
}
