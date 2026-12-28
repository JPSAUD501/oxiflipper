// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Manchester, Pulse, Width};

use crate::code::Line;
use crate::register::{Register, take_first};
use crate::{Card, Demodulation, Protocol};

/// Hears every protocol at once.
///
/// The protocols that send the same way share what hears them: one of these for each kind of line, not one for each
/// protocol. A card is given at the end of each round, before it is sure of anything: [`Reader`](crate::Reader) says
/// when to believe it.
#[derive(Clone, Debug)]
pub struct Decoder {
    demodulation: Demodulation,
    last: Option<Level>,
    whole: Whole,
    rf64: Halves<4>,
    rf32: Halves<3>,
    rf16: Halves<3>,
    waves: Waves,
    ask: Ask,
    psk: Psk,
}

impl Decoder {
    pub const fn new(demodulation: Demodulation) -> Self {
        Self {
            demodulation,
            last: None,
            whole: Whole::NEW,
            rf64: Halves::RF64,
            rf32: Halves::RF32,
            rf16: Halves::RF16,
            waves: Waves::NEW,
            ask: Ask::NEW,
            psk: Psk::NEW,
        }
    }
}

impl oxiflipper_signal::Decoder for Decoder {
    type Found = Card;

    fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        if self.last.replace(pulse.level()) == Some(pulse.level()) {
            self.reset();
            self.last = Some(pulse.level());
        }
        let mut found = if self.demodulation == Demodulation::Ask { self.waves.feed(pulse) } else { None };
        let Some(pulse) = self.whole.feed(pulse) else { return found };
        take_first(&mut found, self.rf64.feed(pulse, &[Protocol::Em4100, Protocol::Electra]));
        take_first(&mut found, self.rf32.feed(pulse, &[Protocol::Em4100Rf32]));
        take_first(&mut found, self.rf16.feed(pulse, &[Protocol::Em4100Rf16]));
        match self.demodulation {
            Demodulation::Ask => self.ask.feed(pulse, &mut found),
            Demodulation::Psk => take_first(&mut found, self.psk.feed(pulse)),
        }
        found
    }

    fn reset(&mut self) {
        *self = Self::new(self.demodulation);
    }
}

/// Hears the bits of one line, whatever they say, for the answer of a chip that is no card.
#[derive(Clone, Debug)]
pub(crate) struct Bits {
    whole: Whole,
    line: Heard,
}

/// The same that hears the cards of each line.
#[derive(Clone, Debug)]
enum Heard {
    Halves(Halves<2>),
    Marked(Terminated),
    Changes(Changes<2>),
    Waves(Waves),
    Direct(Direct),
    Psk(Psk),
}

impl Bits {
    pub const fn new(line: Line) -> Self {
        let line = match line {
            Line::Manchester { half: 8 } => Heard::Halves(Halves::RF16),
            Line::Manchester { half: 16 } => Heard::Halves(Halves::RF32),
            Line::Manchester { half: 20 } => Heard::Halves(Halves::RF40),
            Line::Manchester { .. } => Heard::Halves(Halves::RF64),
            Line::Biphase { half: 16, .. } => Heard::Changes(Changes::RF32),
            Line::Biphase { .. } => Heard::Changes(Changes::RF64),
            Line::Fsk { .. } => Heard::Waves(Waves::NEW),
            Line::Direct { .. } => Heard::Direct(Direct::NEW),
            Line::Psk => Heard::Psk(Psk::NEW),
        };
        Self { whole: Whole::NEW, line }
    }

    /// Those of a chip that marks where its code starts.
    pub const fn marked() -> Self {
        Self { whole: Whole::NEW, line: Heard::Marked(Terminated::NEW) }
    }

