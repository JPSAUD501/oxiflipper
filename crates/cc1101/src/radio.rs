// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::marker::PhantomData;

use embedded_hal::spi::ErrorKind;

use crate::airtime::{Airtime, OnAir};
use crate::chip::{Board, Chip, Doing, Front, Wiring};
use crate::power::within;
use crate::registers::{Register, Registers, State, Status, Strobe, pin};
use crate::{Direct, Frequency, Packets, Path, Preset, Refusal, Rules};

/// The most bytes that a packet has. Its length goes before it and its strength and quality after, and the 64 are all
/// that the memory of the chip holds.
pub const LONGEST_PACKET: usize = 61;

/// How often the chip is asked whether a packet came or went.
const POLL: u32 = 1_000;

/// Why the chip did not do it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// Nothing answers. Or a module lost its power for a moment, and forgot what it was told.
    Absent,
    /// Something answers where a module should be, and it is not this chip, because it does not keep what it is told.
    Stranger {
        written: u8,
        read: u8,
    },
    /// The chip answers, but the pin for the signal does not follow it.
    DataPin,
    /// The processor's side of the bus failed.
    Bus(ErrorKind),
    /// It answers, and did not get where it had to in the time that the data sheet gives.
    Stuck,
    /// It cannot hold this frequency.
    NoLock,
    Refused(Refusal),
}

impl From<Refusal> for Trouble {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// A step that was not made. The chip is at rest again, and whoever asked for the step has it back.
pub struct Failed<B: Board> {
    pub trouble: Trouble,
    pub radio: Radio<B>,
}

impl<B: Board> fmt::Debug for Failed<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.trouble.fmt(f)
    }
}

/// The chip, at rest: asleep, and cut off from the antenna.
pub struct Radio<B: Board>(Chip<B>);

/// What the chip says it is. A genuine one is part 0, version 20.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    pub part: u8,
    pub version: u8,
}

/// The processor's end of the pin that carries the signal, which here is only read.
pub trait DataPin {
    /// With a weak pull to one side, so that a wire that goes nowhere shows.
    fn is_high(&mut self, pull: Pull) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pull {
    Up,
    Down,
}

impl<B: Board> Radio<B> {
    /// Says nothing to the chip yet. [`Radio::rest`] puts it to sleep, whatever it was doing before the device started.
    pub fn new(wiring: Wiring<B>, front: Front<B::Output>) -> Self {
        Self(Chip::new(wiring, front))
    }

    /// Stops the chip. Every other state does it by itself, so this is for when nobody knows what the chip was doing.
    pub fn rest(&mut self) -> Result<(), Trouble> {
        self.0.rest()
    }

    /// Whether the chip is there and both ways to it work. Nothing goes on the air.
    pub fn check(&mut self, data: &mut impl DataPin) -> Result<Identity, Trouble> {
        let found = identify(&mut self.0, data);
        self.0.let_go();
        found
    }

    /// Wakes the chip and readies it for one preset and one frequency. It is silent and hears nothing yet.
    pub fn tune<M>(self, preset: &Preset<M>, frequency: Frequency) -> Result<Tuned<B, M>, Failed<B>> {
        let (power, shift) = (*preset.power(), preset.shift());
        let held = Held { chip: self.0, frequency, power, shift, path: None };
        let held = held.step(|held| held.ready(preset.registers()))?;
        Ok(Tuned { held, mode: PhantomData })
    }
}

fn identify<B: Board>(chip: &mut Chip<B>, data: &mut impl DataPin) -> Result<Identity, Trouble> {
    chip.reset()?;
    let usual = Registers::RESET.get(Register::Sync1);
    for value in [!usual, usual] {
        chip.write(Register::Sync1, value)?;
        let read = chip.read(Register::Sync1)?;
        if read != value {
            return Err(Trouble::Stranger { written: value, read });
        }
    }
    for (setting, high) in [(pin::LOW, false), (pin::HIGH, true), (pin::LOW, false)] {
        chip.write(Register::Iocfg0, setting)?;
        let pull = if high { Pull::Down } else { Pull::Up };
        chip.wait_until(|_| Ok(data.is_high(pull) == high)).map_err(|_| Trouble::DataPin)?;
    }
    Ok(Identity { part: chip.status(Status::Part)?, version: chip.status(Status::Version)? })
}

/// The chip with a preset and a frequency, silent. Dropping it puts the chip to sleep.
pub struct Tuned<B: Board, M> {
    held: Held<B>,
    mode: PhantomData<M>,
}

impl<B: Board, M> Tuned<B, M> {
    pub const fn frequency(&self) -> Frequency {
        self.held.frequency
    }

