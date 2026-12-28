// SPDX-License-Identifier: GPL-3.0-only

//! One Sub-GHz chip, inside or on the header, as a test uses it.

use core::task::{Context, Poll, ready};

use oxiflipper_cc1101::{Direct, Frequency, Law, Limits as Bounds, Path as Route, Preset as Settings, Refusal, Station, Trouble};
use oxiflipper_design::Text;
use oxiflipper_ports::{
    Heard, Late, Limits, Permit, Piece,
    bench::{Air, Path, Refused, Sample, Says, Subghz, Wave, Wrong},
};
use oxiflipper_signal::{Carrier, Pulse};
use oxiflipper_subghz::{SILENCE, TrialCounter, TrialSignal};

use crate::{
    ports::radio::half::Side,
    radios::outside::Problem,
};

/// In microseconds. It is longer than any test, and a carrier has to be one pulse: a pin that is high goes on only when
/// what comes after it is known.
const CARRIER: u32 = 600_000_000;

pub struct Radio<'r> {
    side: &'r mut dyn Side,
    law: &'r Law,
    does: Does,
}

enum Does {
    Nothing,
    Listens(Listens),
    Sends(Sends),
}

struct Listens {
    to: Station<Direct>,
    /// None when only the strength matters.
    counter: Option<TrialCounter>,
    dbm: i8,
    is_deaf: bool,
}

struct Sends {
    to: Station<Direct>,
    signal: Signal,
    pulses: [Pulse; AT_ONCE],
    /// Which of those are still to be sent.
    waiting: core::ops::Range<usize>,
    /// The signal has no more.
    is_whole: bool,
}

const AT_ONCE: usize = 16;

enum Signal {
    /// None once it was taken.
    Carrier(Option<Pulse>),
    Packets(TrialSignal),
}

impl Signal {
    const fn sent(&self) -> Option<u32> {
        match self {
            Self::Carrier(_) => None,
            Self::Packets(signal) => Some(signal.sent()),
        }
    }
}

impl Iterator for Signal {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        match self {
            Self::Carrier(pulse) => pulse.take(),
            Self::Packets(signal) => signal.next(),
        }
    }
}

impl<'r> Radio<'r> {
    pub fn new(side: &'r mut dyn Side, law: &'r Law) -> Self {
        Self { side, law, does: Does::Nothing }
    }

    fn go(&mut self, wave: &Wave) -> Result<(Station<Direct>, Says), Refused> {
        self.rest();
        let Wave::Subghz { kilohertz, radio, says } = *wave else { return Err(Refused::Unsupported) };
        let frequency = Frequency::new(kilohertz.saturating_mul(1000)).ok_or(Refused::Unsupported)?;
        let to = Station { preset: Settings::AM650, frequency };
        if let Subghz::Inside(path) = radio {
            self.side.through(Some(match path {
                Path::Isolated => Route::Isolated,
                Path::Mhz315 => Route::Low,
                Path::Mhz433 => Route::Middle,
                Path::Mhz868 => Route::High,
            }));
        }
        self.side.tune(&to, false).map_err(refused)?;
        Ok((to, says))
    }

    /// Why a test that went on does not any more. The chip says so when it has to go there once more.
    fn broken(&mut self, to: &Station<Direct>) -> Refused {
        match self.side.tune(to, false) {
            Ok(()) => Refused::Stuck,
            Err(trouble) => refused(trouble),
        }
    }
}

