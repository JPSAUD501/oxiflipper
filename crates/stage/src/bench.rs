// SPDX-License-Identifier: GPL-3.0-only

//! The hardware as an app sees it, with nothing behind it. A test or a scene says what comes and what is plugged in, and
//! asks afterwards what the app did. Who may begin what, and what ends it, is as on the device. The files that an app
//! gives to a part are not opened here.

mod cards;
mod computer;
mod infrared;
mod nfc;
mod pins;
mod subghz;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::RangeInclusive,
};

use oxiflipper_kit::{
    Ban, BitShape, Bluetooth, By, ContactKey, ContactKeys, Drive, Ending, Hardware, I2c, Infrared, Lasts, Leaves,
    Nature, News, Nfc, NfcCard, OneWire, Part, Pin, Pins, Power, Pull, Refusal, Reply, Rfid, Right, Rights, Serial,
    SerialPort, Spi, SubGhz, Technology, Terminal, Tuning, Usb,
    hid::Report,
    infrared::Message,
    rfid,
    signal::{Carrier, Level, Pulse},
    subghz::{Code, Strength},
};

/// How long something takes that says nothing of its time.
const A_WHILE: u32 = 100;

pub struct Bench {
    /// What something else on the device has right now.
    pub taken: HashMap<Part, By>,
    /// Whether the radio on top is plugged in.
    pub has_radio: bool,
    /// Where one may send, in Hz.
    pub region: Vec<RangeInclusive<u32>>,
    /// How loud it is on a frequency.
    pub strength: fn(u32) -> Strength,
    /// What a card or a chip says when it is asked this. None is that it says nothing.
    pub answers: Answers,
    /// The voltage on a pin. Without one here it is 0.
    pub millivolts: HashMap<Pin, u16>,
    /// The numbers of the chips on the one wire.
    pub chips: Vec<[u8; 8]>,
    /// Whether the person turned on the pins for debugging.
    pub is_debugging: bool,
    /// Whether the 5 V were on before the app opened.
    pub has_power: bool,
    pub(crate) named: Rights,
    /// The key that the app hears of right now `sends` on the picture.
    pub(crate) has_key: bool,
    is_locked: bool,
    uses: HashMap<Part, Use>,
    /// What something outside puts on a pin.
    levels: HashMap<Pin, Level>,
    pins: HashMap<Pin, PinUse>,
    /// Those that are open, and whether the app also talks there.
    ports: HashMap<SerialPort, bool>,
    /// The parts that have a computer or a phone at the other end.
    connected: HashSet<Part>,
    is_sampling: bool,
    news: VecDeque<News<'static>>,
    /// What will come at these times.
    later: Vec<(u32, News<'static>)>,
    now: u32,
    done: Vec<Done>,
}

/// What a pin is for.
#[derive(Clone, Copy)]
struct PinUse {
    by: Part,
    does: PinDoes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinDoes {
    Watches(Pull),
    Hears(Pull),
    Drives(Level),
    /// A bus has it. The device drives it, or only pulls it low.
    Bus {
        is_driven: bool,
    },
}

/// Something that the app did.
#[derive(Clone, PartialEq, Debug)]
pub struct Done {
    /// In milliseconds, since the app opened.
    pub at: u32,
    pub act: Act,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// It listens from now on.
    Listens(Part),
    /// What began with a key is over, whoever ended it.
    Ends(Part),
    Infrared(Message, Lasts),
    /// Marks and pauses that no protocol made, on this carrier.
    Raw(Part, Carrier, Vec<Pulse>, Lasts),
    Code(Code, Tuning, Lasts),
    Pulses(Vec<Pulse>, Tuning, Lasts),
    Packet(Vec<u8>, Tuning),
    /// It sends, writes or is what is in this file.
    File(Part, String),
    /// It keeps what it read in this file.
    Saves(Part, String),
    TalksTo(Technology),
    /// What it said to a card or a chip, whatever the answer was.
    Says(Part, Vec<u8>),
    IsCard(NfcCard),
    /// What it told a reader that asked.
    Answers(Vec<u8>),
    /// It keeps the field on.
    HoldsField(Part),
    IsTag(rfid::Card),
    WritesTag(rfid::Card),
    WritesBlocks(Vec<u32>),
    IsKey(ContactKey),
    WritesKey(ContactKey),
    /// It is a keyboard, a serial port, or something of its own. A disk is an [`Act::File`].
    IsDevice(Part),
    Presses(Part, Report),
    /// To this channel.
    Sends(Part, u8, Vec<u8>),
    /// What it told the computer that asked. None is that it does not know it.
    AnswersRequest(Option<Vec<u8>>),
    Drives(Pin, Drive, Level),
    Sets(Pin, Level),
    PinPulses(Pin, Vec<Pulse>, Lasts),
    Bits(Pin, BitShape, Vec<u8>),
    /// How often in a second, and for which part of the time it is high, in millionths.
    Wave(Pin, u32, u32),
    SoundOn(Pin),
    TurnsPowerOn,
    Prints(String),
}

/// What an app does with one part.
#[derive(Clone, Copy, Default)]
struct Use {
    listens: Option<Hears>,
    begun: Option<Begun>,
    /// See [`Hardware::keep_sending`].
    keeps: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hears {
    Signals,
    Raw,
    Packets,
    /// Cards, or keys.
    Cards,
    Field,
    Pins,
    Bus,
    Commands,
}

/// What is asked, by which part, and the answer.
pub type Answers = Box<dyn FnMut(Part, &[u8]) -> Option<Vec<u8>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// It sends, writes, or is something.
    Works,
    /// The app talks to a card.
    Talks,
    /// The app answers a reader.
    Answers,
    Controls,
    Serial,
    /// Something that only the app knows.
    Own,
    /// The app drives pins.
    Drives,
    Power,
}

/// What a key began.
#[derive(Clone, Copy)]
struct Begun {
    nature: Nature,
    does: Does,
    lasts: Lasts,
    until: Option<u32>,
}

/// The bench in the hands of the app.
pub(crate) struct Tools<'a> {
    pub bench: &'a mut Bench,
    /// The rights that the person gave.
    pub given: Rights,
    /// In milliseconds, since the app opened.
    pub now: u32,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            taken: HashMap::new(),
            has_radio: false,
            region: vec![433_050_000..=434_790_000, 868_000_000..=868_600_000, 915_000_000..=928_000_000],
            strength: |_| Strength(-1000),
            answers: Box::new(|_, _| None),
            millivolts: HashMap::new(),
            chips: Vec::new(),
            is_debugging: false,
            has_power: false,
            levels: HashMap::new(),
            pins: HashMap::new(),
            ports: HashMap::new(),
            connected: HashSet::new(),
            is_sampling: false,
            later: Vec::new(),
            now: 0,
            named: Rights::NONE,
            has_key: false,
            is_locked: false,
            uses: HashMap::new(),
            news: VecDeque::new(),
            done: Vec::new(),
        }
    }
}