    /// Moves to another frequency, in about a millisecond, and keeps the preset.
    pub fn retune(self, frequency: Frequency) -> Result<Self, Failed<B>> {
        let held = self.held.step(|held| {
            held.confirm(State::Idle)?;
            held.frequency = frequency;
            held.settle()
        })?;
        Ok(Self { held, ..self })
    }

    /// Listens without the antenna from here on, so that only a sender right next to it is heard. It is how the
    /// frequency analyzer finds the remote in the person's hand. A module has no such switch, and hears as always.
    pub fn isolate(self) -> Self {
        self.through(Some(Path::Isolated))
    }

    /// Hears and sends from here on over this path, and not over the one that the frequency has. It is for who tests the
    /// paths, because over a wrong one very little is heard and goes out.
    pub fn through(mut self, path: Option<Path>) -> Self {
        self.held.path = path;
        self
    }

    pub fn receive(self) -> Result<Receiving<B, M>, Failed<B>> {
        Ok(Receiving { held: self.held.step(Held::listen)?, mode: PhantomData })
    }

    pub fn off(self) -> Radio<B> {
        self.held.off()
    }
}

/// What every state has while the chip is awake, without its kind of preset, so that the device has this code once and not
/// once for each.
struct Held<B: Board> {
    chip: Chip<B>,
    frequency: Frequency,
    /// As the preset has it. What the chip gets depends on the band.
    power: [u8; 8],
    /// How far the preset moves the signal from there.
    shift: i32,
    /// None is the one of the frequency.
    path: Option<Path>,
}

impl<B: Board> Held<B> {
    /// A step to the next state. Where it fails, the chip goes to rest.
    fn step(mut self, step: impl FnOnce(&mut Self) -> Result<(), Trouble>) -> Result<Self, Failed<B>> {
        match step(&mut self) {
            Ok(()) => Ok(self),
            Err(trouble) => Err(Failed { trouble, radio: self.off() }),
        }
    }

    fn off(mut self) -> Radio<B> {
        self.chip.let_go();
        Radio(self.chip)
    }

    fn ready(&mut self, registers: &Registers) -> Result<(), Trouble> {
        self.chip.reset()?;
        for (register, value) in registers.changes() {
            self.chip.write(register, value)?;
        }
        self.chip.write_power(&self.power)?;
        self.settle()
    }

    fn settle(&mut self) -> Result<(), Trouble> {
        const TRIES: u32 = 3;
        let [_, high, middle, low] = self.frequency.word().to_be_bytes();
        for (register, value) in [(Register::Freq2, high), (Register::Freq1, middle), (Register::Freq0, low)] {
            self.chip.write(register, value)?;
        }
        for _ in 0..TRIES {
            self.chip.order(Strobe::Calibrate)?;
            self.chip.reach(State::Idle)?;
            if self.chip.holds()? {
                return Ok(());
            }
        }
        Err(Trouble::NoLock)
    }

    /// The chip still knows its frequency and holds it. A module can lose its power and come back as if nothing was, and
    /// then it is tuned to 800 MHz. And most presets have the chip calibrate again on its way to each signal.
    fn confirm_tuned(&mut self) -> Result<(), Trouble> {
        let mut word = 0;
        for register in [Register::Freq2, Register::Freq1, Register::Freq0] {
            word = word << 8 | u32::from(self.chip.read(register)?);
        }
        if word != self.frequency.word() {
            return Err(Trouble::Absent);
        }
        if self.chip.holds()? { Ok(()) } else { Err(Trouble::NoLock) }
    }

