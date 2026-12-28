// SPDX-License-Identifier: GPL-3.0-only

//! The hardware as an app sees it, with nothing behind it. A test or a scene says what comes and what is plugged in, and
//! asks afterwards what the app did. Who may begin what, and what ends it, is as on the device. The files that an app
//! gives to a part are not opened here.

mod cards;
mod computer;
mod infrared;
mod led;
mod made;
mod nfc;
mod pins;
mod subghz;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::RangeInclusive,
};

use made::Made;
use oxiflipper_kit::{
    AppIdentity, Ban, BitShape, Bluetooth, Buttons, By, CardId, ContactKey, ContactKeys, Drive, Ending, Hardware, I2c,
    Infrared, Lasts, Leader, Leaves, Nature, News, Nfc, NfcCard, OneWire, Part, Pin, Pins, Power, Pull, Refusal, Reply,
    Rfid, Right, Rights, Serial, SerialPort, SerialSettings, Session, Shift, Spi, SubGhz, Technology, Terminal, Tuning,
    Usb, WireTalk,
    bluetooth::Beacon,
    ccid::Status,
    hid::Report,
    ibutton::{Chip, Speed},
    infrared::Message,
    nfc::{Front, Prepared},
    rfid::{self, Demodulation, t5577::Block},
    signal::{Carrier, Level, Pulse},
    subghz::{Code, Key, Settings, Step, Strength},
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
    /// Which country that is. Without one the device sends nowhere.
    pub country: Option<[u8; 2]>,
    /// In how many minutes the region lets the device send again, when it sent all that it may.
    pub rests: Option<u8>,
    /// The other buttons of the remote in each file.
    pub buttons: Buttons,
    /// How loud it is on a frequency.
    pub strength: fn(u32) -> Strength,
    /// The frequencies and presets to choose from, with those that the person added.
    pub settings: Settings,
    /// What a card or a chip says when it is asked this. None is that it says nothing. A single bit on
    /// [`Part::OneWire`] is one byte, which is 0 or 1.
    pub answers: Answers,
    /// What comes in for these steps of [`Pins::shift`], a word for each that reads. One that is missing is all ones.
    pub wires: Wires,
    /// The voltage on a pin. Without one here it is 0.
    pub millivolts: HashMap<Pin, u16>,
    /// The numbers of the chips on the one wire.
    pub chips: Vec<[u8; 8]>,
    /// Those of them that want attention.
    pub alarmed: Vec<[u8; 8]>,
    /// Whether the 5 V are there without the app: the person turned them on, or a cable gives them.
    pub has_power: bool,
    /// The cards that a reader of the app's own finds, all in its field at once.
    pub near: Vec<nfc::Near>,
    /// The one of [`Role::Frames`](oxiflipper_kit::Role::Frames).
    card: Option<Prepared>,
    pub(crate) named: Rights,
    /// The key that the app hears of right now `sends` on the picture.
    pub(crate) has_key: bool,
    /// It also `commits`.
    pub(crate) is_final: bool,
    /// What the last key sent, or began to send. It sends nothing else.
    pub(crate) used: Option<Part>,
    is_locked: bool,
    uses: HashMap<Part, Use>,
    /// What something outside puts on a pin.
    levels: HashMap<Pin, Level>,
    pins: HashMap<Pin, PinUse>,
    /// The second of each two is what the first is not.
    opposites: HashMap<Pin, Pin>,
    ports: HashMap<SerialPort, Open>,
    /// The parts that have a computer or a phone at the other end.
    connected: HashSet<Part>,
    is_sampling: bool,
    beacon: Option<Beacon>,
    /// The one on 1-Wire that the app is.
    chip: Option<Chip>,
    news: VecDeque<News<'static>>,
    /// What will come at these times.
    later: Vec<(u32, News<'static>)>,
    now: u32,
    done: Vec<Done>,
    made: HashMap<Part, Made>,
    /// All that the app made while it went out.
    pulses: Vec<Pulse>,
    /// How many bytes one call takes that prints, or that gives bytes to a computer, a phone or the link. None is all.
    pub room: Option<usize>,
    /// What the link has to say to the program of [`Session`], for the app to take.
    pub for_program: VecDeque<u8>,
    /// The command that the app answers right now.
    answering: Option<Answering>,
    /// The smart card that the app is.
    smart_card: Slot,
    pub(crate) led: Leads,
    /// A program holds a button of the app, so no key comes up that ends what it sends.
    pub(crate) is_held_by_program: bool,
}

/// Who gets what is typed in the terminal while the app answers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answering {
    Nobody,
    App,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Slot {
    #[default]
    Empty,
    HasCard,
    /// The computer waits for its answer.
    Waits,
}

/// The program that leads the app.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Leads {
    /// The app lets nobody.
    #[default]
    Never,
    /// Nobody does yet.
    Not,
    Listens,
    /// The program waits for the answer to what it wanted.
    Waits,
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
    /// The device drives it with what the radio hears and sends.
    Mirrors,
}

