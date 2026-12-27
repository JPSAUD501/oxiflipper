// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_header::{Line, Parity, Stop};
use oxiflipper_ports::{self as ports, Bridge, ByteFormat, Uart};
use oxiflipper_usb::{LineCoding, ParityType, StopBits};

/// How the pins talk: as the person chose, and else as the computer asks. None when it asks for a parity that is always
/// the same, which the chip does not have, or for 0 baud, which is how a program hangs up a modem.
pub(crate) fn line(how: &Bridge, asked: LineCoding) -> Option<Line> {
    let speed = how.speed.unwrap_or(asked.data_rate());
    if speed == 0 {
        return None;
    }
    match how.format {
        Some(format) => Some(chosen(how.uart, speed, format)),
        None => {
            let (bits, parity, stop) = wanted(asked)?;
            Some(Line { speed, bits, parity, stop: rest(how.uart, stop) })
        }
    }
}

/// How this port says bytes of this format.
pub const fn chosen(uart: Uart, speed: u32, ByteFormat { bits, parity, stop }: ByteFormat) -> Line {
    let parity = match parity {
        ports::Parity::None => Parity::None,
        ports::Parity::Even => Parity::Even,
        ports::Parity::Odd => Parity::Odd,
    };
    let stop = match stop {
        ports::StopBits::Half => Stop::Half,
        ports::StopBits::One => Stop::One,
        ports::StopBits::OneAndHalf => Stop::OneAndHalf,
        ports::StopBits::Two => Stop::Two,
    };
    Line { speed, bits, parity, stop: rest(uart, stop) }
}

/// The second port has no half bits. A longer rest after a byte is right for whoever expects a shorter one, and of what it
/// hears it only looks at the first stop bit.
const fn rest(uart: Uart, stop: Stop) -> Stop {
    match (uart, stop) {
        (Uart::Second, Stop::Half) => Stop::One,
        (Uart::Second, Stop::OneAndHalf) => Stop::Two,
        _ => stop,
    }
}

fn wanted(coding: LineCoding) -> Option<(u8, Parity, Stop)> {
    let parity = match coding.parity_type() {
        ParityType::None => Parity::None,
        ParityType::Even => Parity::Even,
        ParityType::Odd => Parity::Odd,
        ParityType::Mark | ParityType::Space => return None,
    };
    let stop = match coding.stop_bits() {
        StopBits::One => Stop::One,
        StopBits::OnePointFive => Stop::OneAndHalf,
        StopBits::Two => Stop::Two,
    };
    Some((coding.data_bits(), parity, stop))
}
