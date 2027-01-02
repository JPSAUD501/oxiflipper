// SPDX-License-Identifier: GPL-3.0-only

use crate::airtime::{Airtime, OnAir};
use crate::chip::{Board, Chip, Facing};
use crate::power::within;
use crate::preset::Settings;
use crate::registers::{Register, Registers, State, Status, Strobe};
use crate::{Direct, Frequency, Packets, Path, Preset, Refusal, Rules, Station};

/// The most bytes that a packet has. Its length goes before it and its strength and quality after, and the 64 are all
/// that the memory of the chip holds.
pub const LONGEST_PACKET: usize = 61;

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
    /// It answers, and did not get where it had to in the time that the data sheet gives. Or it was asked for something
    /// that it was not told to do.
    Stuck,
    /// It cannot hold this frequency.
    NoLock,
    Refused(Refusal),
}

impl Trouble {
    /// For a log.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Stranger { .. } => "a stranger",
            Self::DataPin => "the data pin",
            Self::Stuck => "stuck",
            Self::NoLock => "no lock",
            Self::Refused(_) => "refused",
        }
    }
}

impl From<Refusal> for Trouble {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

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

/// A packet that came, with its checksum right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Received {
    pub length: usize,
    pub strength: Strength,
    /// How well the bits could be told apart (LQI), up to 127. Lower is better, and it only compares within one preset.
    pub quality: u8,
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

/// The chip, for whoever asks it for one thing after another, in any order. Each call goes there from whatever the chip
/// was doing, in as few steps as that takes: another frequency alone costs a millisecond, and another preset two.
///
/// When a step fails, or the chip does not do any more what it was told, it goes to rest: asleep, and cut off from the
/// antenna. The next call starts from nothing, so a module that was pulled out and put back needs nobody who knows about
/// it. It also goes to rest when this is dropped.
pub struct Radio<'a, B: Board> {
    chip: Chip<B>,
    doing: Doing,
    at: Place,
    /// The way to the antenna from the next tuning on, where it is not the one of the frequency.
    through: Option<Path>,
    /// The way to the antenna now.
    path: Path,
    /// There for as long as something is on the air. The chip is silent before it goes.
    on_air: Option<OnAir<'a>>,
}

/// Where it was tuned last, also when the chip has forgotten it since.
#[derive(Clone, Copy)]
struct Place {
    settings: Settings,
    /// None when it was nowhere yet.
    frequency: Option<Frequency>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Doing {
    Resting,
    /// It has the preset and the frequency, and hears nothing.
    Silent,
    /// The data pin follows what it hears.
    Listening,
    WaitingForPackets,
    /// What the data pin says goes out, and nothing on its own: with OOK a low pin is silence, but with the others there
    /// is a carrier from the start. The pin is the processor's from when it sends until it is told something else. Before
    /// and after, the chip drives it.
    Sending,
    SendingPacket,
}

impl<'a, B: Board> Radio<'a, B> {
    /// Says nothing to the chip yet. [`stop_whatever`](Self::stop_whatever) puts it to sleep, whatever it was doing before
    /// the device started.
    pub const fn new(board: B) -> Self {
        let at = Place { frequency: None, ..ANYWHERE };
        Self { chip: Chip::new(board), doing: Doing::Resting, at, through: None, path: Path::Isolated, on_air: None }
    }

    /// For when nobody knows what the chip was doing. All else here stops it by itself.
    pub fn stop_whatever(&mut self) -> Result<(), Trouble> {
        self.chip.rest()
    }

    /// Stops whatever it does, and puts the chip to sleep.
    pub fn rest(&mut self) {
        self.doing = Doing::Resting;
        if self.chip.is_awake() {
            // Nobody is told when that fails. The next call starts with a reset, and finds out there.
            let _ = self.chip.rest();
        }
        self.on_air = None;
    }

