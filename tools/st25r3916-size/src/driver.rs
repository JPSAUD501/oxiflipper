// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::hint::black_box;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
use oxiflipper_nfc::Cycles;
use oxiflipper_st25r3916::{Line, Load, Moment, Radio, Wires};

/// Every door of the board, with nothing behind it.
struct Empty;

impl ErrorType for Empty {
    type Error = Infallible;
}

impl SpiDevice for Empty {
    #[inline(never)]
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        black_box(operations);
        Ok(())
    }
}

impl Line for Empty {
    type Rise = Moment;

    #[inline(never)]
    fn now(&self) -> Moment {
        black_box(Moment(0))
    }

    async fn rise(&mut self, until: Moment) -> Option<Moment> {
        come_back(Some(until)).await
    }

    #[inline(never)]
    fn moment(&self, rise: Moment) -> Moment {
        black_box(rise)
    }

    async fn wait(&mut self, until: Moment) {
        come_back(Some(until)).await;
    }
}

impl Wires for Empty {
    const LEAD: Cycles = Cycles(300);

    fn open(&mut self) {}

    fn close(&mut self) {}

    async fn pause(&mut self, until: Moment) -> Option<Moment> {
        come_back(Some(until)).await
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        black_box((at, load.half_length(), load.pulse()));
        let mut halves = 0;
        while let Some(is_loud) = load.half(halves) {
            black_box(is_loud);
            halves += 1;
        }
        come_back(None).await;
    }
}

async fn come_back(until: Option<Moment>) -> Option<Moment> {
    core::future::poll_fn(|_| if black_box(false) { Poll::Ready(black_box(until)) } else { Poll::Pending }).await
}

#[inline(never)]
fn poll<T>(future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(done) => return Some(done),
            Poll::Pending if black_box(false) => return None,
            Poll::Pending => {}
        }
    }
}

/// How much memory a future needs, where only the linker's output says it.
macro_rules! tell_size {
    ($name:ident, $future:expr) => {{
        #[unsafe(no_mangle)]
        #[inline(never)]
        extern "C" fn $name(size: usize) -> usize {
            black_box(size)
        }
        let future = $future;
        $name(size_of_val(&future));
        poll(future)
    }};
}

pub fn call_all() {
    let mut radio = Radio::new(Empty, Empty);
    let Some(Ok(())) = tell_size!(size_of_start, radio.start()) else { return };
    #[unsafe(no_mangle)]
    #[inline(never)]
    extern "C" fn size_of_radio(size: usize) -> usize {
        black_box(size)
    }
    size_of_radio(size_of_val(&radio));

    #[cfg(feature = "watch")]
    {
        let Some(Ok(mut watching)) = poll(radio.watch()) else { return };
        black_box(tell_size!(size_of_watch, watching.change()));
    }
    #[cfg(feature = "reader")]
    {
        let mut reading = radio.reading();
        let mut reader = Nobody;
        black_box(tell_size!(size_of_reader, reading.talk(&mut reader)));
    }
    #[cfg(feature = "card")]
    {
        use oxiflipper_nfc::a::{Identity, Uid};
        use oxiflipper_st25r3916::Guise;
        let guise = black_box(Guise::A(Identity { uid: Uid::Four([0; 4]), atqa: [0; 2], sak: 0 }));
        let (mut card, mut wires) = (Nobody, Empty);
        black_box(tell_size!(size_of_card, radio.emulate(&guise, &mut card, &mut wires)));
    }
    black_box(&mut radio);
}

#[cfg(any(feature = "reader", feature = "card"))]
struct Nobody;

#[cfg(feature = "reader")]
impl oxiflipper_nfc::Reader for Nobody {
    #[inline(never)]
    fn next(&mut self) -> oxiflipper_nfc::Step<'_> {
        black_box(oxiflipper_nfc::Step::Over)
    }

    #[inline(never)]
    fn heard(&mut self, heard: oxiflipper_nfc::Heard<'_>) {
        black_box(heard);
    }
}

#[cfg(feature = "card")]
impl oxiflipper_nfc::Card for Nobody {
    #[inline(never)]
    fn heard(&mut self, frame: &oxiflipper_nfc::Frame) -> oxiflipper_nfc::Reply<'_> {
        black_box(frame);
        black_box(oxiflipper_nfc::Reply::Silence)
    }

    fn chosen(&mut self) {}

    fn field_lost(&mut self) {}
}
