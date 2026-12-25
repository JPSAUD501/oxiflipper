// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use crate::sender::Find;
use crate::{Action, Channel, Code, Fact, Protocol, Refused, Secret};

/// A motor for blinds, with a remote for one of them or for several.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Dooya;

const SHORT: u32 = 366;
const LONG: u32 = 733;
const TOLERANCE: u32 = 120;
const START: [Pulse; 2] = [Pulse::high(SHORT * 13), Pulse::low(LONG * 2)];
const SENT: Sent =
    Sent { zero: [Pulse::high(SHORT), Pulse::low(LONG)], one: [Pulse::high(LONG), Pulse::low(SHORT)], ..Sent::ONCE };

impl Paired for Dooya {
    const PROTOCOL: Protocol = Protocol::Dooya;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[
            Window::near(LONG * 12, TOLERANCE * 20),
            Window::near(SHORT * 13, TOLERANCE * 5),
            Window::near(LONG * 2, TOLERANCE * 3),
        ],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 2)],
        one: [Window::near(LONG, TOLERANCE * 2), Window::near(SHORT, TOLERANCE)],
        end: End::Second(Window::from(LONG * 4)),
    };
}

impl Kind for Dooya {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 40
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Serial(key >> 16));
        let button = key as u8;
        let action = match button {
            0x11 => Some(Action::UpLong),
            0x1E => Some(Action::UpShort),
            0x33 => Some(Action::DownLong),
            0x3C => Some(Action::DownShort),
            0x55 => Some(Action::Stop),
            0x79 => Some(Action::UpDown),
            0x80 => Some(Action::UpStop),
            0x81 => Some(Action::DownStop),
            0xCC => Some(Action::Program),
            _ => None,
        };
        tell(Fact::Button(button, action));
        let channel = (key >> 8) as u8 & 0xF;
        let has_many = key >> 12 & 0xF != 0;
        tell(Fact::Channel(if has_many { Channel::Number(channel) } else { Channel::Single }));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let bits = u32::from(code.bits());
        // The silence takes in the last low pulse.
        if at == 2 + bits * 2 {
            return None;
        }
        let last = if code.key() & 1 == 1 { LONG } else { SHORT };
        let mut find = Find(at);
        find.pulses(&[Pulse::low(LONG * 12 + last)])
            .or_else(|| find.pulses(&START))
            .or_else(|| SENT.find(code.key(), bits, &mut find))
    }
}
