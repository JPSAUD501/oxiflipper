// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll, ready};

use embassy_stm32::gpio::Level;
use oxiflipper_header::{Line, Parity, Pin, Stop, Wrong};
use oxiflipper_ports::{self as ports, Broken, HeardByte, SerialEar, SerialLine, StopBits, Taken, Uart};

use crate::header::{
    owner::{self, Ask},
    serial::{Beside, Came, Own, Seat, Which},
};

/// One of the serial ports, for a job. It works beside any radio. When somebody takes the port away the job hears that once,
/// and then nothing until it is free again.
#[derive(Default)]
pub struct Ear {
    seat: Option<Seat>,
    /// The job had the port the last time that it asked.
    has: bool,
    inverts: bool,
}

impl Ear {
    /// The port, or once who took it away.
    fn own(&mut self, cx: &mut Context<'_>) -> Poll<Result<&mut Own, Taken>> {
        let Some(seat) = &mut self.seat else { return Poll::Pending };
        let parts = seat.parts();
        let own = seat.own(Some(cx.waker()));
        match (own, core::mem::take(&mut self.has)) {
            (Some(own), _) => {
                self.has = true;
                Poll::Ready(Ok(own))
            }
            (None, true) => {
                let by = owner::user(parts).unwrap_or_default();
                Poll::Ready(Err(Taken { by, is_cable: false }))
            }
            (None, false) => Poll::Pending,
        }
    }
}

impl SerialEar for Ear {
    fn begin(&mut self, line: &SerialLine, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        let port = which(line.uart);
        let beside = Beside {
            turns: line.sends_high.map(|sends_high| (TURNS, level(sends_high))),
            lines: line.lines.and_then(|[rts, dtr]| Some([wired(rts)?, wired(dtr)?])),
        };
        let wish = Ask::new(NAME, port.parts().and(beside.parts())).taking_over(takes_over).lend()?;
        self.inverts = line.inverts;
        let seat = self.seat.insert(Seat::new(wish, port, format(line), NAME).with(beside));
        // So that it hears from here on when the port is free, and not from the first time that somebody asks.
        self.has = seat.own(None).is_some();
        Ok(())
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<HeardByte> {
        let own = match ready!(self.own(cx)) {
            Ok(own) => own,
            Err(taken) => return Poll::Ready(HeardByte::Taken(taken)),
        };
        own.poll_hear(cx, into).map(|came| match came {
            Came::Bytes(count) => HeardByte::Bytes(count),
            Came::Late(count) => HeardByte::Broken(Broken::Missed(count)),
            Came::Wrong(Wrong::Missed) => HeardByte::Broken(Broken::Missed(1)),
            Came::Wrong(Wrong::Parity) => HeardByte::Broken(Broken::Parity),
            Came::Wrong(Wrong::Frame) => HeardByte::Broken(Broken::Frame),
            Came::Wrong(Wrong::Noise) => HeardByte::Broken(Broken::Noise),
            Came::Quiet => HeardByte::Broken(Broken::Quiet),
        })
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<Result<usize, Taken>> {
        let own = ready!(self.own(cx))?;
        own.poll_say(cx, bytes).map(Ok)
    }

    fn tell(&mut self, rts: bool, dtr: bool) {
        if let Some(seat) = &mut self.seat {
            seat.tell([rts, dtr].map(|is_raised| level(is_raised == self.inverts)));
        }
    }

    fn rest(&mut self) {
        (self.seat, self.has) = (None, false);
    }
}

/// It says who talks on RS-485. Pin 4, as in upstream.
const TURNS: Pin = Pin::A4;

const fn level(is_high: bool) -> Level {
    if is_high { Level::High } else { Level::Low }
}

/// Both know a pin by its place on the case.
fn wired(pin: ports::Pin) -> Option<Pin> {
    Pin::ALL.into_iter().find(|other| other.number() == pin.number())
}

/// For whoever wants the port meanwhile. It is what the case and every tool call it, in both languages.
const NAME: &str = "UART";

const fn which(uart: Uart) -> Which {
    match uart {
        Uart::First => Which::Usart,
        Uart::Second => Which::Lpuart,
    }
}

fn format(line: &SerialLine) -> Line {
    let ports::ByteFormat { bits, parity, stop } = line.format;
    let parity = match parity {
        ports::Parity::None => Parity::None,
        ports::Parity::Even => Parity::Even,
        ports::Parity::Odd => Parity::Odd,
    };
    let stop = match (stop, line.uart) {
        (StopBits::One, _) => Stop::One,
        (StopBits::Two, _) => Stop::Two,
        (StopBits::Half, Uart::First) => Stop::Half,
        (StopBits::OneAndHalf, Uart::First) => Stop::OneAndHalf,
        // This port has no half bits. A longer rest after a byte is right for whoever expects a shorter one, and of what
        // it hears it only looks at the first stop bit.
        (StopBits::Half, Uart::Second) => Stop::One,
        (StopBits::OneAndHalf, Uart::Second) => Stop::Two,
    };
    let speed = line.speed.clamp(*Line::SPEEDS.start(), *Line::SPEEDS.end());
    Line { speed, bits, parity, stop }
}
