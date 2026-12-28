// SPDX-License-Identifier: GPL-3.0-only

//! The tests of the two radios that send in the air, one screen for each. All of it is off when a screen opens, only a key
//! that says so sends, and that ends by itself after a minute.

use oxiflipper_design::{Action, Content, Detail, Icon, List, Name, Question, Row, Signal, Text, Touch, View, step};
use oxiflipper_ports::bench::{self, Holder, Pattern, Refused, Sample, Says, Stack, Wave};
use oxiflipper_protocol::oxi::{
    JobFound, ProblemCode, RadioListen, RadioListenResult, RadioPath, RadioSend, RadioSendPattern, RadioSendResult,
    RadioSendSays, RadioUsed,
};
use oxiflipper_ui::{Around, Both, Change, Ending, Nature, Shown, Sight, Stays, words::common};

use crate::{
    GOT_IT, Give, Options, Place, Screen, What,
    page::{MOVED, Page, STAY, Then, around, at_work, decimal, fill, icon, turned},
    start::LinkList,
    work::Found,
};

pub(crate) const RADIOS: Both = Both("Radios", "Rádios");
pub(crate) const SUBGHZ: Both = Both("Sub-GHz", "Sub-GHz");
pub(crate) const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");

pub(crate) const LINKS: LinkList = LinkList {
    name: "radios",
    title: RADIOS,
    rows: &[
        (SUBGHZ, Place::Subghz),
        (BLUETOOTH, Place::Bluetooth),
        (crate::infrared::ON_PIN, Place::Pin),
        (crate::fields::RFID, Place::Rfid),
        (crate::fields::NFC, Place::Nfc),
        (crate::infrared::SIGNALS, Place::Infrared),
    ],
};

/// The longest that a radio sends, in milliseconds.
const LONGEST: u32 = 60_000;
/// How many packets a test sends.
const PACKETS: u32 = 500;
/// The key of the packets.
const PACKET: u32 = 0x00AA_BBCC;

const LISTEN: Both = Both("Listen", "Ouvir");
const SIGNAL: Both = Both("Signal", "Sinal");
const TEST: Both = Both("Test", "Teste");
const CARRIER: Both = Both("Carrier", "Portadora");
const COUNT: Both = Both("Packets", "Pacotes");

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Does {
    Nothing,
    Listens,
    Sends,
}

/// What a radio said last.
#[derive(Clone, Copy, Default, Stays)]
struct Air {
    sample: Option<Sample>,
    strongest: Option<i8>,
    kilohertz: Option<u32>,
    /// It is what went out, and not what came in.
    is_sent: bool,
}

impl Air {
    fn of(does: Does) -> Self {
        Self { is_sent: does == Does::Sends, ..Self::default() }
    }

    fn hear(&mut self, found: &Found) {
        match found {
            Found::Sample(sample) => {
                self.sample = Some(*sample);
                self.strongest = self.strongest.max(Some(sample.dbm));
            }
            Found::Tuned(kilohertz) => self.kilohertz = Some(*kilohertz),
            _ => {}
        }
    }

    fn signal(&self) -> Text<12> {
        self.sample.map(|sample| Text::from_format(format_args!("{} dBm", sample.dbm))).unwrap_or_default()
    }

    /// None while nobody knows it.
    fn packets(&self) -> Option<u32> {
        self.sample?.packets
    }

    fn count(&self) -> Text<12> {
        self.packets().map(|packets| Text::from_format(format_args!("{packets}"))).unwrap_or_default()
    }

    /// A radio may only know how many there were once the test is over.
    fn stopped(&mut self, packets: u32) -> Change {
        let known = self.packets().unwrap_or(0);
        self.sample.get_or_insert_default().packets = Some(packets.max(known));
        Change::Progress
    }

    fn told(&self, asked: u32) -> JobFound<'_> {
        let (kilohertz, packets) = (self.kilohertz.unwrap_or(asked), self.packets().unwrap_or(0));
        let under = |dbm: Option<i8>| dbm.map_or(0, |dbm| u32::from(dbm.min(0).unsigned_abs()));
        if self.is_sent {
            return JobFound::RadioSend(RadioSendResult { kilohertz, packets });
        }
        JobFound::RadioListen(RadioListenResult {
            kilohertz,
            under_zero: under(self.sample.map(|sample| sample.dbm)),
            strongest_under_zero: under(self.strongest),
            packets,
        })
    }
}

