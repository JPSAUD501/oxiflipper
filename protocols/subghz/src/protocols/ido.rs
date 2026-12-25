// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Level;

use super::Kind;
use super::pairs::{Ears, End, Paired, Shape, Window};
use crate::{Code, Fact, Protocol, Secret};

/// The rolling code of iDo. Upstream has no way to make the next one.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ido;

const SHORT: u32 = 450;
const LONG: u32 = 1450;
const TOLERANCE: u32 = 150;

impl Paired for Ido {
    const PROTOCOL: Protocol = Protocol::Ido;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::High,
        head: &[Window::near(SHORT * 10, TOLERANCE * 5), Window::near(SHORT * 10, TOLERANCE * 5)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 3)],
        one: [Window::near(SHORT, TOLERANCE * 3), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 5 + TOLERANCE)),
    };
}

impl Kind for Ido {
    type Listener = Ears<Self>;
    type Frame = ();

    fn fits(bits: u16) -> bool {
        bits == 48
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let number = code.reversed();
        let fixed = number as u32 & 0xFF_FFFF;
        tell(Fact::Fixed(fixed));
        tell(Fact::Hopping((number >> 24) as u32 & 0xFF_FFFF));
        tell(Fact::Serial((fixed & 0xF_FFFF).into()));
        tell(Fact::Button((fixed >> 20) as u8, None));
    }
}
