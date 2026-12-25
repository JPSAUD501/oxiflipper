// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{Ears, End, Paired, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::sender::Find;
use crate::{Action, Code, Fact, Key, Protocol, Refused, Remote, Secret};

/// An alarm for doors and bicycles.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Hollarm;

/// As files count them. Two of them say nothing: the first is always 0, and the last is only a high pulse.
const BITS: u16 = 42;
const SHORT: u32 = 200;
const LONG: u32 = 1000;
const TOLERANCE: u32 = 200;
const SENT: Sent = Sent {
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(SHORT), Pulse::low(SHORT * 8)],
    last: Some(Pulse::low(SHORT * 12)),
    ..Sent::ONCE
};

fn sum(key: u64) -> u8 {
    ((key >> 8) as u32).to_be_bytes().into_iter().fold(0, u8::wrapping_add)
}

impl Paired for Hollarm {
    const PROTOCOL: Protocol = Protocol::Hollarm;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[Window::near(SHORT * 12, TOLERANCE * 2)],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(SHORT * 8, TOLERANCE)],
        end: End::Stop(Window::near(SHORT * 12, TOLERANCE)),
    };

    fn code(bits: Bits) -> Option<Code> {
        let key = bits.number() >> 1;
        let is_whole = u16::from(bits.count()) == BITS - 1 && sum(key) == key as u8;
        is_whole.then(|| Code::heard(Protocol::Hollarm, BITS, key))
    }
}

impl Kind for Hollarm {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(remote) = Self::remote(code, secret) else { return };
        tell(Fact::Serial(remote.serial));
        let key = code.key();
        tell(Fact::Checksum(key as u8, Some(sum(key) == key as u8)));
        let action = match remote.button {
            0x1 => Some(Action::Disarm),
            0x2 => Some(Action::Arm),
            0x4 => Some(Action::RingOrAlarm),
            0x8 => Some(Action::Ring),
            0x9 => Some(Action::Settings),
            0xA => Some(Action::LeaveSettings),
            0xB => Some(Action::SetVibration),
            0xD => Some(Action::SetVolume),
            _ => None,
        };
        tell(Fact::Button(remote.button, action));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let key = code.key();
        Some(Remote { serial: key >> 16 & 0xFF_FFFF, button: (key >> 8) as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let key = (remote.serial & 0xFF_FFFF) << 16 | code.key() & 0xF000 | u64::from(remote.button & 0xF) << 8;
        Ok(code.with_key(key | u64::from(sum(key))))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        super::roger::button(button, key)
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::Hollarm, bits, 0x2000)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.find(code.key() << 2, BITS.into(), &mut Find(at))
    }
}