/// In kilohertz, from the lowest.
const FREQUENCIES: [u32; 27] = [
    300_000, 304_500, 310_000, 312_025, 313_250, 313_625, 315_000, 315_225, 321_950, 348_000, 387_000, 433_075,
    433_825, 433_920, 434_420, 434_775, 438_900, 464_000, 779_000, 868_150, 868_350, 868_550, 915_000, 925_000,
    926_500, 927_950, 928_000,
];
/// 433.92 MHz.
const FIRST: usize = 13;
const CODES: [u32; 4] = [0x0074_BADE, 0x0074_BADD, 0x0074_BADB, 0x00E3_4A4E];

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Test {
    Carrier,
    Packets,
    Code,
}

/// Which way to the antenna. Nothing is for the one that fits the frequency.
const PATHS: [Option<bench::Path>; 5] = [
    None,
    Some(bench::Path::Isolated),
    Some(bench::Path::Mhz315),
    Some(bench::Path::Mhz433),
    Some(bench::Path::Mhz868),
];

/// The one that fits.
const fn path_for(kilohertz: u32) -> bench::Path {
    match kilohertz {
        0..=348_000 => bench::Path::Mhz315,
        348_001..=464_000 => bench::Path::Mhz433,
        _ => bench::Path::Mhz868,
    }
}

/// Whether the radio gets there at all.
fn is_reached(kilohertz: u32) -> bool {
    matches!(kilohertz, 300_000..=348_000 | 387_000..=464_000 | 779_000..=928_000)
}

#[derive(Stays)]
pub(crate) struct Subghz {
    selected: usize,
    does: Does,
    test: Test,
    kilohertz: u32,
    code: u32,
    path: usize,
    is_outside: bool,
    /// It said why it does not send here.
    refused: Option<Refused>,
    air: Air,
    /// A program set it, so OK does not have to stay down.
    is_asked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubghzRow {
    Listen,
    Send,
    Signal,
    Packets,
    Test,
    Code,
    Frequency,
    Path,
    /// The path that the person chose is for other frequencies.
    Misfit,
    Radio,
}

impl Subghz {
    pub fn new(row: usize) -> Self {
        Self {
            selected: row,
            does: Does::Nothing,
            test: Test::Carrier,
            kilohertz: FREQUENCIES[FIRST],
            code: CODES[0],
            path: 0,
            is_outside: false,
            refused: None,
            air: Air::default(),
            is_asked: false,
        }
    }

    pub fn listen(asked: &RadioListen) -> Result<Self, ProblemCode> {
        let test = if asked.counts_packets { Test::Packets } else { Test::Carrier };
        Ok(Self { does: Does::Listens, test, ..Self::asked(asked.radio, asked.kilohertz, asked.antenna)? })
    }

    pub fn send(asked: &RadioSend) -> Result<Self, ProblemCode> {
        let test = match asked.says {
            RadioSendSays::Carrier => Test::Carrier,
            RadioSendSays::Packets => Test::Packets,
            RadioSendSays::Code => Test::Code,
            RadioSendSays::Hopping => return Err(ProblemCode::Unsupported),
        };
        let code = if asked.code == 0 { CODES[0] } else { asked.code };
        if code > 0x00FF_FFFF {
            return Err(ProblemCode::Invalid);
        }
        Ok(Self {
            does: Does::Sends,
            air: Air::of(Does::Sends),
            test,
            code,
            ..Self::asked(asked.radio, asked.kilohertz, asked.antenna)?
        })
    }

    fn asked(radio: RadioUsed, kilohertz: u32, path: RadioPath) -> Result<Self, ProblemCode> {
        let kilohertz = if kilohertz == 0 { FREQUENCIES[FIRST] } else { kilohertz };
        if !is_reached(kilohertz) {
            return Err(ProblemCode::Invalid);
        }
        let is_outside = radio == RadioUsed::SubghzOutside;
        Ok(Self { kilohertz, path: path as usize, is_outside, is_asked: true, ..Self::new(0) })
    }

    fn is_code(&self) -> bool {
        self.test == Test::Code
    }

    fn is_misfit(&self) -> bool {
        !self.is_outside && PATHS[self.path].is_some_and(|path| path != path_for(self.kilohertz))
    }

