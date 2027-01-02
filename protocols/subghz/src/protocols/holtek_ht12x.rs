// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, bits};

use super::fixed::{Check, EarsForTwo, End, Paired, Repeated, Shape, Window};
use super::{Bits, Kind};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Pace, Protocol, Remote, Secret, Switches};

/// The chips HT12A and HT12E: eight switches and four buttons, as fast as a resistor says.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct HoltekHt12x;

const BITS: u16 = 12;
const SHORT: u32 = 320;
const LONG: u32 = 640;
const TOLERANCE: u32 = 200;

impl Paired for HoltekHt12x {
    const PROTOCOL: Protocol = Protocol::HoltekHt12x;
    const GOES_ON: bool = true;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 28, TOLERANCE * 20), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(LONG, TOLERANCE * 2), Window::near(SHORT, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 2)],
        end: End::First(Window::from(SHORT * 10 + TOLERANCE)),
    };

    /// In what upstream recorded, both pulses of a 1 are equally long. The shape has the two bits the other way around,
    /// because such a pair counts as its 0.
    const CHECK: Option<Check> = Some(check);
}

impl Repeated for HoltekHt12x {
    fn timed(length: u32, _silence: u32) -> Extra {
        Extra::Pace(Pace { pulse: length / (u32::from(BITS) * 3 + 1), guard: None })
    }
}

fn check(bits: Bits) -> Option<(u8, u64)> {
    let is_whole = u16::from(bits.count()) == BITS;
    is_whole.then_some((BITS as u8, !bits.number() & 0xFFF))
}

impl Kind for HoltekHt12x {
    type Listener = EarsForTwo<Self>;

    /// A button that is down and a switch that is on are a 0.
    fn facts(code: &Code, _secret: &Secret, _remote: Option<&Remote>, tell: &mut dyn FnMut(Fact)) {
        let key = !code.key();
        tell(Fact::Buttons(bits::reversed(key & 0xF, 4) as u8));
        tell(Fact::Switches(Switches::two(8, bits::reversed(key >> 4 & 0xFF, 8) as u16)));
        if let Extra::Pace(pace) = code.extra() {
            tell(Fact::Pulse(pace.pulse));
        }
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let Extra::Pace(Pace { pulse: short, .. }) = *code.extra() else { return None };
        let long = short.saturating_mul(2);
        let mut find = Find(at);
        find.pulses(&[Pulse::low(short.saturating_mul(36)), Pulse::high(short)]).or_else(|| {
            let zero = [Pulse::low(short), Pulse::high(long)];
            find.pairs(code.key(), BITS.into(), zero, [Pulse::low(long), Pulse::high(short)])
        })
    }
}
