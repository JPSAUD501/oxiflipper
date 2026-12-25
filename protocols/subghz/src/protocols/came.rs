// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::sender::Find;
use crate::{Code, Fact, Model, Protocol, Refused, Remote, Secret};

/// A gate remote that many others copied: 12 bits, later 24, and Airforce and Prastel with the same signal.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Came;

const SHORT: u32 = 320;
const LONG: u32 = 640;
const TOLERANCE: u32 = 150;
const AIRFORCE: u8 = 18;
const PRASTEL: [u8; 2] = [25, 42];
const SENT: Sent =
    Sent { zero: [Pulse::low(SHORT), Pulse::high(LONG)], one: [Pulse::low(LONG), Pulse::high(SHORT)], ..Sent::ONCE };

impl Paired for Came {
    const PROTOCOL: Protocol = Protocol::Came;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 56, TOLERANCE * 63), Window::near(SHORT, TOLERANCE)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::First(Window::from(SHORT * 4)),
    };

    fn code(bits: Bits) -> Option<Code> {
        let is_known = matches!(bits.count(), 12 | AIRFORCE | 24) || PRASTEL.contains(&bits.count());
        is_known.then(|| Code::heard(Protocol::Came, bits.count().into(), bits.number()))
    }
}

impl Kind for Came {
    type Listener = Ears<Self>;
    type Frame = Code;

    /// The other firmware also opens and sends files with counts that no remote has.
    fn fits(bits: u16) -> bool {
        matches!(bits, 1..=42)
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        match code.bits() as u8 {
            AIRFORCE => tell(Fact::Model(Model::Airforce)),
            bits if PRASTEL.contains(&bits) => tell(Fact::Model(Model::Prastel)),
            _ => {}
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        Some(Remote { serial: code.key() >> 4, button: code.key() as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let key = remote.serial << 4 | u64::from(remote.button & 0xF);
        Ok(code.with_key(key & u64::MAX >> (64 - u32::from(code.bits()))))
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Came, bits, 0)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        // Each kind of receiver wants another silence before a code. Upstream measured these.
        let silence = SHORT
            * match code.bits() {
                24 | 42 => 76,
                12 | 18 => 47,
                25 => 36,
                _ => 16,
            };
        let mut find = Find(at);
        find.pulses(&[Pulse::low(silence), Pulse::high(SHORT)])
            .or_else(|| SENT.find(code.key(), code.bits().into(), &mut find))
    }
}