    /// A chip that is in trouble rests.
    fn or_rest<T>(&mut self, answer: Result<T, Trouble>) -> Result<T, Trouble> {
        if answer.is_err() {
            self.rest();
        }
        answer
    }

    /// Whether the chip is there and both ways to it work. Nothing goes on the air, and it rests before and after.
    pub fn check(&mut self, data: &mut impl DataPin) -> Result<Identity, Trouble> {
        self.rest();
        let found = self.identify(data);
        self.rest();
        found
    }

    fn identify(&mut self, data: &mut impl DataPin) -> Result<Identity, Trouble> {
        let chip = &mut self.chip;
        chip.reset()?;
        let usual = Registers::RESET.get(Register::Sync1);
        for value in [!usual, usual] {
            chip.write(Register::Sync1, value)?;
            let read = chip.read(Register::Sync1)?;
            if read != value {
                return Err(Trouble::Stranger { written: value, read });
            }
        }
        chip.leads_to(|is_high| data.is_high(if is_high { Pull::Down } else { Pull::Up }) == is_high)?;
        Ok(Identity { part: chip.status(Status::Part)?, version: chip.status(Status::Version)? })
    }

    /// Whether the chip is there and can be tuned, which one does that remembers what it is told and holds a frequency.
    /// It rests after that, and does not forget where it was tuned.
    pub fn answers(&mut self) -> bool {
        self.rest();
        let before = core::mem::replace(&mut self.at, ANYWHERE);
        let answers = self.go(None).is_ok();
        self.rest();
        self.at = before;
        answers
    }

    /// Hears and sends from the next tuning on over this path, and not over the one that the frequency has. It is for who
    /// tests the paths, because over a wrong one very little is heard and goes out.
    pub fn through(&mut self, path: Option<Path>) {
        self.through = path;
    }

    /// Where it was tuned last for a signal.
    pub fn frequency(&self) -> Option<Frequency> {
        self.at.frequency.filter(|_| !self.at.settings.are_for_packets())
    }

    /// Whether it was tuned with this preset last.
    pub fn has<M>(&self, preset: &Preset<M>) -> bool {
        self.at.frequency.is_some() && self.at.settings == *preset.settings()
    }

    /// Goes there and is silent. The chip is asked whether it got there, also when it was there already.
    pub fn tune<M>(&mut self, to: &Station<M>) -> Result<(), Trouble> {
        self.tune_to(to.preset.settings(), to.frequency, to.isolated)
    }

    fn tune_to(&mut self, settings: &Settings, frequency: Frequency, is_isolated: bool) -> Result<(), Trouble> {
        self.path = self.path_to(frequency, is_isolated);
        if self.at.settings == *settings {
            let gone = self.go(Some(frequency));
            return self.or_rest(gone);
        }
        self.rest();
        self.at = Place { settings: *settings, frequency: Some(frequency) };
        let gone = self.go(None);
        self.or_rest(gone)
    }

    fn path_to(&self, frequency: Frequency, is_isolated: bool) -> Path {
        if is_isolated { Path::Isolated } else { self.through.unwrap_or(frequency.path()) }
    }

    /// Goes to another frequency, or where it was last. A chip that kept its preset gets there in about a millisecond, and
    /// one that forgot what it knew takes it all again.
    fn go(&mut self, frequency: Option<Frequency>) -> Result<(), Trouble> {
        if self.doing != Doing::Resting {
            if self.stop().is_ok() && self.retune(frequency).is_ok() {
                return Ok(());
            }
            self.rest();
        }
        self.at.frequency = frequency.or(self.at.frequency);
        self.chip.reset()?;
        for (register, value) in self.at.settings.registers.changes() {
            self.chip.write(register, value)?;
        }
        self.chip.write_power(&self.at.settings.power)?;
        self.settle()
    }

    fn retune(&mut self, frequency: Option<Frequency>) -> Result<(), Trouble> {
        self.confirm_state(State::Idle)?;
        self.at.frequency = frequency.or(self.at.frequency);
        self.settle()
    }