    fn rows(&self) -> impl Iterator<Item = SubghzRow> + use<> {
        let (has_code, is_inside, is_misfit) = (self.is_code(), !self.is_outside, self.is_misfit());
        use SubghzRow::*;
        [Listen, Send, Signal, Test, Code, Packets, Frequency, Path, Misfit, Radio].into_iter().filter(move |row| {
            match row {
                Code => has_code,
                Path => is_inside,
                Misfit => is_misfit,
                _ => true,
            }
        })
    }

    fn row_at(&self, at: usize) -> SubghzRow {
        self.rows().nth(at).unwrap_or(SubghzRow::Radio)
    }

    fn wave(&self) -> Wave {
        let radio = if self.is_outside {
            bench::Subghz::Outside
        } else {
            bench::Subghz::Inside(PATHS[self.path].unwrap_or(path_for(self.kilohertz)))
        };
        let says = match self.test {
            Test::Carrier => Says::Carrier,
            Test::Packets => Says::Packets { key: PACKET, count: PACKETS },
            Test::Code => Says::Code { key: self.code },
        };
        Wave::Subghz { kilohertz: self.kilohertz, radio, says }
    }

    fn begin(&mut self, does: Does) {
        (self.does, self.air, self.is_asked) = (does, Air::of(does), false);
    }

    /// Changes what is on a row, which turns everything off: the person sees what it is before it goes out.
    fn change(&mut self, row: SubghzRow, by: isize) {
        self.begin(Does::Nothing);
        match row {
            SubghzRow::Test => {
                const TESTS: [Test; 3] = [Test::Carrier, Test::Packets, Test::Code];
                let at = TESTS.iter().position(|test| *test == self.test).unwrap_or(0);
                self.test = TESTS[around(at, TESTS.len(), by)];
            }
            SubghzRow::Code => {
                let at = CODES.iter().position(|code| *code == self.code).unwrap_or(0);
                self.code = CODES[around(at, CODES.len(), by)];
            }
            SubghzRow::Frequency => {
                // A program may have set one that is not here.
                let at = FREQUENCIES.iter().position(|one| *one >= self.kilohertz).unwrap_or(0);
                self.kilohertz = FREQUENCIES[around(at, FREQUENCIES.len(), by)];
            }
            SubghzRow::Path => self.path = around(self.path, PATHS.len(), by),
            SubghzRow::Radio => self.is_outside = !self.is_outside,
            _ => {}
        }
    }

    /// The name of what goes out: what the radio is really tuned to, once it said so.
    fn name(&self, sight: &Sight<'_, Options>) -> Text<24> {
        let kilohertz = self.air.kilohertz.unwrap_or(self.kilohertz);
        Text::from_format(format_args!("{} MHz", decimal(kilohertz, 3, sight.language())))
    }

