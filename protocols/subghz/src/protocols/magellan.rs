// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Crc, Level, Pulse, bits};

use super::fixed::{Ears, End, Paired, Preamble, Sent, Shape, Window};
use super::{Bits, Kind};
use crate::sender::Find;
use crate::{Code, Device, Event, Fact, Protocol, Refused, Secret};

/// The sensors and remotes of Paradox Magellan alarms.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Magellan;

const BITS: u16 = 32;
const SHORT: u32 = 200;
const LONG: u32 = 400;
const TOLERANCE: u32 = 100;
const CHECK: Crc = Crc { width: 8, polynomial: 0x31, start: 0, is_reflected: false, flip: 0 };
const SENT: Sent = Sent {
    head: &[Pulse::high(SHORT), Pulse::low(LONG), Pulse::high(LONG * 3), Pulse::low(LONG)],
    zero: [Pulse::high(LONG), Pulse::low(SHORT)],
    one: [Pulse::high(SHORT), Pulse::low(LONG)],
    tail: &[Pulse::high(SHORT), Pulse::low(LONG * 100)],
    ..Sent::ONCE
};

impl Paired for Magellan {
    const PROTOCOL: Protocol = Protocol::Magellan;
    const SHAPE: &'static Shape = &Shape {
        // Eleven times two, and the high pulse before the first long one.
        preamble: Some(Preamble { pulse: Window::near(SHORT, TOLERANCE), least: 23 }),
        level: Level::Low,
        head: &[
            Window::near(LONG, TOLERANCE * 2),
            Window::near(SHORT * 6, TOLERANCE * 3),
            Window::near(LONG, TOLERANCE * 2),
        ],
        zero: [Window::near(LONG, TOLERANCE), Window::near(SHORT, TOLERANCE)],
        one: [Window::near(SHORT, TOLERANCE), Window::near(LONG, TOLERANCE)],
        end: End::Stop(Window::from(LONG * 3)),
    };

    fn code(bits: Bits) -> Option<Code> {
        let [data @ .., check] = (bits.number() as u32).to_be_bytes();
        let is_whole = u16::from(bits.count()) == BITS && CHECK.of(&data) == check.into();
        is_whole.then(|| Code::heard(Protocol::Magellan, BITS, bits.number()))
    }
}

impl Kind for Magellan {
    type Listener = Ears<Self>;
    type Frame = Code;

    fn fits(bits: u16) -> bool {
        bits == BITS
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let [_, what, high, low] = (bits::reversed(code.key() >> 8 & 0xFF_FFFF, 24) as u32).to_be_bytes();
        tell(Fact::PrintedSerial(u32::from(high) * 1000 + u32::from(low)));
        tell(Fact::Command(what.into()));
        let (sender, says) = (what >> 4, what & 0xF);
        let device = match sender {
            1 => Some(Device::Door),
            2 => Some(Device::Motion),
            3 => Some(Device::Smoke),
            4 | 5 => Some(Device::Remote(1)),
            6 => Some(Device::Remote(2)),
            _ => None,
        };
        device.into_iter().for_each(|device| tell(Fact::Device(device)));
        // A remote and a sensor say other things with the same numbers.
        let event = match (sender, says) {
            (5 | 6, _) => Event::Off,
            (_, 0x8) => Event::Reset,
            (_, 0x9) => Event::LowBattery,
            (_, 0xA) => Event::BatteryGood,
            (_, 0xB) => Event::Learn,
            (0..=3, 0) => Event::Sealed,
            (0..=3, 1) => Event::Alarm,
            (0..=3, 2) => Event::Tamper,
            (0..=3, 3) => Event::AlarmAndTamper,
            (_, 0) => Event::Arm,
            (_, button @ 1..=3) => Event::Button(button),
            _ => return,
        };
        tell(Fact::Event(event));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<Code, Refused> {
        Ok(*code)
    }

    fn pulse(code: &Code, at: u32) -> Option<Pulse> {
        let short = [Pulse::high(SHORT), Pulse::low(SHORT)];
        let mut find = Find(at);
        find.pulses(&[Pulse::high(SHORT * 4), Pulse::low(SHORT)])
            .or_else(|| find.times(12, &short))
            .or_else(|| SENT.find(code.key(), BITS.into(), &mut find))
    }
}