/// A serial port in use.
#[derive(Clone, Copy)]
struct Open {
    hears: bool,
    talks: bool,
    settings: SerialSettings,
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
    /// It is an NTAG with this in its memory.
    IsNtag(CardId, Vec<u8>),
    /// What it told a reader that asked.
    Answers(Vec<u8>),
    /// It keeps the field on.
    HoldsField(Part),
    IsTag(rfid::Card),
    WritesTag(rfid::Card),
    WritesBlocks(Vec<u32>),
    /// It turns the coil on and off.
    TurnsCoil(Vec<Pulse>, Lasts),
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
    /// It pulled the pin low for so many microseconds, and listens to it.
    Asks(Pin, u32),
    /// The second one is what the first is not.
    Opposes(Pin, Pin),
    /// With the pin of the clock, and how fast.
    Shifts(Pin, u32, Vec<Shift>),
    PinPulses(Pin, Vec<Pulse>, Lasts),
    Bits(Pin, BitShape, Vec<u8>),
    /// How often in a second, and for which part of the time it is high, in millionths.
    Wave(Pin, u32, u32),
    SoundOn(Pin),
    TurnsPowerOn,
    /// It turned the 5 V off for so many milliseconds.
    RestartsPower(u32),
    Prints(String),
    /// By Bluetooth, and who it says that it is.
    IsKnownAs(AppIdentity),
    /// It forgets who paired with it.
    Forgets,
    Beacon(Beacon),
    /// It is a reader of its own. What it says is an [`Act::Says`] each time.
    IsReader,
    /// It is a card with answers that it gets ready.
    IsFront(Front),
    /// It is a card of 125 kHz that is only pulses, in waves of the reader's field.
    LoadsField(Vec<Pulse>, Lasts),
    /// The words of an EM4305 and their places.
    WritesWords(Vec<(u8, u32)>),
    /// Some blocks of a T5577.
    WritesSome(Vec<Block>),
    /// It writes this block, which can never be written again.
    Locks(Block),
    /// How it says on 1-Wire what the next [`Act::Says`] has, when that is not as [`OneWire::exchange`] does it.
    TalksOnWire(WireTalk),
    Bit(bool, Speed),
    /// What the chip that it is says to this command from now on.
    AnswersCommand(u8, Vec<u8>),
    /// It sends a signal that it makes meanwhile. The pulses are in [`Stage::made`](crate::Stage::made).
    MakesInfrared(Carrier, Lasts),
    MakesRadio(Tuning, Lasts),
    /// It sends another button of the remote in this file, or moves its counter in another way.
    PressesButton(String, Key, Step),
    /// What the radio hears and sends comes out of this pin too.
    Mirrors(Option<Pin>),
    /// It takes the keys of the terminal.
    TakesKeys,
    /// Its answer in the terminal is whole.
    IsDone,
    /// It lets a program control the device, and carries its bytes.
    Carries,
    /// It gave this to the link.
    Feeds(Vec<u8>),
    /// It put its smart card in the reader, or took it out.
    PutsCard(bool),
    /// What the smart card said.
    CardSays(Vec<u8>, Status),
    /// What it told the program that leads it: the number and the text of what went wrong.
    Tells(Result<(), (u32, String)>),
    /// A message to that program.
    Gives(Vec<u8>),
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
    /// Only the cards of 125 kHz that are heard this way.
    CardsBy(Demodulation),
    /// It goes to a file.
    Records,
    Field,
    Pins,
    Bus,
    /// What others say on the bus.
    Others,
    Commands,
}

