// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::{Alert, Code, Device, Fact, Protocol, Refused, Secret, State};

/// The wireless doorbells of Honeywell, and the motion sensors that ring the same chime.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Honeywell;

const BITS: u16 = 48;
const SHORT: u32 = 160;
const LONG: u32 = 320;
const TOLERANCE: u32 = 60;
const SENT: Sent = Sent {
    head: &[Pulse::low(SHORT * 3)],
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::high(SHORT * 3)],
    ..Sent::ONCE
};

impl Paired for Honeywell {
    const PROTOCOL: Protocol = Protocol::Honeywell;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 3, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::near(SHORT * 3, TOLERANCE)),
    };

    /// The last bit makes the number of ones even.
    fn code(bits: Bits) -> Option<Code> {
        let is_whole = u16::from(bits.count()) == BITS && bits.number().count_ones().is_multiple_of(2);
        is_whole.then(|| Code::heard(Protocol::Honeywell, BITS, bits.number()))
    }
}

impl Kind for Honeywell {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Serial(key >> 28 & 0xF_FFFF));
        match key >> 20 & 3 {
            1 => tell(Fact::Device(Device::Motion)),
            2 => tell(Fact::Device(Device::Doorbell)),
            _ => {}
        }
        tell(Fact::Alert(match key >> 16 & 3 {
            0 => Alert::Normal,
            1 | 2 => Alert::High,
            _ => Alert::Full,
        }));
        let is_set = |bit: u32| key >> bit & 1 == 1;
        tell(Fact::State(State::SecretKnock, is_set(4)));
        tell(Fact::State(State::Relayed, is_set(3)));
        tell(Fact::State(State::LowBattery, is_set(1)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
