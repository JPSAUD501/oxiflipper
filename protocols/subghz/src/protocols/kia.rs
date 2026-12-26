// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse, Width};

use super::rolling::{Lengths, crc8};
use super::{Bits, Kind, Listener};
use crate::{Code, Fact, Protocol, Secret};

/// The keys of some Kia cars. They are only to look at, as in upstream.
///
/// Each bit is a high and a low pulse of the same length: both short for a 0, and both long for a 1.
#[derive(Debug)]
pub(crate) struct Kia;

const BITS: u8 = 61;
/// The pulse that ends a code is high.
const LENGTHS: Lengths = Lengths { half: 250, tolerance: 100, end: 700 };
/// The least short pairs that have to come before a code.
const LEAST_HEADER: u8 = 16;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Ears {
    step: Step,
    /// The high pulse before this one.
    high: Option<Width>,
    bits: Bits,
}

#[derive(Clone, Copy, Default, Debug)]
enum Step {
    #[default]
    Waiting,
    /// With the short pairs that came.
    Header(u8),
    Reading,
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let width = LENGTHS.width(pulse);
        if pulse.level() == Level::High {
            self.high = width;
            match self.step {
                Step::Waiting if width == Some(Width::Half) => self.step = Step::Header(0),
                Step::Reading if pulse.length() >= LENGTHS.end => {
                    let bits = core::mem::take(self).bits;
                    return (bits.count() == BITS).then(|| Code::heard(Protocol::Kia, BITS.into(), bits.number()));
                }
                _ => {}
            }
            return None;
        }
        match (self.step, width.filter(|_| width == self.high)) {
            (Step::Header(pairs), Some(Width::Half)) => self.step = Step::Header(pairs.saturating_add(1)),
            (Step::Header(LEAST_HEADER..), Some(Width::Whole)) => {
                self.step = Step::Reading;
                // This pair is a 1, and upstream counts one more bit before it.
                self.bits.skip();
                self.bits.push(true);
            }
            (Step::Reading, Some(width)) => self.bits.push(width == Width::Whole),
            _ => self.reset(),
        }
        None
    }
}

impl Kind for Kia {
    type Listener = Ears;
    type Frame = ();

    fn fits(bits: u16) -> bool {
        bits == BITS.into()
    }

    fn facts(code: &Code, _secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let key = code.key();
        tell(Fact::Serial(key >> 12 & 0x0FFF_FFFF));
        tell(Fact::Button((key >> 8 & 0xF) as u8, None));
        tell(Fact::Counter((key >> 40 & 0xFFFF) as u32));
        // Upstream says that it starts at 8, and with that none of the codes that are known fits: the two of its capture and
        // the five in its source. From 0, without the first byte, all seven do. They are of one key, so nobody knows if a
        // code that does not fit is wrong.
        let [_, said @ .., checksum] = key.to_be_bytes();
        tell(Fact::Checksum(checksum, (crc8(0, 0x7F, &said) == checksum).then_some(true)));
    }
}