/// What is asked, by which part, and the answer.
pub type Answers = Box<dyn FnMut(Part, &[u8]) -> Option<Vec<u8>>>;
pub type Wires = Box<dyn FnMut(&[Shift]) -> Vec<u32>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// It sends, writes, or is something.
    Works,
    /// The app talks to a card.
    Talks,
    /// The app answers a reader.
    Answers,
    /// The app says something in a field of its own, and hears what comes back.
    Asks,
    Controls,
    Serial,
    /// Something that only the app knows.
    Own,
    /// The app drives pins.
    Drives,
    Power,
    /// The app is a reader, frame by frame.
    Reads,
    /// The app got the answers to a reader ready.
    Frames,
    SmartCard,
    /// It carries the remote control.
    Carries,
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
            country: Some(*b"BR"),
            rests: None,
            buttons: Buttons::NONE,
            region: vec![433_050_000..=434_790_000, 868_000_000..=868_600_000, 915_000_000..=928_000_000],
            strength: |_| Strength(-1000),
            settings: Settings::new(),
            answers: Box::new(|_, _| None),
            wires: Box::new(|_| Vec::new()),
            millivolts: HashMap::new(),
            chips: Vec::new(),
            alarmed: Vec::new(),
            has_power: false,
            near: Vec::new(),
            card: None,
            levels: HashMap::new(),
            pins: HashMap::new(),
            opposites: HashMap::new(),
            ports: HashMap::new(),
            connected: HashSet::new(),
            is_sampling: false,
            beacon: None,
            chip: None,
            later: Vec::new(),
            now: 0,
            named: Rights::NONE,
            has_key: false,
            is_final: false,
            used: None,
            is_locked: false,
            uses: HashMap::new(),
            news: VecDeque::new(),
            done: Vec::new(),
            made: HashMap::new(),
            pulses: Vec::new(),
            room: None,
            for_program: VecDeque::new(),
            answering: None,
            smart_card: Slot::Empty,
            led: Leads::Never,
            is_held_by_program: false,
        }
    }
}

impl Bench {
    pub(crate) fn done(&self) -> &[Done] {
        &self.done
    }

    pub(crate) fn pulses(&self) -> &[Pulse] {
        &self.pulses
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
        let lasts = self.uses.values().filter_map(of).max_by_key(|lasts| *lasts != Lasts::WhileHeld);
        lasts.map(|lasts| if self.is_held_by_program { Lasts::UntilStopped } else { lasts })
    }