    fn confirm(&mut self, state: State) -> Result<(), Trouble> {
        self.confirm_tuned()?;
        if self.chip.state()? == Some(state) { Ok(()) } else { Err(Trouble::Stuck) }
    }

    fn listen(&mut self) -> Result<(), Trouble> {
        self.confirm(State::Idle)?;
        self.chip.order(Strobe::FlushReceived)?;
        self.start(Doing::Listening(self.path()), Strobe::Receive)?;
        self.chip.reach_listening()?;
        self.confirm_tuned()
    }

    /// The rules agree with what the chip is about to do. The frequency that the person chose has to be allowed, and so
    /// has the one that the preset moves the signal to. The chip gets as much power as both allow.
    fn permit<'a>(&mut self, rules: &Rules<'_>, airtime: &'a Airtime) -> Result<OnAir<'a>, Trouble> {
        let mut power = self.power;
        for hertz in [self.frequency.hertz(), self.frequency.moved(self.shift)] {
            if let Some(band) = rules.band(hertz)? {
                let has_amplifier = self.chip.has_amplifier();
                power = within(&power, band.power, has_amplifier, self.frequency).ok_or(Refusal::OutsideBands)?;
            }
        }
        // Each time, because the last signal may have been in another band.
        self.chip.write_power(&power)?;
        Ok(airtime.begin(rules, self.frequency)?)
    }

    /// The time is only here to show that it runs.
    fn transmit(&mut self, _: &OnAir<'_>) -> Result<(), Trouble> {
        self.start(Doing::Sending(self.path()), Strobe::Send)
    }

    fn path(&self) -> Path {
        self.path.unwrap_or(self.frequency.path())
    }

    /// Only gives the order. How to see that it was followed depends on what it is.
    fn start(&mut self, doing: Doing, strobe: Strobe) -> Result<(), Trouble> {
        // Before the signal, so that it finds its filter and its amplifier ready.
        self.chip.face(doing)?;
        self.chip.order(strobe)
    }
}

/// How strong a signal is. The chip says it in halves of a dBm.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Strength(i8);

impl Strength {
    /// What the data sheet takes off for the way through the chip, in dBm. It is typical, and no two chips are the same.
    const OFFSET: i16 = 74;

    pub const fn half_dbm(self) -> i16 {
        self.0 as i16 - 2 * Self::OFFSET
    }

    /// Rounded down.
    pub const fn dbm(self) -> i16 {
        self.half_dbm() >> 1
    }
}

/// The byte with the quality also says whether the checksum of the packet was right.
const INTACT: u8 = 0x80;

/// The chip listens. With [`Direct`] the data pin follows what it hears.
#[must_use = "it stops when this is dropped"]
pub struct Receiving<B: Board, M> {
    held: Held<B>,
    mode: PhantomData<M>,
}

impl<B: Board, M> Receiving<B, M> {
    pub const fn frequency(&self) -> Frequency {
        self.held.frequency
    }

    /// The one that was chosen for it with [`Tuned::through`].
    pub(crate) const fn path(&self) -> Option<Path> {
        self.held.path
    }

    /// About one in ten thousand of these is wrong (errata), so nothing should hang on a single one.
    pub fn strength(&mut self) -> Result<Strength, Trouble> {
        self.held.chip.status(Status::Strength).map(|byte| Strength(byte as i8))
    }

    /// How well the bits can be told apart (LQI), up to 127. Lower is better, and it only compares within one preset.
    pub fn quality(&mut self) -> Result<u8, Trouble> {
        self.held.chip.status(Status::Quality).map(|byte| byte & !INTACT)
    }

    /// Back to silence, with the same preset and frequency.
    pub fn stop(self) -> Result<Tuned<B, M>, Failed<B>> {
        Ok(Tuned { held: self.held.step(|held| held.chip.halt())?, mode: PhantomData })
    }