    fn show_refused(&self, why: &Refused, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let (key, heading, body) = match why {
            Refused::Failed | Refused::NoFiveVolts => (
                "subghz.radio",
                Both("No radio on the pins", "Sem rádio nos pinos"),
                Both("Put it on them, or use the one inside", "Encaixe o rádio, ou use o interno"),
            ),
            Refused::NoRegion => (
                "subghz.region",
                Both("Your region is not set", "Região não definida"),
                Both("Choose it in Settings, Sub-GHz", "Escolha em Ajustes, Sub-GHz"),
            ),
            _ => (
                "subghz.region",
                Both("Only listening here", "Aqui só dá para ouvir"),
                Both("Sending on it is not allowed in your region", "Enviar nela não é permitido na sua região"),
            ),
        };
        let content = Content::Message(icon(Icon::Info, sight.say(heading), sight.say(body)));
        let action = Some(Action::press(sight.say(GOT_IT)));
        let name = self.name(sight);
        to.view(key, &View { action, ..View::new(Name(name.as_str()), content) });
    }
}

impl Page for Subghz {
    fn nature(&self) -> Nature {
        match self.does {
            Does::Nothing => Nature::STILL,
            Does::Listens => at_work(Signal::Working),
            Does::Sends if self.test == Test::Code && !self.is_asked => {
                Nature { says: oxiflipper_ui::Says::SendingWhileHeld, ..Nature::STILL }
            }
            Does::Sends => at_work(Signal::Sending),
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(why) = &self.refused {
            return self.show_refused(why, to, sight);
        }
        let change = Action::press(sight.say(common::CHANGE));
        let signal = self.air.signal();
        let packets = self.air.count();
        let code = Text::<12>::from_format(format_args!("{:08X}", self.code));
        let frequency = Text::<12>::from_format(format_args!("{}", decimal(self.kilohertz, 3, sight.language())));
        let misfit: Text<32> = fill(sight.say(Both("for {} MHz", "para {} MHz")), &[&(self.kilohertz / 1000)]);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let choice = |name: Both, now: &str, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(sight.say(name), change).detail(Detail::Choice(now.into())));
            };
            let news = |name: Both, now: &str, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::fact(sight.say(name), "").detail(Detail::News(now.into())));
            };
            match self.row_at(at) {
                SubghzRow::Listen => {
                    let detail = Detail::Switch(self.does == Does::Listens);
                    show(Row::new(sight.say(LISTEN), change).detail(detail));
                }
                // A code goes out for as long as the key is down, so there is nothing to switch.
                SubghzRow::Send if self.test == Test::Code => {
                    show(Row::of(Action::at_once(sight.say(common::SEND)).sends()));
                }
                SubghzRow::Send => {
                    let (is_on, send) = (self.does == Does::Sends, Action::press(sight.say(common::SEND)));
                    let action = if is_on { Action::press(sight.say(common::STOP)) } else { send.sends() };
                    show(Row::new(sight.say(common::SEND), action).detail(Detail::Switch(is_on)));
                }
                SubghzRow::Signal => news(SIGNAL, signal.as_str(), show),
                SubghzRow::Packets => news(COUNT, packets.as_str(), show),
                SubghzRow::Test => {
                    let now = match self.test {
                        Test::Carrier => CARRIER,
                        Test::Packets => COUNT,
                        Test::Code => Both("Fixed code", "Cód. fixo"),
                    };
                    choice(TEST, sight.say(now), show);
                }
                SubghzRow::Code => choice(Both("Code", "Código"), code.as_str(), show),
                SubghzRow::Frequency => choice(Both("Frequency", "Frequência"), frequency.as_str(), show),
                SubghzRow::Path => {
                    let now = match PATHS[self.path] {
                        None => Both("Automatic", "Automática"),
                        Some(bench::Path::Isolated) => Both("Isolated", "Isolada"),
                        Some(bench::Path::Mhz315) => Both("315 MHz", "315 MHz"),
                        Some(bench::Path::Mhz433) => Both("433 MHz", "433 MHz"),
                        Some(bench::Path::Mhz868) => Both("868 MHz", "868 MHz"),
                    };
                    choice(Both("Antenna", "Antena"), sight.say(now), show);
                }
                SubghzRow::Misfit => show(Row::fact(sight.say(Both("Not made", "Não serve")), misfit.as_str())),
                SubghzRow::Radio => {
                    let now = if self.is_outside { Both("Outside", "Externo") } else { Both("Inside", "Interno") };
                    choice(Both("Radio", "Rádio"), sight.say(now), show);
                }
            }
        };
        let back = (self.does != Does::Nothing).then_some(sight.say(common::STOP));
        let list = List { count: self.rows().count(), selected: self.selected, row: &row, empty: None };
        let name = self.name(sight);
        to.view("subghz", &View { back, ..View::new(Name(name.as_str()), Content::Menu(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if self.refused.is_some() {
            if is_ok || touch == Touch::Press(oxiflipper_design::Key::Back) {
                self.refused = None;
                return Then::Here(Change::Returned);
            }
            return STAY;
        }
        if touch == Touch::Release(oxiflipper_design::Key::Ok) {
            if self.test == Test::Code && self.does == Does::Sends {
                self.begin(Does::Nothing);
                return MOVED;
            }
            return STAY;
        }
        let row = self.row_at(self.selected);
        match (row, turned(touch, is_ok)) {
            (SubghzRow::Listen, Some(_)) => {
                self.begin(if self.does == Does::Listens { Does::Nothing } else { Does::Listens });
                Then::Here(Change::Keys)
            }
            (SubghzRow::Send, Some(_)) if is_ok => {
                let is_on = self.does == Does::Sends;
                self.begin(if is_on { Does::Nothing } else { Does::Sends });
                if is_on || self.test == Test::Code { MOVED } else { Then::Here(Change::Keys) }
            }
            (SubghzRow::Send | SubghzRow::Signal | SubghzRow::Packets | SubghzRow::Misfit, Some(_)) => STAY,
            (row, Some(by)) => {
                self.change(row, by);
                self.selected = self.rows().position(|one| one == row).unwrap_or(0);
                MOVED
            }
            (_, None) => {
                self.selected = step(self.selected, self.rows().count(), touch);
                // What is on stays on while the person looks at the rows.
                if self.does == Does::Nothing { MOVED } else { STAY }
            }
        }
    }

    fn takes_back(&self) -> bool {
        self.refused.is_some()
    }

    fn stop(&mut self) -> Change {
        self.does = Does::Nothing;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        match self.does {
            Does::Nothing => None,
            Does::Listens => Some(What::Listen(self.wave())),
            Does::Sends => Some(What::Send(self.wave())),
        }
    }

    fn longest(&self) -> Option<u32> {
        (self.does == Does::Sends).then_some(LONGEST)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        match found {
            Found::Refused(why @ (Refused::Region | Refused::NoRegion)) => self.refused = Some(why),
            // The one inside is always there, so when it does not answer it is broken.
            Found::Refused(why @ (Refused::Failed | Refused::NoFiveVolts)) if self.is_outside => {
                self.refused = Some(why)
            }
            _ => {
                self.air.hear(&found);
                return Change::Stay;
            }
        }
        Change::Opened
    }

    fn stopped(&mut self, packets: u32) -> Change {
        if self.test != Test::Carrier { self.air.stopped(packets) } else { Change::Stay }
    }

    fn over(&mut self, ending: Ending) -> Change {
        ended(ending, self.does != Does::Nothing, self.refused.is_some())
    }

    fn told(&self) -> JobFound<'_> {
        self.air.told(self.kilohertz)
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// The person hears that a test ended by itself. Why it failed is a screen of its own, or was one.
fn ended(ending: Ending, was_on: bool, is_told: bool) -> Change {
    match ending {
        Ending::Failed(_) if !is_told => Change::Stay,
        Ending::Done if was_on => Change::Heard(Signal::Done),
        _ => Change::Keys,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum BluetoothTest {
    Carrier,
    Hopping,
    Packets,
}

const PATTERNS: [(Pattern, &str); 6] = [
    (Pattern::Prbs9, "PRBS9"),
    (Pattern::Halves, "11110000"),
    (Pattern::Alternating, "10101010"),
    (Pattern::Prbs15, "PRBS15"),
    (Pattern::Ones, "1111"),
    (Pattern::Zeros, "0000"),
];
const POWERS: [u8; 4] = [0, 2, 4, 6];
const CHANNELS: usize = 40;

/// The frequency of a channel, in megahertz.
const fn megahertz(channel: usize) -> usize {
    2402 + 2 * channel
}

#[derive(Stays)]
pub(crate) struct Bluetooth {
    selected: usize,
    does: Does,
    test: BluetoothTest,
    channel: usize,
    power: usize,
    is_fast: bool,
    pattern: usize,
    air: Air,
    /// What the radio is for, before anything else. It is asked for once.
    stack: Option<Stack>,
    /// Who is connected, and would lose that. Which answer is chosen comes with it.
    user: Option<(Holder, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BluetoothRow {
    Listen,
    Send,
    Signal,
    Packets,
    Test,
    Channel,
    Power,
    Rate,
    Pattern,
}

impl Bluetooth {
    pub fn new() -> Self {
        Self {
            selected: 0,
            does: Does::Nothing,
            test: BluetoothTest::Carrier,
            channel: 19,
            power: 0,
            is_fast: false,
            pattern: 0,
            air: Air::default(),
            stack: None,
            user: None,
        }
    }

    pub fn listen(asked: &RadioListen) -> Result<Self, ProblemCode> {
        let test = if asked.counts_packets { BluetoothTest::Packets } else { BluetoothTest::Carrier };
        let channel = Self::channel(asked.channel)?;
        Ok(Self { does: Does::Listens, test, channel, is_fast: asked.is_fast, ..Self::ready() })
    }

    pub fn send(asked: &RadioSend) -> Result<Self, ProblemCode> {
        let test = match asked.says {
            RadioSendSays::Carrier => BluetoothTest::Carrier,
            RadioSendSays::Hopping => BluetoothTest::Hopping,
            RadioSendSays::Packets => BluetoothTest::Packets,
            RadioSendSays::Code => return Err(ProblemCode::Unsupported),
        };
        let pattern = match asked.pattern {
            RadioSendPattern::Prbs9 => 0,
            RadioSendPattern::Halves => 1,
            RadioSendPattern::Alternating => 2,
            RadioSendPattern::Prbs15 => 3,
            RadioSendPattern::Ones => 4,
            RadioSendPattern::Zeros => 5,
        };
        let channel = Self::channel(asked.channel)?;
        let power = POWERS.iter().position(|power| u32::from(*power) == asked.power).ok_or(ProblemCode::Invalid)?;
        let is_fast = asked.is_fast;
        let (does, air) = (Does::Sends, Air::of(Does::Sends));
        Ok(Self { does, air, test, channel, power, pattern, is_fast, ..Self::ready() })
    }

    fn channel(channel: u32) -> Result<usize, ProblemCode> {
        usize::try_from(channel).ok().filter(|channel| *channel < CHANNELS).ok_or(ProblemCode::Invalid)
    }

    /// The radio itself says when it cannot.
    fn ready() -> Self {
        Self { stack: Some(Stack { is_full: true, version: [0; 3] }), ..Self::new() }
    }

    fn rows(&self) -> impl Iterator<Item = BluetoothRow> + use<> {
        use BluetoothRow::*;
        let has_packets = self.test == BluetoothTest::Packets;
        [Listen, Send, Signal, Test, Packets, Channel, Power, Rate, Pattern]
            .into_iter()
            .filter(move |row| has_packets || !matches!(row, Rate | Pattern))
    }

    fn row_at(&self, at: usize) -> BluetoothRow {
        self.rows().nth(at).unwrap_or(BluetoothRow::Power)
    }

    fn begin(&mut self, does: Does) {
        (self.does, self.air) = (does, Air::of(does));
    }

    fn change(&mut self, row: BluetoothRow, by: isize) {
        self.begin(Does::Nothing);
        match row {
            BluetoothRow::Test => {
                const TESTS: [BluetoothTest; 3] =
                    [BluetoothTest::Carrier, BluetoothTest::Hopping, BluetoothTest::Packets];
                let at = TESTS.iter().position(|test| *test == self.test).unwrap_or(0);
                self.test = TESTS[around(at, TESTS.len(), by)];
            }
            BluetoothRow::Channel => self.channel = around(self.channel, CHANNELS, by),
            BluetoothRow::Power => self.power = around(self.power, POWERS.len(), by),
            BluetoothRow::Rate => self.is_fast = !self.is_fast,
            BluetoothRow::Pattern => self.pattern = around(self.pattern, PATTERNS.len(), by),
            _ => {}
        }
    }

    fn show_taken(&self, user: &Holder, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let answers = taken_answers(sight);
        let question = Question {
            icon: Icon::Bluetooth,
            thing: Name(user.as_str()),
            words: "",
            by: "",
            answers: &answers,
            selected,
        };
        to.view("bluetooth.taken", &View::new(sight.say(IN_USE), Content::Question(question)));
    }
}

const CANNOT_TEST: Both = Both("Bluetooth test", "Teste Bluetooth");
pub(crate) const IN_USE: Both = Both("In use", "Em uso");

/// To what it takes from somebody else: keep it there, or use it here.
pub(crate) fn taken_answers<'a>(sight: &Sight<'a, Options>) -> [Action<'a>; 2] {
    [Action::press(sight.say(common::KEEP)), Action::press(sight.say(Both("Use here", "Usar aqui"))).commits()]
}

impl Page for Bluetooth {
    fn nature(&self) -> Nature {
        match self.does {
            Does::Nothing => Nature::STILL,
            Does::Listens => at_work(Signal::Working),
            Does::Sends => at_work(Signal::Sending),
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match (&self.stack, &self.user) {
            (None, _) => {
                let looking = sight.say(Both("Checking the radio", "Conferindo o rádio"));
                return to.view("bluetooth", &View::new(sight.say(CANNOT_TEST), Content::Loading(looking)));
            }
            (Some(Stack { is_full: false, version: [major, minor, patch] }), _) => {
                let kind = sight.say(Both("light", "leve"));
                let kind = Text::<24>::from_format(format_args!("{kind} {major}.{minor}.{patch}"));
                let body: Text<48> = fill(sight.say(Both("Yours is {}", "O seu é {}")), &[&kind.as_str()]);
                let heading = sight.say(Both("Needs the full radio stack", "Precisa do rádio completo"));
                let content = Content::Message(icon(Icon::Bluetooth, heading, body.as_str()));
                let action = Some(Action::press(sight.say(GOT_IT)));
                let view = View { action, ..View::new(sight.say(CANNOT_TEST), content) };
                return to.view("bluetooth.cannot", &view);
            }
            (_, Some((user, selected))) => return self.show_taken(user, *selected, to, sight),
            _ => {}
        }
        let change = Action::press(sight.say(common::CHANGE));
        let signal = self.air.signal();
        let packets = self.air.count();
        let channel = Text::<4>::from_format(format_args!("{}", self.channel));
        let power = Text::<8>::from_format(format_args!("{} dB", POWERS[self.power]));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let choice = |name: Both, now: &str, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(sight.say(name), change).detail(Detail::Choice(now.into())));
            };
            let news = |name: Both, now: &str, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::fact(sight.say(name), "").detail(Detail::News(now.into())));
            };
            match self.row_at(at) {
                BluetoothRow::Listen => {
                    let detail = Detail::Switch(self.does == Does::Listens);
                    show(Row::new(sight.say(LISTEN), change).detail(detail));
                }
                BluetoothRow::Send => {
                    let (is_on, send) = (self.does == Does::Sends, Action::press(sight.say(common::SEND)));
                    let action = if is_on { Action::press(sight.say(common::STOP)) } else { send.sends() };
                    show(Row::new(sight.say(common::SEND), action).detail(Detail::Switch(is_on)));
                }
                BluetoothRow::Signal => news(SIGNAL, signal.as_str(), show),
                BluetoothRow::Packets => news(COUNT, packets.as_str(), show),
                BluetoothRow::Test => {
                    let now = match self.test {
                        BluetoothTest::Carrier => CARRIER,
                        BluetoothTest::Hopping => Both("Hopping", "Saltando"),
                        BluetoothTest::Packets => COUNT,
                    };
                    choice(TEST, sight.say(now), show);
                }
                BluetoothRow::Channel => choice(Both("Channel", "Canal"), channel.as_str(), show),
                BluetoothRow::Power => choice(Both("Power", "Potência"), power.as_str(), show),
                BluetoothRow::Rate => {
                    choice(Both("Rate", "Taxa"), if self.is_fast { "2 Mbps" } else { "1 Mbps" }, show);
                }
                BluetoothRow::Pattern => choice(Both("Pattern", "Padrão"), PATTERNS[self.pattern].1, show),
            }
        };
        let back = (self.does != Does::Nothing).then_some(sight.say(common::STOP));
        let list = List { count: self.rows().count(), selected: self.selected, row: &row, empty: None };
        let words = sight.say(Both("{} MHz, channel {}", "{} MHz, canal {}"));
        let name: Text<32> = fill(words, &[&megahertz(self.channel), &self.channel]);
        to.view("bluetooth", &View { back, ..View::new(Name(name.as_str()), Content::Menu(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if let Some((_, selected)) = &mut self.user {
            if is_ok && *selected == 0 {
                return Then::Back;
            }
            if is_ok {
                self.user = None;
                return Then::Here(Change::Opened);
            }
            *selected = step(*selected, 2, touch);
            return MOVED;
        }
        if self.stack.is_none_or(|stack| !stack.is_full) {
            return if is_ok { Then::Back } else { STAY };
        }
        match (self.row_at(self.selected), turned(touch, is_ok)) {
            (BluetoothRow::Listen, Some(_)) => {
                self.begin(if self.does == Does::Listens { Does::Nothing } else { Does::Listens });
                Then::Here(Change::Keys)
            }
            (BluetoothRow::Send, Some(_)) if is_ok => {
                self.begin(if self.does == Does::Sends { Does::Nothing } else { Does::Sends });
                Then::Here(Change::Keys)
            }
            (BluetoothRow::Send | BluetoothRow::Signal | BluetoothRow::Packets, Some(_)) => STAY,
            (row, Some(by)) => {
                self.change(row, by);
                self.selected = self.rows().position(|one| one == row).unwrap_or(0);
                MOVED
            }
            (_, None) => {
                self.selected = step(self.selected, self.rows().count(), touch);
                if self.does == Does::Nothing { MOVED } else { STAY }
            }
        }
    }

    fn stop(&mut self) -> Change {
        self.does = Does::Nothing;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        let (channel, power) = (self.channel as u8, POWERS[self.power]);
        let says = match self.test {
            BluetoothTest::Packets => {
                bench::Bluetooth::Packets { power, is_fast: self.is_fast, pattern: PATTERNS[self.pattern].0 }
            }
            // Who listens stays on one channel.
            BluetoothTest::Carrier | BluetoothTest::Hopping => bench::Bluetooth::Carrier { power },
        };
        let wave = Wave::Bluetooth { channel, says };
        match self.does {
            Does::Nothing => self.stack.is_none().then_some(What::Stack),
            Does::Listens => Some(What::Listen(wave)),
            Does::Sends if self.test == BluetoothTest::Hopping => Some(What::Hop { channel, power }),
            Does::Sends => Some(What::Send(wave)),
        }
    }

    fn longest(&self) -> Option<u32> {
        (self.does == Does::Sends).then_some(LONGEST)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        if let Found::Stack(stack, user) = found {
            (self.stack, self.user) = (Some(stack), user.map(|user| (user, 0)));
            return Change::Opened;
        }
        self.air.hear(&found);
        Change::Stay
    }

    fn stopped(&mut self, packets: u32) -> Change {
        if self.test == BluetoothTest::Packets { self.air.stopped(packets) } else { Change::Stay }
    }

    fn over(&mut self, ending: Ending) -> Change {
        ended(ending, self.does != Does::Nothing, false)
    }

    fn told(&self) -> JobFound<'_> {
        self.air.told(megahertz(self.channel) as u32 * 1000)
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let air = Air {
        sample: Some(Sample { dbm: -87, packets: Some(212) }),
        strongest: Some(-61),
        kilohertz: Some(433_920),
        is_sent: false,
    };
    let subghz = |subghz| Screen::Subghz(subghz);
    let on = |does| Subghz { does, air, ..Subghz::new(0) };
    give("", Place::Subghz, subghz(Subghz::new(0)));
    give("listening", Place::Subghz, subghz(on(Does::Listens)));
    give("sending", Place::Subghz, subghz(Subghz { selected: 1, ..on(Does::Sends) }));
    give("fixed-code", Place::Subghz, subghz(Subghz { selected: 1, test: Test::Code, ..Subghz::new(1) }));
    give("path-that-does-not-fit", Place::Subghz, subghz(Subghz { selected: 6, path: 1, ..Subghz::new(0) }));
    give("", Place::Subghz, subghz(Subghz { refused: Some(Refused::Region), ..Subghz::new(1) }));
    give("not-set", Place::Subghz, subghz(Subghz { refused: Some(Refused::NoRegion), ..Subghz::new(1) }));
    let outside = Subghz { refused: Some(Refused::Failed), is_outside: true, ..Subghz::new(0) };
    give("", Place::Subghz, subghz(outside));

    let bluetooth = |bluetooth| Screen::Bluetooth(bluetooth);
    give("looking", Place::Bluetooth, bluetooth(Bluetooth::new()));
    let light = Some(Stack { is_full: false, version: [1, 20, 0] });
    give("", Place::Bluetooth, bluetooth(Bluetooth { stack: light, ..Bluetooth::new() }));
    let user = Some((Holder::of("Pixel 8"), 0));
    give("", Place::Bluetooth, bluetooth(Bluetooth { user, ..Bluetooth::ready() }));
    give("", Place::Bluetooth, bluetooth(Bluetooth::ready()));
    let sends = Bluetooth { selected: 1, does: Does::Sends, air, ..Bluetooth::ready() };
    give("sending", Place::Bluetooth, bluetooth(sends));
    let packets = Bluetooth { selected: 8, test: BluetoothTest::Packets, ..Bluetooth::ready() };
    give("packets", Place::Bluetooth, bluetooth(packets));
}
