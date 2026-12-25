// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Crc, Level, Manchester, OutOfStep, Pulse, Width, bits};

use super::{Kind, Listener};
use crate::sender::Find;
use crate::{Code, Extra, Fact, Protocol, Refused, Secret};

/// The BiSecur remotes of Hörmann. Their codes are encrypted, and nobody has a key for them, so a code can only be looked
/// at and said again.
#[derive(Debug)]
pub(crate) struct HormannBiSecur;

const BITS: u8 = 176;
const BYTES: usize = 22;
const SHORT: u32 = 208;
const LONG: u32 = 416;
const TOLERANCE: u32 = 104;
/// The low pulse that starts a code. The last pulse lasts this much longer.
const EDGE: u32 = 312;
const HEADER_END: u32 = LONG * 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ears {
    step: Step,
    halves: Manchester,
    count: u8,
    bytes: [u8; BYTES],
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Waiting,
    Header,
    /// With how many long pulses still have to come before the first bit.
    Start(u8),
    Reading,
}

impl Default for Ears {
    fn default() -> Self {
        Self { step: Step::Waiting, halves: Manchester::BETWEEN_BITS, count: 0, bytes: [0; BYTES] }
    }
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_short = pulse.is_near(SHORT, TOLERANCE);
        let is_long = pulse.is_near(LONG, TOLERANCE);
        let is_high = pulse.level() == Level::High;
        self.step = match self.step {
            Step::Header if is_short => Step::Header,
            Step::Header if is_high && pulse.is_near(HEADER_END, TOLERANCE) => Step::Start(4),
            Step::Start(1) if is_long => {
                *self = Self::default();
                Step::Reading
            }
            Step::Start(left) if is_long => Step::Start(left - 1),
            Step::Reading => match self.read(pulse.level(), pulse.length(), is_short, is_long) {
                Ok(code) => return code,
                Err(OutOfStep) => {
                    self.reset();
                    return self.hear(pulse);
                }
            },
            // Also after a code that broke off, so that it does not cost the one behind it.
            _ if !is_high && pulse.is_near(EDGE, TOLERANCE) => Step::Header,
            _ => Step::Waiting,
        };
        None
    }
}

impl Ears {
    fn read(&mut self, level: Level, length: u32, is_short: bool, is_long: bool) -> Result<Option<Code>, OutOfStep> {
        // The last half joins the silence, so it is the only one that may last for as long as it wants.
        if self.count == BITS && (is_short || length > SHORT) {
            let code = self.code();
            self.reset();
            return Ok(code);
        }
        let width = match (is_short, is_long) {
            (true, _) => Width::Half,
            (_, true) => Width::Whole,
            _ => return Err(OutOfStep),
        };
        if let Some(first) = self.halves.feed(level, width)? {
            if self.count == BITS {
                return Err(OutOfStep);
            }
            bits::write(&mut self.bytes, self.count.into(), 1, (first == Level::High).into());
            self.count += 1;
        }
        Ok(None)
    }

    fn code(&self) -> Option<Code> {
        let (first, rest) = self.bytes.split_first_chunk()?;
        let extra = Extra::Long(rest.try_into().ok()?);
        Some(Code::heard(Protocol::HormannBiSecur, BITS.into(), u64::from_be_bytes(*first)).with(extra))
    }
}

fn bytes(code: &Code) -> Option<[u8; BYTES]> {
    let Extra::Long(rest) = code.extra() else { return None };
    let mut bytes = [0; BYTES];
    let (start, end) = bytes.split_first_chunk_mut()?;
    *start = code.key().to_be_bytes();
    end.copy_from_slice(rest);
    Some(bytes)
}

/// Upstream found out how two kinds of codes are checked.
fn is_right(bytes: &[u8; BYTES]) -> Option<bool> {
    const CRC: Crc = Crc { width: 8, polynomial: 0x07, start: 0, is_reflected: false, flip: 0xAA };
    let [kind, .., said] = *bytes;
    let sum = match kind {
        0x50 => CRC.of(&bytes[1..BYTES - 1]),
        0x70 => Crc { start: 0xFF, is_reflected: true, flip: 0, ..CRC }.of(&bytes[..BYTES - 1]),
        _ => return None,
    };
    Some(sum == said.into())
}

impl Kind for HormannBiSecur {
    type Listener = Ears;
    type Frame = [u8; BYTES];

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let Some(bytes) = bytes(code) else { return };
        let [kind, a, b, c, d, .., sum] = bytes;
        tell(Fact::Kind(kind));
        tell(Fact::Serial(u32::from_be_bytes([a, b, c, d]).into()));
        tell(Fact::Checksum(sum, is_right(&bytes)));
    }

    fn frame(code: &Code, _secret: &Secret) -> Result<[u8; BYTES], Refused> {
        bytes(code).ok_or(Refused::CannotBeSent)
    }

    fn pulse(bytes: &[u8; BYTES], at: u32) -> Option<Pulse> {
        let mut find = Find(at);
        find.pulses(&[Pulse::low(EDGE), Pulse::high(SHORT)])
            .or_else(|| find.times(19, &[Pulse::low(SHORT), Pulse::high(SHORT)]))
            .or_else(|| find.pulses(&[Pulse::low(SHORT), Pulse::high(HEADER_END)]))
            .or_else(|| find.times(2, &[Pulse::low(LONG), Pulse::high(LONG)]))
            .or_else(|| {
                let (at, half) = (find.0 / 2, find.0 % 2);
                let byte = bytes.get(at as usize / 8)?;
                let is_one = byte << (at % 8) & 0x80 != 0;
                let length = if find.0 + 1 == u32::from(BITS) * 2 { SHORT + EDGE } else { SHORT };
                Some(Pulse::new(if is_one == (half == 0) { Level::High } else { Level::Low }, length))
            })
    }
}
