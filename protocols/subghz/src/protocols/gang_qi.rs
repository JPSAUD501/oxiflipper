// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::Kind;
use super::fixed::{Ears, End, Paired, Sent, Shape, Window};
use crate::{Action, Code, Fact, Key, Protocol, Refused, Remote, Secret};

/// The remotes of GangQi alarms.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct GangQi;

const SHORT: u32 = 500;
const LONG: u32 = 1200;
const TOLERANCE: u32 = 200;
const GAP: Window = Window::near(LONG * 2, TOLERANCE * 5);
const SENT: Sent = Sent {
    head: &[Pulse::low(LONG * 2)],
    zero: [Pulse::high(SHORT), Pulse::low(LONG)],
    one: [Pulse::high(LONG), Pulse::low(SHORT)],
    last: Some(Pulse::low(2200)),
    rounds: 5,
    ..Sent::ONCE
};
/// What every remote has in front of the button. Its first two bits are also the last ones of what is shown as the
/// serial, so a remote keeps them whatever serial it is given.
const FIXED: u8 = 0xD0;

/// The remotes send the first sum. A receiver takes the second one too.
fn sums(serial: u64, button: u8) -> [u8; 2] {
    let [high, low] = ((serial >> 2) as u16).to_be_bytes();
    let sum = high.wrapping_add(low).wrapping_add(FIXED | button);
    [0xC8_u8.wrapping_sub(sum), sum.wrapping_add(2)]
}

impl Paired for GangQi {
    const PROTOCOL: Protocol = Protocol::GangQi;
    const SHAPE: &'static Shape = &Shape {
        preamble: None,
        level: Level::Low,
        head: &[GAP],
        zero: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        one: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        end: End::Second(GAP),
    };
}

impl Kind for GangQi {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == 34
    }

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(remote) = Self::remote(code, secret) else { return };
        tell(Fact::Serial(remote.serial));
        let sum = (code.key() >> 2) as u8;
        tell(Fact::Checksum(sum, Some(sums(remote.serial, remote.button).contains(&sum))));
        let action = match remote.button {
            0x1 => Some(Action::LeaveSettings),
            0x2 => Some(Action::SetVolume),
            0x4 => Some(Action::SetVibration),
            0x5 => Some(Action::Settings),
            0x6 => Some(Action::SetRingtone),
            0x7 => Some(Action::Ring),
            0xB => Some(Action::Alarm),
            0xD => Some(Action::Arm),
            0xE => Some(Action::Disarm),
            _ => None,
        };
        tell(Fact::Button(remote.button, action));
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let key = code.key();
        Some(Remote { serial: key >> 16 & 0xF_FFFF, button: (key >> 10) as u8 & 0xF, counter: None })
    }

    fn make(code: &Code, remote: &Remote, _secret: &Secret) -> Result<Code, Refused> {
        let button = remote.button & 0xF;
        let [sum, _] = sums(remote.serial, button);
        let key = (remote.serial & 0xF_FFFC) << 16 | code.key() & 0x3_C000;
        Ok(code.with_key(key | u64::from(button) << 10 | u64::from(sum) << 2))
    }

    fn button(button: u8, key: Key, _secret: &Secret) -> Option<u8> {
        let [up, down, left] = match button {
            0xD => [0xE, 0xB, 0x7],
            0xE => [0xD, 0xB, 0x7],
            0xB => [0xD, 0xE, 0x7],
            0x7 => [0xD, 0xE, 0xB],
            _ => return None,
        };
        match key {
            Key::Up => Some(up),
            Key::Down => Some(down),
            Key::Left => Some(left),
            Key::Ok | Key::Right => None,
        }
    }

    fn blank(bits: u16) -> Option<Code> {
        Code::new(Protocol::GangQi, bits, u64::from(FIXED) << 10)
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        SENT.pulse(code, at)
    }
}
