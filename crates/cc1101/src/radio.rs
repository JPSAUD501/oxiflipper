// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};

use embedded_hal::spi::ErrorKind;

use crate::chip::{Board, Chip, Doing, Front, Wiring};
use crate::registers::{Register, Registers, State, Status, Strobe, pin};
use crate::{Direct, Frequency, Packets, Path, Preset, Refusal, Rules};

/// The most bytes that a packet has. Its length goes before it and its strength and quality after, and the 64 are all
/// that the memory of the chip holds.
pub const LONGEST_PACKET: usize = 61;

/// How often the chip is asked whether a packet came or went.
const POLL: u32 = 1_000;
/// The slowest rate that the chip has is 0.6 kBaud, and 64 bytes take 0.9 s there.
const SENDING_POLLS: u32 = 2_000;

/// Why the chip did not do it. Whoever still holds a [`Receiving`] or a [`Sending`] then drops it, and the chip stops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// Nothing answers, or what answers forgets what it is told.
    Absent,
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

/// The chip, at rest: asleep, and cut off from the antenna. It is only ever anything else inside a [`Tuned`].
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

/// Awake for as long as this exists. When it is dropped the chip goes back to rest, wherever the job was.
struct Awake<'r, B: Board>(&'r mut Chip<B>);

impl<B: Board> Deref for Awake<'_, B> {
    type Target = Chip<B>;

    fn deref(&self) -> &Chip<B> {
        self.0
    }
}

impl<B: Board> DerefMut for Awake<'_, B> {
    fn deref_mut(&mut self) -> &mut Chip<B> {
        self.0
    }
}

impl<B: Board> Drop for Awake<'_, B> {
    fn drop(&mut self) {
        // Nobody is left to tell. Whoever uses the chip next starts with a reset, and finds out there.
        let _ = self.0.rest();
    }
}

impl<B: Board> Awake<'_, B> {
    async fn reset(&mut self) -> Result<(), Trouble> {
        self.wake().await?;
        self.order(Strobe::Reset)?;
        self.wake().await?;
        self.face(Doing::Nothing)
    }
}

impl<B: Board> Radio<B> {
    /// Says nothing to the chip yet. [`Radio::rest`] puts it to sleep, whatever it was doing before the device started.
    pub fn new(wiring: Wiring<B>, front: Front<B::Output>) -> Self {
        Self(Chip { wiring, front })
    }

    /// Stops the chip. A [`Tuned`] does it by itself, so this is for when nobody knows what the chip was doing.
    pub fn rest(&mut self) -> Result<(), Trouble> {
        self.0.rest()
    }

    /// Whether the chip is there and both ways to it work. Nothing goes on the air.
    pub async fn check(&mut self, data: &mut impl DataPin) -> Result<Identity, Trouble> {
        const POLLS: u32 = 100;
        let mut chip = Awake(&mut self.0);
        chip.reset().await?;
        let usual = Registers::RESET.get(Register::Sync1);
        for value in [!usual, usual] {
            chip.write(Register::Sync1, value)?;
            if chip.read(Register::Sync1)? != value {
                return Err(Trouble::Absent);
            }
        }
        for (setting, high) in [(pin::LOW, false), (pin::HIGH, true), (pin::LOW, false)] {
            chip.write(Register::Iocfg0, setting)?;
            let pull = if high { Pull::Down } else { Pull::Up };
            let mut polls = 0;
            while data.is_high(pull) != high {
                if polls == POLLS {
                    return Err(Trouble::DataPin);
                }
                polls += 1;
                chip.wait(POLL / 10).await;
            }
        }
        Ok(Identity { part: chip.status(Status::Part)?, version: chip.status(Status::Version)? })
    }

    /// Wakes the chip and readies it for one preset and one frequency. It is silent and hears nothing yet.
    pub async fn tune<M>(&mut self, preset: &Preset<M>, frequency: Frequency) -> Result<Tuned<'_, B, M>, Trouble> {
        let chip = Awake(&mut self.0);
        let mut held = Held { chip, frequency, shift: preset.shift(), isolated: false };
        held.ready(preset.registers(), preset.power()).await?;
        Ok(Tuned { held, mode: PhantomData })
    }
}

/// The chip with a preset and a frequency, silent. Dropping it puts the chip to sleep.
pub struct Tuned<'r, B: Board, M> {
    held: Held<'r, B>,
    mode: PhantomData<M>,
}