    /// Takes a pulse, and gives what `find` finds in the bits until now. Where nobody knows which level is a one, or how
    /// long a bit is, they are given in each way that they may be.
    pub fn feed<Found>(&mut self, pulse: Pulse, find: impl Fn(&Register<[u32]>) -> Option<Found>) -> Option<Found> {
        // Waves are as short as noise.
        if let Heard::Waves(waves) = &mut self.line {
            waves.feed(pulse);
            return find(&waves.rf50).or_else(|| find(&waves.rf64));
        }
        let pulse = self.whole.feed(pulse)?;
        match &mut self.line {
            Heard::Halves(halves) => {
                halves.feed(pulse, &[]);
                find(&halves.register)
            }
            Heard::Marked(marked) => {
                match marked.part(pulse) {
                    // Between two marks there are the bits, all of them, and then a one of the mark. That is as sure as to
                    // hear them twice.
                    Part::Start => {
                        let register: &mut Register<[u32]> = &mut marked.halves.register;
                        let bits = register.last(33).filter(|_| register.fresh() == 33).map(|bits| bits >> 1);
                        register.clear();
                        bits.and_then(|bits| find(&Register::twice(bits as u32)))
                    }
                    Part::Rest => None,
                    Part::Bits => {
                        marked.halves.feed(pulse, &[]);
                        None
                    }
                }
            }
            Heard::Changes(changes) => {
                changes.feed(pulse, &[]);
                find(&changes.register)
            }
            Heard::Direct(direct) => {
                direct.feed(pulse);
                find(&direct.register)
            }
            Heard::Psk(psk) => {
                psk.feed(pulse);
                psk.0.iter().find_map(|register| find(register))
            }
            Heard::Waves(_) => None,
        }
    }
}

/// Puts pulses together again that noise cut in two, and gives each one when the next has come. Upstream throws both parts
/// away and with them the round.
///
/// Only pulses that are far longer than noise go through here. A wave of 64 µs may well be high for as short a time.
#[derive(Clone, Copy, Debug)]
struct Whole {
    held: Option<Pulse>,
    /// The next one still belongs to it.
    is_cut: bool,
}

impl Whole {
    const NEW: Self = Self { held: None, is_cut: false };

    fn feed(&mut self, pulse: Pulse) -> Option<Pulse> {
        /// Pulses up to this long are noise, in microseconds.
        const NOISE: u32 = 16;

        let is_noise = pulse.length() <= NOISE;
        match self.held {
            Some(held) if is_noise || self.is_cut && pulse.level() == held.level() => {
                self.is_cut = pulse.level() != held.level();
                self.held = Some(Pulse::new(held.level(), held.length().saturating_add(pulse.length())));
                None
            }
            _ => {
                self.is_cut = false;
                self.held.replace(pulse)
            }
        }
    }
}

/// The lines that only cards have that change the strength of the field.
#[derive(Clone, Copy, Debug)]
struct Ask {
    rf32: Terminated,
    rf40: Halves<3>,
    fdx_b: Changes<5>,
    rf64: Changes<3>,
    direct: Direct,
}

impl Ask {
    const NEW: Self = Self {
        rf32: Terminated::NEW,
        rf40: Halves::RF40,
        fdx_b: Changes::RF32,
        rf64: Changes::RF64,
        direct: Direct::NEW,
    };

    fn feed(&mut self, pulse: Pulse, found: &mut Option<Card>) {
        take_first(found, self.fdx_b.feed(pulse, &[Protocol::FdxB]));
        take_first(found, self.rf32.feed(pulse));
        take_first(found, self.rf64.feed(pulse, &[Protocol::Jablotron, Protocol::GProx2]));
        take_first(found, self.direct.feed(pulse));
        take_first(found, self.rf40.feed(pulse, &[Protocol::RadioKey]));
    }
}

/// Bits whose halves have different levels.
#[derive(Clone, Copy, Debug)]
struct Halves<const WORDS: usize> {
    half: u16,
    tolerance: u16,
    place: Manchester,
    register: Register<[u32; WORDS]>,
}

impl<const WORDS: usize> Halves<WORDS> {
    const RF16: Self = Self::new(64, 25);
    const RF32: Self = Self::new(128, 50);
    const RF40: Self = Self::new(160, 64);
    const RF64: Self = Self::new(256, 100);

    const fn new(half: u16, tolerance: u16) -> Self {
        Self { half, tolerance, place: Manchester::INSIDE_BIT, register: Register::EMPTY }
    }

    fn feed(&mut self, pulse: Pulse, protocols: &[Protocol]) -> Option<Card> {
        let (half, tolerance) = (self.half.into(), self.tolerance.into());
        let register: &mut Register<[u32]> = &mut self.register;
        let width = if pulse.is_near(half, tolerance) {
            Width::Half
        } else if pulse.is_near(2 * half, tolerance) {
            Width::Whole
        } else {
            self.place = Manchester::INSIDE_BIT;
            register.clear();
            return None;
        };
        let bit = self.place.feed(pulse.level(), width).unwrap_or_else(|_| {
            // Only the second half of a bit and the first of the next make a whole one, so now the place is known.
            self.place = Manchester::INSIDE_BIT;
            register.clear();
            Some(pulse.level())
        })?;
        register.hear(bit == Level::High, 1, protocols)
    }
}