    fn word(&self) -> u32 {
        self.at.frequency.map_or(0, Frequency::word)
    }

    fn settle(&mut self) -> Result<(), Trouble> {
        const TRIES: u32 = 3;
        let [_, bytes @ ..] = self.word().to_be_bytes();
        for (register, value) in FREQUENCY.into_iter().zip(bytes) {
            self.chip.write(register, value)?;
        }
        for _ in 0..TRIES {
            self.chip.order(Strobe::Calibrate)?;
            self.chip.reach(State::Idle)?;
            if self.chip.holds()? {
                self.doing = Doing::Silent;
                return Ok(());
            }
        }
        Err(Trouble::NoLock)
    }

    /// The chip still knows its frequency and holds it. A module can lose its power and come back as if nothing was, and
    /// then it is tuned to 800 MHz. And most presets have the chip calibrate again on its way to each signal.
    fn confirm_tuned(&mut self) -> Result<(), Trouble> {
        let mut word = 0;
        for register in FREQUENCY {
            word = word << 8 | u32::from(self.chip.read(register)?);
        }
        if word != self.word() {
            return Err(Trouble::Absent);
        }
        if self.chip.holds()? { Ok(()) } else { Err(Trouble::NoLock) }
    }

    fn confirm_state(&mut self, state: State) -> Result<(), Trouble> {
        self.confirm_tuned()?;
        if self.chip.state()? == state { Ok(()) } else { Err(Trouble::Stuck) }
    }

    /// Silent where it was tuned last, and asked whether it still is.
    fn be_ready(&mut self) -> Result<(), Trouble> {
        if self.at.frequency.is_none() {
            return Err(Trouble::Stuck);
        }
        if self.doing != Doing::Silent {
            self.go(None)?;
        }
        self.confirm_state(State::Idle)
    }

    /// Back to silence where it is. A chip that rests goes on with that.
    pub fn stop(&mut self) -> Result<(), Trouble> {
        if matches!(self.doing, Doing::Resting | Doing::Silent) {
            return Ok(());
        }
        let halted = self.chip.halt();
        self.doing = Doing::Silent;
        let halted = self.or_rest(halted);
        self.on_air = None;
        halted
    }

    /// Listens where it was tuned last, or goes on with it. With a preset for packets it waits for those.
    pub fn listen(&mut self) -> Result<(), Trouble> {
        if matches!(self.doing, Doing::Listening | Doing::WaitingForPackets) {
            return Ok(());
        }
        let done = self.start_to_listen();
        self.or_rest(done)
    }

    fn start_to_listen(&mut self) -> Result<(), Trouble> {
        self.be_ready()?;
        self.chip.order(Strobe::FlushReceived)?;
        self.start(Facing::Listening(self.path), Strobe::Receive)?;
        self.chip.reach(State::Receiving)?;
        self.confirm_tuned()?;
        self.doing = if self.at.settings.are_for_packets() { Doing::WaitingForPackets } else { Doing::Listening };
        Ok(())
    }

    /// Goes there and waits for packets, or goes on with it.
    pub fn wait_at(&mut self, to: &Station<Packets>) -> Result<(), Trouble> {
        let is_there = self.doing == Doing::WaitingForPackets
            && self.at.settings == *to.preset.settings()
            && self.at.frequency == Some(to.frequency)
            && self.path == self.path_to(to.frequency, to.isolated);
        if !is_there {
            self.tune(to)?;
        }
        self.listen()
    }

    /// Only gives the order. How to see that it was followed depends on what it is.
    fn start(&mut self, facing: Facing, strobe: Strobe) -> Result<(), Trouble> {
        // Before the signal, so that it finds its filter and its amplifier ready.
        self.chip.face(facing)?;
        self.chip.order(strobe)
    }