impl Bench {
    pub(crate) fn done(&self) -> &[Done] {
        &self.done
    }

    pub(crate) fn uses(&self, part: Part) -> bool {
        self.uses.get(&part).is_some_and(|with| with.listens.is_some() || with.begun.is_some() || with.keeps)
    }

    /// How long that lasts which the person has to see and can stop with Back.
    pub(crate) fn sending(&self) -> Option<Lasts> {
        let of = |with: &Use| {
            let sends = with.begun.filter(|begun| begun.nature == Nature::Sends).map(|begun| begun.lasts);
            if with.keeps { Some(Lasts::UntilStopped) } else { sends }
        };
        // What is held goes out alone.
        self.uses.values().filter_map(of).max_by_key(|lasts| *lasts != Lasts::WhileHeld)
    }

    pub(crate) fn next(&mut self) -> Option<News<'static>> {
        if self.is_locked && !self.news.iter().any(|news| matches!(news, News::Ended(..) | News::Lost(..))) {
            return None;
        }
        self.news.pop_front()
    }

    pub(crate) fn go_on(&mut self, is_locked: bool, now: u32) {
        if is_locked && !self.is_locked {
            self.leave(Leaves::Lock, now);
        }
        (self.is_locked, self.now) = (is_locked, now);
        let (due, later) = std::mem::take(&mut self.later).into_iter().partition(|(then, _)| now >= *then);
        self.later = later;
        self.news.extend(due.into_iter().map(|(_, news): (u32, _)| news));
        let is_over = |begun: &Begun| begun.until.is_some_and(|until| now >= until);
        for part in self.parts(|with| with.begun.as_ref().is_some_and(is_over)) {
            self.end(part, now);
            self.news.push_back(News::Ended(part, Ending::Whole));
        }
    }

    /// The person does something that ends what they have to watch.
    pub(crate) fn leave(&mut self, how: Leaves, now: u32) {
        let ends = |with: &Use| {
            with.keeps && Nature::Sends.ends_with(how) || with.begun.is_some_and(|begun| begun.nature.ends_with(how))
        };
        for part in self.parts(ends) {
            let begun = self.uses.get(&part).and_then(|with| with.begun);
            let is_up = how == Leaves::Back && begun.is_some_and(|begun| begun.lasts == Lasts::WhileHeld);
            self.end(part, now);
            if let Some(with) = self.uses.get_mut(&part) {
                with.keeps = false;
            }
            self.news.push_back(News::Ended(part, if is_up { Ending::Whole } else { Ending::Stopped }));
        }
    }

    /// The app closed.
    pub(crate) fn give_back(&mut self, now: u32) {
        self.parts(|_| true).into_iter().for_each(|part| self.drop(part, now));
        self.news.clear();
    }

    fn does(&self, part: Part, does: Does) -> bool {
        self.uses.get(&part).and_then(|with| with.begun).is_some_and(|begun| begun.does == does)
    }

    /// Says this to what is there, and gives its answer.
    fn ask(&mut self, part: Part, say: &[u8], now: u32) -> Option<Vec<u8>> {
        self.log(now, Act::Says(part, say.to_vec()));
        (self.answers)(part, say)
    }

    /// Whether the app hears of it. What is over is over.
    pub(crate) fn takes(&mut self, news: &News<'_>, now: u32) -> bool {
        let hears = |part| {
            let with = self.uses.get(&part)?;
            let is_deaf = with.begun.is_some_and(|begun| begun.nature == Nature::Sends) || self.is_locked;
            with.listens.filter(|_| !is_deaf)
        };
        match *news {
            News::Infrared(_) => hears(Part::Infrared) == Some(Hears::Signals),
            News::Pulses(part, _) => hears(part) == Some(Hears::Raw),
            News::Code(..) => hears(Part::SubGhz) == Some(Hears::Signals),
            News::Packet(..) => hears(Part::SubGhz) == Some(Hears::Packets),
            News::Card(_) => hears(Part::Nfc) == Some(Hears::Cards) || self.does(Part::Nfc, Does::Talks),
            News::Gone(part) => hears(part) == Some(Hears::Cards) || self.does(part, Does::Talks),
            News::Asked(_) => self.does(Part::Nfc, Does::Answers),
            News::Field(part, _) => hears(part) == Some(Hears::Field),
            News::Tag(_) => hears(Part::Rfid) == Some(Hears::Cards),
            News::ContactKey(_) => hears(Part::ContactKey) == Some(Hears::Cards),
            News::Progress(part, _) => self.does(part, Does::Works),
            // The test says how it went: a card was written, the computer went away.
            News::Ended(part, _) => {
                let has_begun = self.uses.get(&part).is_some_and(|with| with.begun.is_some());
                self.end(part, now);
                has_begun
            }
            News::Lost(part, _) => {
                let is_used = self.uses(part);
                self.drop(part, now);
                is_used
            }
            News::Connected(part, is_there) => {
                let is_device =
                    [Does::Controls, Does::Serial, Does::Own, Does::Works].map(|does| self.does(part, does));
                let is_device = matches!(part, Part::Usb | Part::Bluetooth) && is_device.contains(&true);
                if is_device && is_there {
                    self.connected.insert(part);
                } else {
                    self.connected.remove(&part);
                }
                is_device
            }
            News::Lamps(_) => self.does(Part::Usb, Does::Controls) || self.does(Part::Bluetooth, Does::Controls),
            News::Bytes(part, channel, _) | News::Broken(part, channel) => match part {
                Part::Serial => self.has_port(channel) && !self.is_locked,
                _ => self.connected.contains(&part) && (self.does(part, Does::Serial) || self.does(part, Does::Own)),
            },
            News::Pause(channel) => self.has_port(channel) && !self.is_locked,
            News::Request(..) => self.does(Part::Usb, Does::Own),
            News::Pin(pin, level, _) => {
                self.levels.insert(pin, level);
                self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Watches(_))) && !self.is_locked
            }
            News::PinPulses(pin, _) => {
                self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Hears(_))) && !self.is_locked
            }
            News::Samples(_) => self.is_sampling && !self.is_locked,
            News::Command(_) => hears(Part::Terminal) == Some(Hears::Commands),
            _ => false,
        }
    }

    fn has_port(&self, channel: u8) -> bool {
        self.ports.keys().any(|port| port.channel() == channel)
    }

    /// Something outside makes a pin high or low.
    pub fn set_level(&mut self, pin: Pin, level: Level) {
        let is_watched = self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Watches(_)));
        if self.levels.insert(pin, level) != Some(level) && is_watched {
            self.news.push_back(News::Pin(pin, level, self.now.wrapping_mul(1000)));
        }
    }

    fn parts(&self, which: impl Fn(&Use) -> bool) -> Vec<Part> {
        self.uses.iter().filter(|(_, with)| which(with)).map(|(part, _)| *part).collect()
    }

    fn log(&mut self, now: u32, act: Act) {
        self.done.push(Done { at: now, act });
    }

    /// Ends what a key began.
    fn end(&mut self, part: Part, now: u32) {
        let is_driven = |with: &PinUse| matches!(with.does, PinDoes::Drives(_) | PinDoes::Bus { is_driven: true });
        self.pins.retain(|_, with| with.by != part || !is_driven(with));
        self.connected.remove(&part);
        if part == Part::Serial {
            self.ports.retain(|_, talks| !*talks);
        }
        if self.uses.get_mut(&part).and_then(|with| with.begun.take()).is_some() {
            self.log(now, Act::Ends(part));
        }
    }

    fn drop(&mut self, part: Part, now: u32) {
        self.end(part, now);
        self.uses.remove(&part);
        self.pins.retain(|_, with| with.by != part);
        match part {
            Part::Serial => self.ports.clear(),
            Part::Pins => self.is_sampling = false,
            _ => {}
        }
    }
}

