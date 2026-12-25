// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Code, Protocol, Refused, Secret};

/// The remotes P-11B and 3BK, also sold as E.C.A. Upstream does not say what their bits mean.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Elplast;

const SHORT: u32 = 230;
const LONG: u32 = 1550;
const TOLERANCE: u32 = 160;
const GAP: Window = Window::near(LONG * 8, TOLERANCE * 13);
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(LONG * 8)),
    ..Sent::ONCE
};

impl Paired for Elplast {
    const PROTOCOL: Protocol = Protocol::Elplast;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for Elplast {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 18
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