impl Air for Radio<'_> {
    fn listen(&mut self, wave: &Wave) -> Result<u32, Refused> {
        let (to, says) = self.go(wave)?;
        let counter = match says {
            Says::Carrier => None,
            Says::Packets { key, .. } | Says::Code { key } => Some(TrialCounter::new(key)),
        };
        let (ear, _) = self.side.listen();
        if counter.is_some() {
            ear.listen(SILENCE);
        }
        self.does = Does::Listens(Listens { to, counter, dbm: LEAST, is_deaf: false });
        Ok(to.frequency.real() / 1000)
    }

    fn send(&mut self, wave: &Wave, _: &dyn Permit) -> Result<u32, Refused> {
        let (to, says) = self.go(wave)?;
        let hertz = to.frequency.hertz();
        let signal = match says {
            Says::Carrier => Signal::Carrier(Some(Pulse::high(CARRIER))),
            Says::Packets { key, count } => {
                Signal::Packets(TrialSignal::packets(key, count, hertz).map_err(|_| Refused::Unsupported)?)
            }
            Says::Code { key } => Signal::Packets(TrialSignal::endless(key).map_err(|_| Refused::Unsupported)?),
        };
        self.law.allows(to.frequency, Bounds::Region).map_err(|refusal| refused(Trouble::Refused(refusal)))?;
        self.side.emitter(Limits::Region).start(Carrier { frequency: hertz, duty: 1_000_000 });
        let pulses = [Pulse::low(0); AT_ONCE];
        self.does = Does::Sends(Sends { to, signal, pulses, waiting: 0..0, is_whole: false });
        Ok(to.frequency.real() / 1000)
    }

    fn poll_end(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Refused>> {
        let (to, end) = match &mut self.does {
            Does::Nothing => return Poll::Pending,
            Does::Listens(test) => (test.to, ready!(test.poll(cx, self.side))),
            Does::Sends(test) => (test.to, ready!(test.poll(cx, self.side))),
        };
        Poll::Ready(end.map_err(|Late| self.broken(&to)))
    }

    fn sample(&mut self) -> Sample {
        match &mut self.does {
            Does::Nothing => Sample::default(),
            Does::Listens(test) => {
                let (_, meter) = self.side.hearing();
                match meter.strength() {
                    Some(tenths) => test.dbm = (tenths / 10).clamp(LEAST.into(), i8::MAX.into()) as i8,
                    None => test.is_deaf = true,
                }
                Sample { dbm: test.dbm, packets: test.counter.map(|counter| counter.count()) }
            }
            Does::Sends(test) => Sample { dbm: 0, packets: test.signal.sent() },
        }
    }

    /// Of a packet that is ahead of the air only what was sent counts, and that is less than one.
    fn poll_count(&mut self, _: &mut Context<'_>) -> Poll<u32> {
        let count = match &self.does {
            Does::Nothing => None,
            Does::Listens(test) => test.counter.map(|counter| counter.count()),
            Does::Sends(test) => test.signal.sent(),
        };
        self.side.off();
        Poll::Ready(count.unwrap_or(0))
    }

    fn rest(&mut self) {
        self.does = Does::Nothing;
        self.side.off();
    }
}

/// What the meter shows before it knows anything.
const LEAST: i8 = -128;

impl Listens {
    fn poll(&mut self, cx: &mut Context<'_>, side: &mut (dyn Side + '_)) -> Poll<Result<(), Late>> {
        if self.is_deaf {
            return Poll::Ready(Err(Late));
        }
        let Some(counter) = &mut self.counter else { return Poll::Pending };
        let (ear, _) = side.hearing();
        let mut pulses = [Pulse::low(0); AT_ONCE];
        loop {
            match ready!(ear.poll_hear(cx, &mut pulses)) {
                Heard::Pulses(count) => pulses[..count].iter().for_each(|pulse| counter.feed(*pulse)),
                // What was in between is not a packet.
                Heard::Silence | Heard::Lost => counter.silence(),
            }
        }
    }
}

impl Sends {
    fn poll(&mut self, cx: &mut Context<'_>, side: &mut (dyn Side + '_)) -> Poll<Result<(), Late>> {
        let emitter = side.emitter(Limits::Region);
        loop {
            if self.waiting.is_empty() {
                if self.is_whole {
                    return emitter.poll_left(cx, 0);
                }
                ready!(emitter.poll_left(cx, Piece::AHEAD))?;
                self.fill();
            } else {
                let taken = ready!(emitter.poll_play(cx, &self.pulses[self.waiting.clone()]))?;
                self.waiting.start += taken;
            }
        }
    }

    fn fill(&mut self) {
        self.waiting = 0..0;
        let mut length = 0_u32;
        while self.waiting.end < AT_ONCE && length < Piece::LENGTH {
            let Some(pulse) = self.signal.next() else {
                self.is_whole = true;
                return;
            };
            length = length.saturating_add(pulse.length());
            self.pulses[self.waiting.end] = pulse;
            self.waiting.end += 1;
        }
    }
}

/// As the person hears of it. The time of a band that is over counts as a place where it is not allowed now.
pub fn refused(trouble: Trouble) -> Refused {
    match trouble {
        Trouble::Absent | Trouble::Bus(_) => Refused::Failed,
        Trouble::Stranger { written, read } => {
            Refused::Wrong(Wrong { what: Text::of("CC1101 SYNC1"), measured: read.into(), expected: written.into() })
        }
        Trouble::DataPin | Trouble::Stuck | Trouble::NoLock => Refused::Stuck,
        Trouble::Refused(Refusal::UnknownPlace) => Refused::NoRegion,
        Trouble::Refused(_) => Refused::Region,
    }
}

/// The same of a module.
pub fn no_module(problem: Problem) -> Refused {
    match problem {
        Problem::NoFiveVolts(_) => Refused::NoFiveVolts,
        Problem::Chip(trouble) => refused(trouble),
    }
}