impl Tools<'_> {
    fn check(&self, part: Part, right: Right, nature: Nature) -> Result<(), Refusal> {
        // To send with a radio or to be a card, what counts is the key. To type takes both.
        let is_let = self.given.has(right) || nature == Nature::Sends && right != Right::Keyboard;
        if !(self.bench.named.has(right) && is_let) {
            return Err(Refusal::NotAllowed(Ban::Right(right)));
        }
        if self.bench.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        let keeps = nature == Nature::Sends && self.bench.uses.get(&part).is_some_and(|with| with.keeps);
        if nature.needs_key() && !self.bench.has_key && !keeps {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.taken.get(&part).map_or(Ok(()), |by| Err(Refusal::InUse(*by)))
    }

    fn listen(&mut self, part: Part, right: Right, hears: Hears) -> Result<(), Refusal> {
        self.check(part, right, Nature::Listens)?;
        self.bench.uses.entry(part).or_default().listens = Some(hears);
        self.bench.log(self.now, Act::Listens(part));
        Ok(())
    }

    /// What lasts until the app, the person or the test ends it.
    fn work(&mut self, part: Part, right: Right, does: Does, act: Act) -> Result<(), Refusal> {
        self.check(part, right, Nature::Sends)?;
        self.begin(part, does, A_WHILE, Lasts::UntilStopped, act);
        Ok(())
    }

    /// What goes on whatever the person does on the screen.
    fn serve(&mut self, part: Part, right: Right, nature: Nature, does: Does, act: Act) -> Result<(), Refusal> {
        self.check(part, right, nature)?;
        self.bench.log(self.now, act);
        let begun = Begun { nature, does, lasts: Lasts::UntilStopped, until: None };
        self.bench.uses.entry(part).or_default().begun = Some(begun);
        Ok(())
    }

    /// `time` is how long it takes once.
    fn begin(&mut self, part: Part, does: Does, time: u32, lasts: Lasts, act: Act) {
        let until = match lasts {
            Lasts::Once => Some(self.now + time),
            Lasts::Times(times) => Some(self.now + time * u32::from(times.max(1))),
            Lasts::WhileHeld | Lasts::UntilStopped => None,
        };
        self.bench.log(self.now, act);
        self.bench.uses.entry(part).or_default().begun = Some(Begun { nature: Nature::Sends, does, lasts, until });
    }
}

