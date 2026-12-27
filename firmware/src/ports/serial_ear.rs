// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll, ready};

use embassy_stm32::gpio::Level;
use oxiflipper_bridge::chosen;
use oxiflipper_header::{Line, Pin, Wrong};
use oxiflipper_ports::{Broken, HeardByte, SerialEar, SerialLine, Taken, Uart};

use super::pins::wired;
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
            lines: line.lines.map(|pins| pins.map(wired)),
        };
        let wish = Ask::new(NAME, port.parts().and(beside.parts())).taking_over(takes_over).lend()?;
        self.inverts = line.inverts;
        let speed = line.speed.clamp(*Line::SPEEDS.start(), *Line::SPEEDS.end());
        let seat = self.seat.insert(Seat::new(wish, port, chosen(line.uart, speed, line.format), NAME).with(beside));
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
pub(super) const TURNS: Pin = Pin::A4;

pub(super) const fn level(is_high: bool) -> Level {
    if is_high { Level::High } else { Level::Low }
}

/// For whoever wants the port meanwhile. It is what the case and every tool call it, in both languages.
const NAME: &str = "UART";

pub(super) const fn which(uart: Uart) -> Which {
    match uart {
        Uart::First => Which::Usart,
        Uart::Second => Which::Lpuart,
    }
}