    /// Goes on the air until it is asked for something else, if the rules allow it and there is time left. The data pin is
    /// the processor's from when this returns, and has to be let go before the next call.
    pub fn send(&mut self, rules: &Rules<'_>, airtime: &'a Airtime) -> Result<(), Trouble> {
        let sent = self.go_on_air(rules, airtime, None);
        self.or_rest(sent)
    }

    /// Sends one packet off, if the rules allow it and there is time left. [`is_gone`](Self::is_gone) says when it is over.
    pub fn send_packet(
        &mut self,
        rules: &Rules<'_>,
        airtime: &'a Airtime,
        payload: Payload<'_>,
    ) -> Result<(), Trouble> {
        let sent = self.go_on_air(rules, airtime, Some(payload));
        self.or_rest(sent)
    }

    fn go_on_air(
        &mut self,
        rules: &Rules<'_>,
        airtime: &'a Airtime,
        payload: Option<Payload<'_>>,
    ) -> Result<(), Trouble> {
        // A preset for packets has nothing to do with the data pin, and one for signals sends no packet.
        if self.at.settings.are_for_packets() != payload.is_some() {
            return Err(Trouble::Stuck);
        }
        self.be_ready()?;
        if let Some(payload) = payload {
            self.load(payload)?;
        }
        let on_air = self.permit(rules, airtime)?;
        self.transmit(on_air)?;
        self.doing = if payload.is_some() {
            Doing::SendingPacket
        } else {
            self.chip.reach(State::Sending)?;
            self.confirm_tuned()?;
            Doing::Sending
        };
        Ok(())
    }

    fn load(&mut self, Payload(payload): Payload<'_>) -> Result<(), Trouble> {
        let mut bytes = [0; 2 + LONGEST_PACKET];
        bytes[1] = payload.len() as u8;
        bytes[2..][..payload.len()].copy_from_slice(payload);
        self.chip.order(Strobe::FlushSent)?;
        self.chip.write_memory(&mut bytes[..2 + payload.len()])
    }

    /// The rules agree with what the chip is about to do. The frequency that the person chose has to be allowed, and so
    /// has the one that the preset moves the signal to. The chip gets as much power as both allow.
    fn permit(&mut self, rules: &Rules<'_>, airtime: &'a Airtime) -> Result<OnAir<'a>, Trouble> {
        let Place { settings, frequency } = &self.at;
        let frequency = frequency.ok_or(Trouble::Stuck)?;
        let mut power = settings.power;
        for hertz in [frequency.hertz(), frequency.moved(settings.shift())] {
            if let Some(band) = rules.band(hertz)? {
                let has_amplifier = self.chip.has_amplifier();
                power = within(&power, band.power, has_amplifier, frequency).ok_or(Refusal::OutsideBands)?;
            }
        }
        // Each time, because the last signal may have been in another band.
        self.chip.write_power(&power)?;
        Ok(airtime.begin(rules, frequency)?)
    }

    /// The only way onto the air. The time runs from before the order until the chip is silent again.
    fn transmit(&mut self, on_air: OnAir<'a>) -> Result<(), Trouble> {
        self.on_air = Some(on_air);
        self.start(Facing::Sending(self.path), Strobe::Send)
    }