/// The bits of the cards that take 32 cycles for each, some of which are T5577 chips that mark where their code starts.
///
/// The mark is a long pulse, a short one, and then two halves that are high. When the first bit starts high, all of that
/// is one pulse. A decoder that does not know the mark loses the first bits after it.
#[derive(Clone, Copy, Debug)]
struct Terminated {
    halves: Halves<8>,
    next: Terminator,
}

/// What has to come next of the mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Terminator {
    Long,
    Short,
    High,
}

/// What a pulse is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// The start of a mark.
    Start,
    Rest,
    Bits,
}

impl Terminated {
    const NEW: Self = Self { halves: Halves::new(128, 60), next: Terminator::Long };

    fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        match self.part(pulse) {
            Part::Start => {
                let register: &mut Register<[u32]> = &mut self.halves.register;
                // The mark starts with a one of its own.
                let card = register.find(Protocol::InstaFob, 1);
                register.clear();
                card
            }
            Part::Rest => None,
            Part::Bits => self.halves.feed(pulse, &[Protocol::Viking, Protocol::Gallagher, Protocol::Noralsy]),
        }
    }

    fn part(&mut self, pulse: Pulse) -> Part {
        const CLOCK: u32 = 256;
        // Upstream's InstaFob takes this much.
        const TOLERANCE: u32 = 51;

        let next = core::mem::replace(&mut self.next, Terminator::Long);
        let register: &mut Register<[u32]> = &mut self.halves.register;
        match (next, pulse.level()) {
            (_, Level::High) if next != Terminator::High && pulse.is_near(400, TOLERANCE) => {
                self.next = Terminator::Short;
                Part::Start
            }
            (Terminator::Short, Level::Low) if pulse.is_near(CLOCK / 2, TOLERANCE) => {
                self.next = Terminator::High;
                Part::Rest
            }
            (Terminator::High, Level::High) if pulse.is_near(CLOCK, TOLERANCE) => {
                self.halves.place = Manchester::BETWEEN_BITS;
                Part::Rest
            }
            (Terminator::High, Level::High) if pulse.is_near(CLOCK + CLOCK / 2, TOLERANCE) => {
                self.halves.place = Manchester::INSIDE_BIT;
                register.push(true);
                Part::Rest
            }
            _ => Part::Bits,
        }
    }
}

/// Bits that start with a change of the level, half of which change again inside.
#[derive(Clone, Copy, Debug)]
struct Changes<const WORDS: usize> {
    half: u16,
    tolerance: u16,
    is_inside: bool,
    register: Register<[u32; WORDS]>,
}

impl<const WORDS: usize> Changes<WORDS> {
    const RF32: Self = Self::new(128, 60);
    const RF64: Self = Self::new(256, 120);

    const fn new(half: u16, tolerance: u16) -> Self {
        // One that is off by all of the tolerance is taken here, as in upstream.
        Self { half, tolerance: tolerance + 1, is_inside: false, register: Register::EMPTY }
    }

    fn feed(&mut self, pulse: Pulse, protocols: &[Protocol]) -> Option<Card> {
        let (half, tolerance) = (self.half.into(), self.tolerance.into());
        let register: &mut Register<[u32]> = &mut self.register;
        let is_inside = core::mem::take(&mut self.is_inside);
        if pulse.is_near(half, tolerance) {
            self.is_inside = !is_inside;
            return if is_inside { register.hear(false, 1, protocols) } else { None };
        }
        // A whole bit cannot come inside of another one, so what looked like the first half was not.
        if is_inside || !pulse.is_near(2 * half, tolerance) {
            register.clear();
        }
        if pulse.is_near(2 * half, tolerance) { register.hear(true, 1, protocols) } else { None }
    }
}

/// Bits made of short or of long waves.
#[derive(Clone, Copy, Debug)]
struct Waves {
    high: u32,
    is_long: bool,
    count: u8,
    rf50: Register<[u32; 7]>,
    rf64: Register<[u32; 2]>,
}

impl Waves {
    const NEW: Self = Self { high: 0, is_long: false, count: 0, rf50: Register::EMPTY, rf64: Register::EMPTY };

    fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        const PROTOCOLS: [Protocol; 7] = [
            Protocol::H10301,
            Protocol::Awid,
            Protocol::FdxA,
            Protocol::HidProx,
            Protocol::HidExtended,
            Protocol::Pyramid,
            Protocol::Paradox,
        ];
        if pulse.level() == Level::High {
            self.high = pulse.length();
            return None;
        }
        let is_long = match self.high.saturating_add(pulse.length()) {
            44..72 => false,
            72..100 => true,
            // One wave that is out of shape changes nothing, because the others still tell how many bits there are. Where
            // a whole bit is missing they do not.
            0..400 => return None,
            _ => {
                *self = Self::NEW;
                return None;
            }
        };
        if is_long == self.is_long {
            self.count = self.count.saturating_add(1);
            return None;
        }
        let cycles = u32::from(self.count) * if self.is_long { 10 } else { 8 };
        let bit = core::mem::replace(&mut self.is_long, is_long);
        self.count = 1;
        let (rf50, rf64): (&mut Register<[u32]>, &mut Register<[u32]>) = (&mut self.rf50, &mut self.rf64);
        let mut found = rf50.hear(bit, (cycles + 25) / 50, &PROTOCOLS);
        take_first(&mut found, rf64.hear(bit, (cycles + 32) / 64, &[Protocol::IoProx]));
        found
    }
}

/// Bits that are nothing but a level, 32 cycles each.
#[derive(Clone, Copy, Debug)]
struct Direct {
    is_inverted: bool,
    register: Register<[u32; 5]>,
}

impl Direct {
    const NEW: Self = Self { is_inverted: false, register: Register::EMPTY };

    fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        /// Twice the longest row, which has 16 bits: the last letter may end in as many ones as the start has. Upstream takes
        /// nothing beyond 4 ms, so it never hears a card that has this row.
        const SILENCE: u32 = 2 * 16 * 256;

        let register: &mut Register<[u32]> = &mut self.register;
        let bits = match pulse.length() {
            61..128 => 1,
            length @ 128..SILENCE => (length + 128) / 256,
            _ => {
                register.clear();
                return None;
            }
        };
        // Each letter has a zero before it and a one behind it, so only the ones of the start are as many.
        if bits > 8 {
            self.is_inverted = pulse.level() == Level::Low;
        }
        register.hear((pulse.level() == Level::High) != self.is_inverted, bits, &[Protocol::PacStanley])
    }
}

/// Bits whose level is the phase of the wave.
///
/// The phase has no name, so a card may come with all bits turned around. And a reader that found the wave in the wrong
/// place gives pulses that are too short in one phase and too long in the other. So the same bits are heard in four ways.
#[derive(Clone, Copy, Debug)]
struct Psk([Register<[u32; 4]>; 4]);

impl Psk {
    const NEW: Self = Self([Register::EMPTY; 4]);

    fn feed(&mut self, pulse: Pulse) -> Option<Card> {
        const PROTOCOLS: [Protocol; 4] = [Protocol::Idteck, Protocol::Indala26, Protocol::Keri, Protocol::Nexwatch];
        /// How much of a pulse goes to the other phase when the wave is found in the wrong place, as upstream has it.
        const SHIFT: u32 = 120;

        let is_high = pulse.level() == Level::High;
        let length = pulse.length();
        // Too short to be a bit in any way. The others go on as if it was not there.
        if length < 64 {
            return None;
        }
        let shifted = if is_high { length.saturating_add(SHIFT) } else { length.saturating_sub(SHIFT) };

        let mut found = None;
        let mut fresh = u8::MAX;
        for (register, (length, is_inverted)) in
            self.0.iter_mut().zip([(length, false), (length, true), (shifted, false), (shifted, true)])
        {
            let register: &mut Register<[u32]> = register;
            let bits = length.saturating_add(128) / 256;
            // No code has as many bits that are the same. And where a pulse is none at all, this is not the way to hear it:
            // going on would join its neighbors to the code of a card that is not there.
            if !(1..96).contains(&bits) {
                register.clear();
                continue;
            }
            if let Some(card) = register.hear(is_high != is_inverted, bits, &PROTOCOLS) {
                take_first(&mut found, Some(card));
                fresh = fresh.min(register.fresh());
            }
        }
        // The other ways hear the same round, some of them a pulse later.
        for register in &mut self.0 {
            let register: &mut Register<[u32]> = register;
            register.limit(fresh);
        }
        found
    }
}
