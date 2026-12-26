// SPDX-License-Identifier: GPL-3.0-only

//! I2C on the header. Embassy's driver of it is made of futures, and a port is none, so the port has one inside that does
//! one talk after the other, and polls it.

use core::{
    cell::Cell,
    future::{Future, poll_fn},
    pin::Pin,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use embassy_stm32::i2c::Error;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, rwlock::RwLock};
use embassy_time::{Duration, Timer};
use oxiflipper_ports::{NoAnswer, Taken, Wires};

use crate::header::{
    owner::{Ask, Loan, Parts, Wish},
    serial::{AWAY, Which},
    wires::{Chips, NoBus},
};

/// The bus with its pins, which are those of the low-power serial port.
const PARTS: Parts = Which::Lpuart.parts().without(Parts::LPUART).and(Parts::I2C);
/// For whoever wants the pins meanwhile.
const NAME: &str = "I2C";

const HERTZ: u32 = 100_000;
/// For one talk. The longest one takes 47 ms when no chip holds the clock.
const PATIENCE: Duration = Duration::from_millis(100);
/// The most that goes each way in one talk: a page of the largest memories, with its address of two bytes.
const MOST: usize = 258;

/// What the port and its work pass to each other.
pub struct Desk {
    stage: Cell<Stage>,
    given: RwLock<NoopRawMutex, Given>,
    read: Mutex<NoopRawMutex, [u8; MOST]>,
}

#[derive(Clone, Copy)]
enum Stage {
    Free,
    Asked,
    /// It is on the wires.
    Going,
    Done(Result<(), NoAnswer>),
}

struct Given {
    address: u8,
    bytes: [u8; MOST],
    gives: usize,
    reads: usize,
}

impl Given {
    fn is(&self, address: u8, gives: &[u8], reads: usize) -> bool {
        self.address == address && self.bytes[..self.gives] == *gives && self.reads == reads
    }
}

impl Desk {
    pub const fn new() -> Self {
        let given = Given { address: 0, bytes: [0; MOST], gives: 0, reads: 0 };
        Self { stage: Cell::new(Stage::Free), given: RwLock::new(given), read: Mutex::new([0; MOST]) }
    }
}

/// The two wires, for a job. When somebody takes them away, what is on them has no answer, and what comes next waits until
/// they are free again.
pub struct TwoWires<'r, 'd, W> {
    desk: &'d Desk,
    work: Pin<&'r mut Option<W>>,
    begin: fn(Wish, &'d Desk) -> W,
}

impl<'r, 'd, W: Future<Output = ()>> TwoWires<'r, 'd, W> {
    /// `begin` is [`work`], whose type has no name to write here, and `room` is where it lives.
    pub const fn new(desk: &'d Desk, room: Pin<&'r mut Option<W>>, begin: fn(Wish, &'d Desk) -> W) -> Self {
        Self { desk, work: room, begin }
    }
}

impl<W: Future<Output = ()>> Wires for TwoWires<'_, '_, W> {
    fn take(&mut self, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        let wish = Ask::new(NAME, PARTS).taking_over(takes_over).lend()?;
        self.work.set(Some((self.begin)(wish, self.desk)));
        Ok(())
    }

    fn poll_talk(
        &mut self,
        cx: &mut Context<'_>,
        address: u8,
        gives: &[u8],
        into: &mut [u8],
    ) -> Poll<Result<(), NoAnswer>> {
        if gives.len() > MOST || into.len() > MOST {
            defmt::error!("too much for one talk over I2C");
            return Poll::Ready(Err(NoAnswer::Nobody));
        }
        loop {
            match self.desk.stage.get() {
                Stage::Asked | Stage::Going => {
                    let Some(work) = self.work.as_mut().as_pin_mut() else {
                        return Poll::Ready(Err(NoAnswer::Nobody));
                    };
                    _ = work.poll(cx);
                    if !matches!(self.desk.stage.get(), Stage::Done(_)) {
                        return Poll::Pending;
                    }
                }
                Stage::Done(answer)
                    if self.desk.given.try_read().is_ok_and(|given| given.is(address, gives, into.len())) =>
                {
                    self.desk.stage.set(Stage::Free);
                    if let Ok(read) = self.desk.read.try_lock() {
                        into.copy_from_slice(&read[..into.len()]);
                    }
                    return Poll::Ready(answer);
                }
                // An answer to something else is that of a talk that somebody dropped halfway. It ends before this one
                // begins.
                Stage::Free | Stage::Done(_) => {
                    let Ok(mut given) = self.desk.given.try_write() else { return Poll::Pending };
                    (given.address, given.gives, given.reads) = (address, gives.len(), into.len());
                    given.bytes[..gives.len()].copy_from_slice(gives);
                    self.desk.stage.set(Stage::Asked);
                }
            }
        }
    }

    fn rest(&mut self) {
        self.work.set(None);
        self.desk.stage.set(Stage::Free);
    }
}

/// Does what is on the desk, until it is dropped. That lets go of the wires in the middle of a byte too, and whoever takes
/// them next gives a chip that still waits for the rest of it the clocks that it needs.
pub async fn work(wish: Wish, desk: &Desk) {
    let mut next = Ok(wish);
    loop {
        if let Ok(wish) = next
            && let Ok(loan) = wish.await
        {
            select(loan.lost(), serve(&loan, desk)).await;
            if matches!(desk.stage.get(), Stage::Going) {
                desk.stage.set(Stage::Done(Err(NoAnswer::Nobody)));
            }
        }
        Timer::after(AWAY).await;
        next = Ask::again(NAME, PARTS);
    }
}

async fn serve(loan: &Loan, desk: &Desk) {
    let mut chips = None;
    loop {
        // Whoever puts something there polls this too, so nobody has to be woken.
        poll_fn(|_| if matches!(desk.stage.get(), Stage::Asked) { Poll::Ready(()) } else { Poll::Pending }).await;
        desk.stage.set(Stage::Going);
        let answer = {
            let (given, mut read) = (desk.given.read().await, desk.read.lock().await);
            talk(loan, &mut chips, &given, &mut read[..]).await
        };
        desk.stage.set(Stage::Done(answer));
    }
}

async fn talk<'h>(
    loan: &'h Loan,
    chips: &mut Option<Chips<'h>>,
    given: &Given,
    read: &mut [u8],
) -> Result<(), NoAnswer> {
    let open = match chips {
        Some(open) => open,
        None => chips.insert(connect(loan)?),
    };
    let (gives, read) = (&given.bytes[..given.gives], &mut read[..given.reads]);
    let done = match (gives, &mut *read) {
        (_, []) => open.bus.write(given.address, gives).await,
        ([], _) => open.bus.read(given.address, read).await,
        _ => open.bus.write_read(given.address, gives, read).await,
    };
    match done {
        Ok(()) => Ok(()),
        Err(Error::Nack) => Err(NoAnswer::Nobody),
        // Somebody held a wire for too long, or still does. Opening it again looks at both.
        Err(_) => {
            *chips = None;
            *chips = Some(connect(loan)?);
            Err(NoAnswer::Nobody)
        }
    }
}

fn connect(loan: &Loan) -> Result<Chips<'_>, NoAnswer> {
    Chips::new(loan, HERTZ, PATIENCE).map_err(|why| match why {
        NoBus::Low(_) => NoAnswer::LinesLow,
        NoBus::Refused(_) => NoAnswer::Nobody,
    })
}