    /// Whether it still sends a signal, and still may. A module that lost its power only goes quiet, and the time of the
    /// band can end in the middle of a signal. Nothing else tells, so whoever sends asks a few times a second. It does not
    /// go to rest by itself here, because the pin has to be let go first.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        if self.doing != Doing::Sending {
            return Err(Trouble::Stuck);
        }
        if let Some(on_air) = &mut self.on_air {
            on_air.confirm()?;
        }
        self.confirm_state(State::Sending)
    }

    /// `None` when it does not listen to a signal, or does not any more. About one in ten thousand of these is wrong
    /// (errata), so nothing should hang on a single one.
    pub fn strength(&mut self) -> Option<Strength> {
        if self.doing != Doing::Listening {
            return None;
        }
        let strength = self.confirm_state(State::Receiving).and_then(|()| self.chip.status(Status::Strength));
        self.or_rest(strength).ok().map(|byte| Strength(byte as i8))
    }

    /// Whether a packet came, while it waits for them. It goes to the start of `buffer`, and the chip listens again before
    /// this returns. One whose checksum is wrong is passed over. One look each millisecond is enough.
    ///
    /// Nothing means that the chip does listen, so whoever goes on asking does not wait for one that never will.
    pub fn look(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
        if self.doing != Doing::WaitingForPackets {
            return Err(Trouble::Stuck);
        }
        let received = self.take(buffer);
        self.or_rest(received)
    }

    fn take(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
        match self.chip.state()? {
            // The chip goes idle by itself when a packet ends, and before that nothing may be read: the errata has the last
            // byte come twice.
            State::Idle | State::Overflow => {
                let received = self.read_packet(buffer)?;
                self.chip.order(Strobe::FlushReceived)?;
                self.confirm_state(State::Idle)?;
                self.chip.order(Strobe::Receive)?;
                if received.is_none() {
                    self.chip.reach(State::Receiving)?;
                }
                Ok(received)
            }
            // It calibrated after the last packet, and without a frequency it hears nothing more.
            State::Receiving if !self.chip.holds()? => Err(Trouble::NoLock),
            State::Receiving => Ok(None),
            _ => self.chip.reach(State::Receiving).map(|()| None),
        }
    }

    fn read_packet(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
        let mut bytes = [0; 1 + 1 + LONGEST_PACKET + 2];
        let waiting = usize::from(self.chip.steady(Status::Received)?);
        let Some(bytes) = bytes.get_mut(..=waiting) else { return Ok(None) };
        self.chip.read_memory(bytes)?;
        let [_, length, ref payload @ .., strength, quality] = *bytes else { return Ok(None) };
        if payload.is_empty() || payload.len() != usize::from(length) || quality & INTACT == 0 {
            return Ok(None);
        }
        buffer[..payload.len()].copy_from_slice(payload);
        Ok(Some(Received { length: payload.len(), strength: Strength(strength as i8), quality: quality & !INTACT }))
    }

    /// Whether a packet is on its way in, or waits to be read, and to send now would cut it. It says so from the first byte
    /// after the sync word.
    pub fn is_hearing(&mut self) -> Result<bool, Trouble> {
        if self.doing != Doing::WaitingForPackets {
            return Ok(false);
        }
        let waiting = self.chip.steady(Status::Received);
        Ok(self.or_rest(waiting)? > 0)
    }

    /// Whether the packet is out, and the chip silent. One that sends nothing has nothing left to send.
    ///
    /// It may only be asked once a millisecond is over since the order to send: the chip leaves for the air in less than
    /// that, so one that is idle after it has sent, or never will.
    pub fn is_gone(&mut self) -> Result<bool, Trouble> {
        if self.doing != Doing::SendingPacket {
            return Ok(true);
        }
        let is_gone = self.look_after();
        self.or_rest(is_gone)
    }

    fn look_after(&mut self) -> Result<bool, Trouble> {
        // Nobody waits to see it send, because a look that comes late finds a short packet gone.
        match self.chip.state()? {
            // Idle comes first: only then is what is left in the memory not about to go. A module that lost its power halfway
            // is idle and empty too.
            State::Idle if self.chip.steady(Status::ToSend)? == 0 => {
                self.on_air = None;
                self.confirm_state(State::Idle)?;
                Ok(true)
            }
            State::Idle | State::Underflow => Err(Trouble::Stuck),
            _ => Ok(false),
        }
    }
}

impl<B: Board> Drop for Radio<'_, B> {
    fn drop(&mut self) {
        self.rest();
    }
}

const FREQUENCY: [Register; 3] = [Register::Freq2, Register::Freq1, Register::Freq0];

/// A chip that is there can do this.
const ANYWHERE: Place = Place { settings: *Preset::<Direct>::AM650.settings(), frequency: Frequency::new(433_920_000) };