    pub fn off(self) -> Radio<B> {
        self.held.off()
    }
}

impl<B: Board> Receiving<B, Direct> {
    /// Whether the chip still listens. A module that lost its power only goes quiet, and nothing else tells.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        self.held.confirm(State::Receiving)
    }
}

/// A packet that came, with its checksum right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Received {
    pub length: usize,
    pub strength: Strength,
    /// As [`Receiving::quality`] says it.
    pub quality: u8,
}

impl<B: Board> Receiving<B, Packets> {
    /// Waits for the next packet, as [`Receiving::look`] takes it. Dropping it halfway loses nothing: a packet is read all
    /// at once.
    pub async fn next(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Received, Trouble> {
        loop {
            if let Some(received) = self.look(buffer)? {
                return Ok(received);
            }
            self.held.chip.wait(POLL).await;
        }
    }

    /// Whether a packet came. It goes to the start of `buffer`, and the chip listens again before this returns. One whose
    /// checksum is wrong is passed over. One look each millisecond is enough.
    ///
    /// Nothing means that the chip does listen, so whoever goes on asking does not wait for one that never will.
    pub fn look(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
        let held = &mut self.held;
        match held.chip.state()? {
            // The chip goes idle by itself when a packet ends, and before that nothing may be read: the errata has the last
            // byte come twice.
            Some(State::Idle | State::Overflow) => {
                let received = take(&mut held.chip, buffer)?;
                held.chip.order(Strobe::FlushReceived)?;
                held.confirm(State::Idle)?;
                held.chip.order(Strobe::Receive)?;
                if received.is_none() {
                    held.chip.reach_listening()?;
                }
                Ok(received)
            }
            // It calibrated after the last packet, and without a frequency it hears nothing more.
            Some(State::Receiving) if !held.chip.holds()? => Err(Trouble::NoLock),
            Some(State::Receiving) => Ok(None),
            _ => held.chip.reach_listening().map(|()| None),
        }
    }

    /// Whether a packet is on its way in, or waits to be read. It says so from the first byte after the sync word.
    pub fn is_hearing(&mut self) -> Result<bool, Trouble> {
        Ok(self.held.chip.steady(Status::Received)? > 0)
    }
}

fn take<B: Board>(chip: &mut Chip<B>, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
    let mut bytes = [0; 1 + 1 + LONGEST_PACKET + 2];
    let waiting = usize::from(chip.steady(Status::Received)?);
    let Some(bytes) = bytes.get_mut(..=waiting) else { return Ok(None) };
    chip.read_memory(bytes)?;
    let [_, length, ref payload @ .., strength, quality] = *bytes else { return Ok(None) };
    if payload.is_empty() || payload.len() != usize::from(length) || quality & INTACT == 0 {
        return Ok(None);
    }
    buffer[..payload.len()].copy_from_slice(payload);
    Ok(Some(Received { length: payload.len(), strength: Strength(strength as i8), quality: quality & !INTACT }))
}

/// The chip is on the air.
///
/// With [`Direct`] it sends what the data pin says, and nothing on its own: with OOK a low pin is silence, but with the
/// others there is a carrier from the start. The pin is the processor's from when this exists until it is dropped or
/// stopped. Before and after, the chip drives it.
#[must_use = "it stops when this is dropped"]
pub struct Sending<'a, B: Board, M> {
    /// Before the time, so that the chip is silent when the time stops.
    held: Held<B>,
    /// `None` once a packet is gone.
    on_air: Option<OnAir<'a>>,
    mode: PhantomData<M>,
}

impl<B: Board, M> Sending<'_, B, M> {
    pub const fn frequency(&self) -> Frequency {
        self.held.frequency
    }

    /// Back to silence, with the same preset and frequency.
    pub fn stop(self) -> Result<Tuned<B, M>, Failed<B>> {
        Ok(Tuned { held: self.held.step(|held| held.chip.halt())?, mode: PhantomData })
    }

    pub fn off(self) -> Radio<B> {
        self.held.off()
    }
}

