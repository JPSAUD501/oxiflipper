// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Level;

use super::fixed::{Ears, End, Paired, Shape, Window};
use super::{Bits, Kind};
use crate::{Action, Channel, Code, Fact, Protocol, Secret};

/// The remotes of the X10 system for lamps and sockets.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct X10;

const BITS: u16 = 32;
const SHORT: u32 = 600;
const LONG: u32 = 1800;
const TOLERANCE: u32 = 100;
/// The letter of each house, by its number in the code.
const HOUSES: [u8; 16] = *b"MNOPCDABEFGHKLIJ";

impl Paired for X10 {
    const PROTOCOL: Protocol = Protocol::X10;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::High,
        head: &[Window::near(SHORT * 16, TOLERANCE * 7), Window::near(SHORT * 8, TOLERANCE * 5)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE * 2)],
        end: End::Stop(Window::from(LONG + TOLERANCE * 2)),
    };

    /// Every second byte is the one before it with all bits turned around.
    fn code(bits: Bits) -> Option<Code> {
        let [first, second, third, fourth] = (bits.number() as u32).to_be_bytes();
        let is_whole = u16::from(bits.count()) == BITS && second == !first && fourth == !third;
        is_whole.then(|| Code::heard(Protocol::X10, BITS, bits.number()))
    }
}

impl Kind for X10 {
    type Listener = Ears<Self>;
    type Frame = ();

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let [house, _, what, _] = (code.key() as u32).to_be_bytes();
        tell(Fact::Channel(Channel::Letter(HOUSES[usize::from(house >> 4)] - b'A')));
        // The two that make a lamp darker and brighter are for the lamp that was switched last.
        let button = |button, action| Fact::Button(button, Some(action));
        tell(match what & 0xF8 | house & 0x07 {
            0x98 => button(0, Action::Dim),
            0x88 => button(0, Action::Bright),
            what => {
                let number = what >> 4 & 1 | what >> 2 & 2 | what >> 4 & 4 | what << 1 & 8;
                button(number + 1, if what & 0x20 == 0 { Action::On } else { Action::Off })
            }
        });
    }
}
