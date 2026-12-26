// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use super::pairs::{End, Heard, Pairs, Reading, Span};
use super::{Kind, Listener};
use crate::{Code, Fact, Model, Protocol, Remote, Secret};

/// The car alarms of Scher-Khan and Magicar, which can be heard and not sent.
///
/// How many bits a code has says which kind it is. Only of one of them it is known what the bits mean.
#[derive(Debug)]
pub(crate) struct ScherKhan;

/// The kind that can be read.
const DYNAMIC: u16 = 51;
const LEAST_BITS: u8 = 35;
const TOLERANCE: u16 = 150;
const HEADER: u32 = 1500;
const START: u32 = 750;
/// The least pulses of the header that have to come before a code, after the first one.
const LEAST_HEADER: u8 = 2;
const SHORT: Span = Span::new(750, TOLERANCE);
const LONG: Span = Span::new(1100, TOLERANCE);
const PAIRS: Pairs =
    Pairs { first: Level::High, zero: [SHORT, SHORT], one: [LONG, LONG], end: End::First(1400), kept: u8::MAX };

#[derive(Clone, Copy, Default, Debug)]
pub(crate) enum Ears {
    #[default]
    Waiting,
    /// With how many pairs of the header came, and whether the last high pulse was one of them and not the start.
    Header(u8, bool),
    Reading(Reading),
}

impl Listener for Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        let is_header = pulse.is_near(HEADER, TOLERANCE.into());
        let is_start = pulse.is_near(START, TOLERANCE.into());
        *self = match (*self, pulse.level()) {
            (Self::Waiting, Level::High) if is_header => Self::Header(0, true),
            (Self::Header(count, _), Level::High) if is_header || is_start => Self::Header(count, is_header),
            (Self::Header(count, true), Level::Low) if is_header || is_start => {
                Self::Header(count.saturating_add(1), true)
            }
            (Self::Header(LEAST_HEADER.., false), Level::Low) if is_header || is_start => {
                let mut reading = Reading::default();
                // The start is a 0 that belongs to the code.
                reading.bits.push(false);
                Self::Reading(reading)
            }
            (Self::Reading(mut reading), _) => match PAIRS.hear(&mut reading, pulse) {
                Heard::More => Self::Reading(reading),
                Heard::Wrong => Self::Waiting,
                Heard::End(bits) => {
                    *self = Self::Waiting;
                    let code = Code::heard(Protocol::ScherKhan, bits.count().into(), bits.number());
                    return (bits.count() >= LEAST_BITS).then_some(code);
                }
            },
            _ => Self::Waiting,
        };
        None
    }
}

impl Kind for ScherKhan {
    type Listener = Ears;
    type Frame = ();

    fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        let model = match code.bits() {
            35 => Some(Model::MagicCodeStatic),
            DYNAMIC => Some(Model::MagicCodeDynamic),
            57 => Some(Model::MagicCodePro),
            63 => Some(Model::MagicCodeResponse),
            64 => Some(Model::MagicarResponse),
            81 | 82 => Some(Model::MagicCodeProResponse),
            _ => None,
        };
        model.map(Fact::Model).into_iter().for_each(&mut *tell);
        if let Some(remote) = Self::remote(code, secret) {
            tell(Fact::Serial(remote.serial));
            tell(Fact::Button(remote.button, None));
            remote.counter.map(Fact::Counter).into_iter().for_each(tell);
        }
    }

    fn remote(code: &Code, _secret: &Secret) -> Option<Remote> {
        let key = code.key();
        let remote = Remote {
            serial: key >> 24 & 0xFFF_FFF0 | key >> 20 & 0xF,
            button: (key >> 24) as u8 & 0xF,
            counter: Some(key as u32 & 0xFFFF),
        };
        (code.bits() == DYNAMIC).then_some(remote)
    }
}