impl<B: Board> Tuned<B, Direct> {
    /// Goes on the air until what this gives is stopped or dropped, if the rules allow it and there is time left.
    pub fn send<'a>(self, rules: &Rules<'_>, airtime: &'a Airtime) -> Result<Sending<'a, B, Direct>, Failed<B>> {
        let mut on_air = None;
        let held = self.held.step(|held| {
            held.confirm(State::Idle)?;
            let permit = held.permit(rules, airtime)?;
            held.transmit(on_air.insert(permit))?;
            held.chip.reach(State::Sending)?;
            held.confirm_tuned()
        })?;
        Ok(Sending { held, on_air, mode: PhantomData })
    }
}

impl<B: Board> Sending<'_, B, Direct> {
    /// Whether the chip still sends, and still may. A module that lost its power only goes quiet, and the time of the band
    /// can end in the middle of a signal. Nothing else tells, so whoever sends for long asks now and then.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        if let Some(on_air) = &mut self.on_air {
            on_air.confirm()?;
        }
        self.held.confirm(State::Sending)
    }
}

/// What fits in a packet, from one byte to [`LONGEST_PACKET`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Payload<'p>(&'p [u8]);

impl<'p> Payload<'p> {
    /// No packet takes so long, in milliseconds. The slowest rate that the chip has is 0.6 kBaud, and 64 bytes take 0.9 s
    /// there.
    pub const SLOWEST_MS: u32 = 2_000;

    pub const fn new(bytes: &'p [u8]) -> Option<Self> {
        match bytes.len() {
            1..=LONGEST_PACKET => Some(Self(bytes)),
            _ => None,
        }
    }
}

impl<B: Board> Tuned<B, Packets> {
    /// Sends one packet off, if the rules allow it and there is time left. [`Sending::gone`] waits for its end.
    pub fn send<'a>(
        self,
        rules: &Rules<'_>,
        airtime: &'a Airtime,
        Payload(payload): Payload<'_>,
    ) -> Result<Sending<'a, B, Packets>, Failed<B>> {
        let mut on_air = None;
        let held = self.held.step(|held| {
            held.confirm(State::Idle)?;
            let mut bytes = [0; 2 + LONGEST_PACKET];
            bytes[1] = payload.len() as u8;
            bytes[2..][..payload.len()].copy_from_slice(payload);
            held.chip.order(Strobe::FlushSent)?;
            held.chip.write_memory(&mut bytes[..2 + payload.len()])?;
            let permit = held.permit(rules, airtime)?;
            held.transmit(on_air.insert(permit))
        })?;
        Ok(Sending { held, on_air, mode: PhantomData })
    }
}

impl<B: Board> Sending<'_, B, Packets> {
    /// Waits until the packet is gone. Then the chip is silent, and [`Sending::stop`] gives it back for the next one.
    pub async fn gone(&mut self) -> Result<(), Trouble> {
        for _ in 0..Payload::SLOWEST_MS {
            self.held.chip.wait(POLL).await;
            if self.is_gone()? {
                return Ok(());
            }
        }
        Err(Trouble::Stuck)
    }

    /// The same for whoever waits in its own way. It may only ask once a millisecond is over since the order to send: the
    /// chip leaves for the air in less than that, so one that is idle after it has sent, or never will.
    pub fn is_gone(&mut self) -> Result<bool, Trouble> {
        // Nobody waits to see it send, because a look that comes late finds a short packet gone.
        match self.held.chip.state()? {
            // Idle comes first: only then is what is left in the memory not about to go. A module that lost its power halfway
            // is idle and empty too.
            Some(State::Idle) if self.held.chip.steady(Status::ToSend)? == 0 => {
                self.on_air = None;
                self.held.confirm(State::Idle)?;
                Ok(true)
            }
            Some(State::Idle | State::Underflow) => Err(Trouble::Stuck),
            _ => Ok(false),
        }
    }
}
