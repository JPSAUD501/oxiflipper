// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::pairs::{Ears, End, Paired, Preamble, Sent, Shape, Window};
use crate::sender::Find;
use crate::{Code, Protocol, Refused, Secret};

/// A gate remote. Upstream does not say what its bits mean.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct NeroSketch;

const SHORT: u32 = 330;
const LONG: u32 = 660;
const TOLERANCE: u32 = 150;
const SENT: Sent = Sent {
    head: &[Pulse::high(SHORT * 4), Pulse::low(SHORT)],
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    tail: &[Pulse::high(SHORT * 3), Pulse::low(SHORT)],
    ..Sent::ONCE
};

impl Paired for NeroSketch {
    const PROTOCOL: Protocol = Protocol::NeroSketch;
    const SHAPE: &'static Shape = &Shape {
        preamble: Some(Preamble { pulse: Window::near(SHORT, TOLERANCE), least: 82 }),
        level: Level::High,
        head: &[Window::near(SHORT * 4, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 2 + TOLERANCE * 2)),
    };
}

impl Kind for NeroSketch {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 40
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.times(47, &[Pulse::high(SHORT), Pulse::low(SHORT)])
            .or_else(|| SENT.find(code.key(), code.bits().into(), &mut find))
    }
}
