// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_header::{Line, Parity, Stop, Wrong};
use oxiflipper_ports::{self as ports, Broken, HeardByte, SerialEar, SerialLine, StopBits, Taken, Uart};

use crate::header::{
    owner::Ask,
    serial::{Came, Seat, Which},
};

/// One of the serial ports, for a job. It works beside any radio. When somebody takes the port away the line is quiet for the
/// job, until it is free again.
#[derive(Default)]
pub struct Ear {
    seat: Option<Seat>,
}

impl SerialEar for Ear {
    fn begin(&mut self, line: &SerialLine, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        let port = which(line.uart);
        let wish = Ask::new(NAME, port.parts()).taking_over(takes_over).lend()?;
        let seat = self.seat.insert(Seat::new(wish, port, format(line), NAME));
        // So that it hears from here on when the port is free, and not from the first time that somebody asks.
        seat.own(None);
        Ok(())
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<HeardByte> {
        let Some(own) = self.seat.as_mut().and_then(|seat| seat.own(Some(cx.waker()))) else { return Poll::Pending };
        own.poll_hear(cx, into).map(|came| match came {
            Came::Bytes(count) => HeardByte::Bytes(count),
            Came::Late(_) | Came::Wrong(Wrong::Missed) => HeardByte::Broken(Broken::Missed),
            Came::Wrong(Wrong::Parity) => HeardByte::Broken(Broken::Parity),
            Came::Wrong(Wrong::Frame) => HeardByte::Broken(Broken::Frame),
            Came::Wrong(Wrong::Noise) => HeardByte::Broken(Broken::Noise),
            Came::Quiet => HeardByte::Broken(Broken::Quiet),
        })
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        let Some(own) = self.seat.as_mut().and_then(|seat| seat.own(Some(cx.waker()))) else { return Poll::Pending };
        own.poll_say(cx, bytes)
    }

    fn rest(&mut self) {
        self.seat = None;
    }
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