impl Hardware for Tools<'_> {
    fn stop(&mut self, part: Part) {
        self.bench.drop(part, self.now);
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        let right = match part {
            Part::Infrared | Part::SubGhz => Right::Radio,
            Part::Nfc | Part::Rfid | Part::ContactKey => Right::Card,
            _ => return Err(Refusal::NotPossible),
        };
        self.check(part, right, Nature::Sends)?;
        self.bench.uses.entry(part).or_default().keeps = true;
        Ok(())
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        self
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        self
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        self
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        self
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        self
    }

    fn usb(&mut self) -> &mut dyn Usb {
        self
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        self
    }

    fn pins(&mut self) -> &mut dyn Pins {
        self
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        self
    }

    fn spi(&mut self) -> &mut dyn Spi {
        self
    }

    fn serial(&mut self) -> &mut dyn Serial {
        self
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        self
    }

    fn power(&mut self) -> &mut dyn Power {
        self
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        self
    }
}

/// Something that knows these answers and no others.
pub(crate) fn answers_of(replies: &'static [Reply]) -> Answers {
    Box::new(move |part, asked| {
        let reply = replies.iter().find(|reply| reply.from == part && reply.asked == asked)?;
        Some(reply.answer.to_vec())
    })
}

/// In milliseconds, and at least one.
fn length(pulses: impl IntoIterator<Item = Pulse>) -> u32 {
    let micros: u64 = pulses.into_iter().map(|pulse| u64::from(pulse.length())).sum();
    u32::try_from(micros.div_ceil(1000)).unwrap_or(u32::MAX).max(1)
}
