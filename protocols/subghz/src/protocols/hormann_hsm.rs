// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::sender::Find;
use crate::{Code, Fact, Protocol, Refused, Secret};

/// The garage remotes of Hörmann that always send the same.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct HormannHsm;

const BITS: u16 = 44;
const SHORT: u32 = 500;
const LONG: u32 = 1000;
const TOLERANCE: u32 = 200;
/// Every remote starts and ends with these.
const FIXED: u64 = 0xFF0_0000_0003;
/// How often the code comes before the last high pulse, as upstream has it.
const ROUNDS: u32 = 20;
const SENT: Sent = Sent {
    head: &[Pulse::high(SHORT * 24), Pulse::low(SHORT)],
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    ..Sent::ONCE
};

impl Paired for HormannHsm {
    const PROTOCOL: Protocol = Protocol::HormannHsm;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::High,
        head: &[Window::near(SHORT * 24, TOLERANCE * 24), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 5)),
    };

    fn code(bits: Bits) -> Option<Code> {
        let is_whole = u16::from(bits.count()) == BITS && bits.number() & FIXED == FIXED;
        is_whole.then(|| Code::heard(Protocol::HormannHsm, BITS, bits.number()))
    }
}

impl Kind for HormannHsm {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        tell(Fact::Button((code.key() >> 8) as u8 & 0xF, None));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let round = SENT.head.len() as u32 + u32::from(BITS) * 2;
        if at < ROUNDS * round {
            SENT.pulse(code, at % round)
        } else {
            Find(at - ROUNDS * round).pulses(&SENT.head[..1])
        }
    }
}