impl<'r, B: Board, M> Tuned<'r, B, M> {
    pub const fn frequency(&self) -> Frequency {
        self.held.frequency
    }

    /// Moves to another frequency, in about a millisecond. It takes the chip and gives it back, so that a job that is
    /// dropped halfway leaves no chip that is tuned to neither.
    pub async fn retune(mut self, frequency: Frequency) -> Result<Self, Trouble> {
        self.held.frequency = frequency;
        self.held.settle().await?;
        Ok(self)
    }

    /// Listens without the antenna from here on, so that only a sender right next to the device is heard. It is how the
    /// frequency analyzer finds the remote in the person's hand. A module has no such switch, and hears as always.
    pub fn isolate(mut self) -> Self {
        self.held.isolated = true;
        self
    }

    /// Listens until what this gives is dropped.
    pub async fn receive(&mut self) -> Result<Receiving<'_, 'r, B, M>, Trouble> {
        Ok(Receiving { active: self.held.listen().await?, mode: PhantomData })
    }
}

/// What a [`Tuned`] is without its kind of preset, so that the device has this code once and not once for each.
struct Held<'r, B: Board> {
    chip: Awake<'r, B>,
    frequency: Frequency,
    /// How far the preset moves the signal from there.
    shift: i32,
    isolated: bool,
}

impl<'r, B: Board> Held<'r, B> {
    async fn ready(&mut self, registers: &Registers, power: &[u8; 8]) -> Result<(), Trouble> {
        self.chip.reset().await?;
        for (register, value) in registers.changes() {
            self.chip.write(register, value)?;
        }
        self.chip.write_power(power)?;
        self.settle().await
    }