    pub(crate) fn next(&mut self) -> Option<News<'static>> {
        if self.is_locked
            && !self.news.iter().any(|news| matches!(news, News::Ended(..) | News::Lost(..) | News::Interrupted))
        {
            return None;
        }
        self.news.pop_front()
    }

    pub(crate) fn go_on(&mut self, is_locked: bool, now: u32) {
        if is_locked && !self.is_locked {
            self.leave(Leaves::Lock, now);
            if self.answering.take().is_some() {
                self.news.push_back(News::Interrupted);
            }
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
            let is_up = how == Leaves::Back
                && !self.is_held_by_program
                && begun.is_some_and(|begun| begun.lasts == Lasts::WhileHeld);
            self.end(part, now);
            if let Some(with) = self.uses.get_mut(&part) {
                with.keeps = false;
            }
            self.news.push_back(News::Ended(part, if is_up { Ending::Whole } else { Ending::Stopped }));
        }
        self.is_held_by_program = false;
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
            News::Pulses(Part::Rfid, _) => hears(Part::Rfid) == Some(Hears::Raw) || self.does(Part::Rfid, Does::Asks),
            News::Broken(Part::Rfid, _) => {
                matches!(hears(Part::Rfid), Some(Hears::Raw | Hears::Records)) || self.does(Part::Rfid, Does::Asks)
            }
            News::Pulses(part, _) | News::Silence(part) => hears(part) == Some(Hears::Raw),
            News::Code(..) => hears(Part::SubGhz) == Some(Hears::Signals),
            News::Packet(..) => hears(Part::SubGhz) == Some(Hears::Packets),
            News::Field(Part::Nfc, field)
                if self.does(Part::Nfc, Does::Answers) || self.does(Part::Nfc, Does::Frames) =>
            {
                if field.is_none() {
                    self.reader_left();
                }
                true
            }
            News::Chosen => self.does(Part::Nfc, Does::Answers) || self.does(Part::Nfc, Does::Frames),
            News::Frame(_) => self.does(Part::Nfc, Does::Frames),
            News::ReadInPart(..) => hears(Part::Nfc) == Some(Hears::Cards),
            News::Card(_) => hears(Part::Nfc) == Some(Hears::Cards) || self.does(Part::Nfc, Does::Talks),
            News::Gone(part) => {
                matches!(hears(part), Some(Hears::Cards | Hears::CardsBy(_))) || self.does(part, Does::Talks)
            }
            News::Asked(_) => self.does(Part::Nfc, Does::Answers),
            News::Field(part, _) => hears(part) == Some(Hears::Field),
            News::Tag(card) => match hears(Part::Rfid) {
                Some(Hears::CardsBy(how)) => card.protocol().is_heard_as(how),
                hears => hears == Some(Hears::Cards),
            },
            News::ContactKey(_) => hears(Part::ContactKey) == Some(Hears::Cards),
            News::Progress(part, _) => {
                self.does(part, Does::Works) || part == Part::Nfc && hears(part) == Some(Hears::Cards)
            }
            News::Tried(part, _) | News::Served(part) => self.does(part, Does::Works),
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
                let is_device = [Does::Controls, Does::Serial, Does::Own, Does::Works, Does::SmartCard]
                    .map(|does| self.does(part, does));
                let is_device = matches!(part, Part::Usb | Part::Bluetooth) && is_device.contains(&true);
                if is_device && is_there {
                    self.connected.insert(part);
                } else {
                    self.connected.remove(&part);
                }
                is_device
            }
            News::Lamps(_) => self.does(Part::Usb, Does::Controls) || self.does(Part::Bluetooth, Does::Controls),
            News::Broken(part @ (Part::Infrared | Part::SubGhz), _) => hears(part) == Some(Hears::Raw),
            News::Broken(Part::Pins, number) => {
                let hears = |(pin, with): (&Pin, &PinUse)| {
                    pin.number() == number && matches!(with.does, PinDoes::Hears(_) | PinDoes::Watches(_))
                };
                self.pins.iter().any(hears) && !self.is_locked
            }
            News::Broken(Part::I2c, _) | News::OnBus(_) => hears(Part::I2c) == Some(Hears::Others),
            News::Port { .. } => self.connected.contains(&Part::Usb) && self.does(Part::Usb, Does::Serial),
            News::Disk { .. } => self.does(Part::Usb, Does::Works),
            News::Bytes(part, channel, _) | News::Broken(part, channel) => match part {
                Part::Serial => self.has_port(channel, |open| open.hears) && !self.is_locked,
                Part::Spi => self.does(part, Does::Own) && channel == 0,
                _ => self.connected.contains(&part) && (self.does(part, Does::Serial) || self.does(part, Does::Own)),
            },
            News::Pause(channel) | News::Flawed(channel, _) => {
                self.has_port(channel, |open| open.hears) && !self.is_locked
            }
            News::Sent(Part::Serial, channel) => self.has_port(channel, |open| open.talks),
            News::Request(..) => self.does(Part::Usb, Does::Own),
            News::Pin(pin, level, _) => {
                self.levels.insert(pin, level);
                self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Watches(_))) && !self.is_locked
            }
            News::PinPulses(pin, _) | News::PinSilence(pin) => {
                self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Hears(_))) && !self.is_locked
            }
            News::Samples(_) => self.is_sampling && !self.is_locked,
            News::Told(..) => self.does(Part::OneWire, Does::Own),
            News::Command(_) => {
                let is_free = self.answering.is_none() && hears(Part::Terminal) == Some(Hears::Commands);
                if is_free {
                    self.answering = Some(Answering::Nobody);
                }
                is_free
            }
            News::Interrupted => self.answering.take().is_some(),
            News::Key(_) => self.answering == Some(Answering::App),
            News::Typed(_) => !self.is_locked,
            News::Asleep(part, _) => self.connected.contains(&part),
            News::Room(Part::Terminal, 0) => self.answering.is_some(),
            News::Room(Part::Session, 0) => self.does(Part::Session, Does::Carries),
            News::Room(Part::Serial, channel) => self.has_port(channel, |open| open.talks) && !self.is_locked,
            News::Room(part, _) => {
                self.connected.contains(&part) && (self.does(part, Does::Serial) || self.does(part, Does::Own))
            }
            News::CardOn => self.connected.contains(&Part::Usb) && self.smart_card != Slot::Empty,
            News::CardAsked(_) => {
                let is_free = self.connected.contains(&Part::Usb) && self.smart_card == Slot::HasCard;
                if is_free {
                    self.smart_card = Slot::Waits;
                }
                is_free
            }
            News::Led(_) => {
                let is_free = matches!(self.led, Leads::Not | Leads::Listens);
                if is_free {
                    self.led = Leads::Waits;
                }
                is_free
            }
            News::Waiting => self.does(Part::Session, Does::Carries) && !self.for_program.is_empty(),
            _ => false,
        }
    }

    fn has_port(&self, channel: u8, which: impl Fn(&Open) -> bool) -> bool {
        self.ports.iter().any(|(port, open)| port.channel() == channel && which(open))
    }

    /// Something outside makes a pin high or low.
    pub fn set_level(&mut self, pin: Pin, level: Level) {
        let is_watched = self.pins.get(&pin).is_some_and(|with| matches!(with.does, PinDoes::Watches(_)));
        if self.levels.insert(pin, level) != Some(level) && is_watched {
            self.news.push_back(News::Pin(pin, level, self.now.wrapping_mul(1000)));
        }
    }

    fn parts(&self, which: impl Fn(&Use) -> bool) -> Vec<Part> {
        let mut parts: Vec<_> = self.uses.iter().filter(|(_, with)| which(with)).map(|(part, _)| *part).collect();
        // A test runs the same way each time.
        parts.sort_by_key(|part| *part as u8);
        parts
    }

    fn log(&mut self, now: u32, act: Act) {
        self.done.push(Done { at: now, act });
    }

    /// Ends what a key began.
    fn end(&mut self, part: Part, now: u32) {
        let is_driven = |with: &PinUse| {
            matches!(with.does, PinDoes::Drives(_) | PinDoes::Bus { is_driven: true } | PinDoes::Mirrors)
        };
        self.pins.retain(|_, with| with.by != part || !is_driven(with));
        self.part_opposites();
        self.connected.remove(&part);
        self.made.remove(&part);
        match part {
            Part::Serial => {
                self.ports.retain(|_, open| !open.talks);
                self.forget_sent();
            }
            Part::OneWire => self.chip = None,
            _ => {}
        }
        if part == Part::Usb {
            self.smart_card = Slot::Empty;
        }
        if self.uses.get_mut(&part).and_then(|with| with.begun.take()).is_some() {
            self.log(now, Act::Ends(part));
        }
    }

    /// What a closed port did not send is not sent.
    fn forget_sent(&mut self) {
        let is_open = |channel| self.ports.iter().any(|(port, open)| port.channel() == channel && open.talks);
        self.later.retain(|(_, news)| !matches!(news, News::Sent(Part::Serial, channel) if !is_open(*channel)));
    }

    /// One that is not driven any more has no opposite.
    fn part_opposites(&mut self) {
        let is_driven = |pin: &Pin| self.pins.get(pin).is_some_and(|with| matches!(with.does, PinDoes::Drives(_)));
        self.opposites.retain(|pin, other| is_driven(pin) && is_driven(other));
    }

    fn drop(&mut self, part: Part, now: u32) {
        self.end(part, now);
        self.uses.remove(&part);
        self.pins.retain(|_, with| with.by != part);
        self.part_opposites();
        match part {
            Part::Serial => self.ports.clear(),
            Part::Pins => self.is_sampling = false,
            Part::Terminal => self.answering = None,
            Part::Session => self.for_program.clear(),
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
        let with = self.bench.uses.get(&part);
        let keeps = nature == Nature::Sends && with.is_some_and(|with| with.keeps);
        // One pin more, or another rate, is not a new use.
        let changes = matches!(part, Part::Pins | Part::Spi | Part::Serial | Part::Power)
            && with.and_then(|with| with.begun).is_some_and(|begun| begun.nature == nature);
        let has_key = self.bench.has_key && (nature != Nature::Sends || self.bench.used.is_none());
        if nature.needs_key() && !has_key && !keeps && !changes {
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
        if nature == Nature::Sends {
            self.bench.used = Some(part);
        }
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
        self.bench.made.remove(&part);
        let with = self.bench.uses.entry(part).or_default();
        with.begun = Some(Begun { nature: Nature::Sends, does, lasts, until });
        if !with.keeps {
            self.bench.used = Some(part);
        }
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
        // The key that sent the first of them may ask for it too.
        let used = self.bench.used.take_if(|used| *used == part);
        let checked = self.check(part, right, Nature::Sends);
        self.bench.used = self.bench.used.or(used);
        checked?;
        let with = self.bench.uses.entry(part).or_default();
        if !core::mem::replace(&mut with.keeps, true) {
            self.bench.used = Some(part);
        }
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

    fn session(&mut self) -> &mut dyn Session {
        self
    }

    fn leader(&mut self) -> &mut dyn Leader {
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