    async fn settle(&mut self) -> Result<(), Trouble> {
        const TRIES: u32 = 3;
        let [_, high, middle, low] = self.frequency.word().to_be_bytes();
        for (register, value) in [(Register::Freq2, high), (Register::Freq1, middle), (Register::Freq0, low)] {
            self.chip.write(register, value)?;
        }
        for _ in 0..TRIES {
            self.chip.order(Strobe::Calibrate)?;
            self.chip.reach(State::Idle).await?;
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

    async fn listen(&mut self) -> Result<Active<'_, 'r, B>, Trouble> {
        self.confirm(State::Idle)?;
        self.chip.order(Strobe::FlushReceived)?;
        let path = if self.isolated { Path::Isolated } else { self.frequency.path() };
        let active = self.start(Doing::Listening(path), Strobe::Receive)?;
        active.0.chip.reach_listening().await?;
        active.0.confirm_tuned()?;
        Ok(active)
    }

    /// The rules agree with what the chip is about to do. The frequency that the person chose has to be allowed, and so
    /// has the one that the preset moves the signal to.
    fn permit(&mut self, rules: &Rules<'_>) -> Result<Permit, Trouble> {
        rules.check(self.frequency)?;
        rules.allow(self.frequency.moved(self.shift))?;
        self.confirm(State::Idle)?;
        Ok(Permit)
    }

    fn transmit(&mut self, Permit: Permit) -> Result<Active<'_, 'r, B>, Trouble> {
        self.start(Doing::Sending(self.frequency.path()), Strobe::Send)
    }

    /// Only gives the order. How to see that it was followed depends on what it is.
    fn start(&mut self, doing: Doing, strobe: Strobe) -> Result<Active<'_, 'r, B>, Trouble> {
        let active = Active(self);
        let chip = &mut active.0.chip;
        // Before the signal, so that it finds its filter and its amplifier ready.
        chip.face(doing)?;
        chip.order(strobe)?;
        Ok(active)
    }
}

/// Good for one signal, and only [`Held::permit`] makes one.
struct Permit;

/// On the air or listening. Dropping it leaves the chip idle.
struct Active<'t, 'r, B: Board>(&'t mut Held<'r, B>);

impl<B: Board> Drop for Active<'_, '_, B> {
    fn drop(&mut self) {
        // `confirm` finds a chip that did not stop, and rest resets it.
        let _ = self.0.chip.halt();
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
pub struct Receiving<'t, 'r, B: Board, M> {
    active: Active<'t, 'r, B>,
    mode: PhantomData<M>,
}

impl<B: Board, M> Receiving<'_, '_, B, M> {
    /// About one in ten thousand of these is wrong (errata), so nothing should hang on a single one.
    pub fn strength(&mut self) -> Result<Strength, Trouble> {
        self.active.0.chip.status(Status::Strength).map(|byte| Strength(byte as i8))
    }

    /// How well the bits can be told apart (LQI), up to 127. Lower is better, and it only compares within one preset.
    pub fn quality(&mut self) -> Result<u8, Trouble> {
        self.active.0.chip.status(Status::Quality).map(|byte| byte & !INTACT)
    }
}

impl<B: Board> Receiving<'_, '_, B, Direct> {
    /// Whether the chip still listens. A module that lost its power only goes quiet, and nothing else tells.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        self.active.0.confirm(State::Receiving)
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

impl<B: Board> Receiving<'_, '_, B, Packets> {
    /// Waits for the next packet and puts it at the start of `buffer`. One whose checksum is wrong is passed over. The
    /// chip listens again before this returns. Dropping it halfway loses nothing: a packet is read all at once.
    pub async fn next(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Received, Trouble> {
        let held = &mut *self.active.0;
        loop {
            match held.chip.state()? {
                // The chip goes idle by itself when a packet ends, and before that nothing may be read: the errata has
                // the last byte come twice.
                Some(State::Idle | State::Overflow) => {
                    let received = take(&mut held.chip, buffer)?;
                    held.chip.order(Strobe::FlushReceived)?;
                    held.confirm(State::Idle)?;
                    held.chip.order(Strobe::Receive)?;
                    if let Some(received) = received {
                        return Ok(received);
                    }
                }
                // It calibrated after the last packet, and without a frequency it hears nothing more.
                Some(State::Receiving) if !held.chip.holds()? => return Err(Trouble::NoLock),
                _ => {}
            }
            held.chip.wait(POLL).await;
        }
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

/// The chip is on the air, and sends what the data pin says. It says nothing on its own: with OOK a low pin is silence,
/// but with the others there is a carrier from the start.
///
/// The pin is the processor's from when this exists until it is dropped. Before and after, the chip drives it.
#[must_use = "it stops when this is dropped"]
pub struct Sending<'t, 'r, B: Board>(Active<'t, 'r, B>);

impl<B: Board> Sending<'_, '_, B> {
    /// Whether the chip still sends. A module that lost its power only goes quiet, and nothing else tells.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        self.0.0.confirm(State::Sending)
    }
}

impl<'r, B: Board> Tuned<'r, B, Direct> {
    /// Goes on the air until what this gives is dropped, if the rules allow it.
    pub async fn send(&mut self, rules: &Rules<'_>) -> Result<Sending<'_, 'r, B>, Trouble> {
        let permit = self.held.permit(rules)?;
        let active = self.held.transmit(permit)?;
        active.0.chip.reach(State::Sending).await?;
        active.0.confirm_tuned()?;
        Ok(Sending(active))
    }
}

/// What fits in a packet, from one byte to [`LONGEST_PACKET`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Payload<'p>(&'p [u8]);

impl<'p> Payload<'p> {
    pub const fn new(bytes: &'p [u8]) -> Option<Self> {
        match bytes.len() {
            1..=LONGEST_PACKET => Some(Self(bytes)),
            _ => None,
        }
    }
}

impl<B: Board> Tuned<'_, B, Packets> {
    /// Sends one packet, if the rules allow it, and comes back when it is gone.
    pub async fn send(&mut self, rules: &Rules<'_>, payload: Payload<'_>) -> Result<(), Trouble> {
        let permit = self.held.permit(rules)?;
        let Payload(payload) = payload;
        let mut bytes = [0; 2 + LONGEST_PACKET];
        bytes[1] = payload.len() as u8;
        bytes[2..][..payload.len()].copy_from_slice(payload);
        self.held.chip.order(Strobe::FlushSent)?;
        self.held.chip.write_memory(&mut bytes[..2 + payload.len()])?;

        let active = self.held.transmit(permit)?;
        for _ in 0..SENDING_POLLS {
            // The chip leaves for the air in less than this, so one that is idle after it has sent, or never will.
            active.0.chip.wait(POLL).await;
            // Nobody waits to see it send, because a look that comes late finds a short packet gone.
            match active.0.chip.state()? {
                // Idle comes first: only then is what is left in the memory not about to go. A module that lost its power
                // halfway is idle and empty too.
                Some(State::Idle) if active.0.chip.steady(Status::ToSend)? == 0 => {
                    return active.0.confirm(State::Idle);
                }
                Some(State::Idle | State::Underflow) => break,
                _ => {}
            }
        }
        Err(Trouble::Stuck)
    }
}
