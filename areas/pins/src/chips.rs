// SPDX-License-Identifier: GPL-3.0-only

//! The chips on two wires: which addresses answer, what they may be, and what is in one of them.

use oxiflipper_design::{
    Action, Bytes, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Page as Sheet, Picture, Reading,
    Row, Scroll, Signal, Text, Touch, View, leap,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Ending, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    options::Options,
    tool::{Near, TWO_WIRES, Tool, Went, is_back, is_move, is_upright, message, wires},
    words,
    work::{ChipPart, Does, Found, Keep, Many, Register},
};

const DISPLAY: Both = Both("Display", "Tela");
const CLOCK: Both = Both("Clock", "Relógio");
const MEMORY: Both = Both("Memory", "Memória");
const SENSOR: Both = Both("Sensor", "Sensor");
const MOTION: Both = Both("Motion", "Movimento");
const PORT: Both = Both("Port", "Porta");
const ENERGY: Both = Both("Power", "Energia");
const AUDIO: Both = Both("Audio", "Áudio");

const NO_ANSWER: Both = Both("No answer", "Sumiu");
const UNKNOWN: Both = Both("Unknown", "Sem nome");
const LOOKING_FOR: Both = Both("Looking for chips", "Procurando chips");
const LINES_LOW: Both = Both("The lines are low", "Linhas em nível baixo");
const CHECK_POWER: Both = Both("Check the power and the ground", "Confira a energia e o terra");
const MAYBE: Both = Both("Maybe", "Talvez");
const WRITE_TO: Both = Both("Write to", "Escrever em");
const READ_FROM: Both = Both("Read from", "Ler de");
const REGISTERS: Both = Both("Registers", "Registros");
const NOT_READ: Both = Both("Not read", "Não lidos");
const STOPPED_ANSWERING: Both = Both("It stopped answering", "Parou de responder");
const READING: Both = Both("Reading", "Lendo");
const READ: Both = Both("Read", "Ler");
const WRITING: Both = Both("Writing", "Gravando");
const WRITTEN: Both = Both("Written", "Gravado");
const NOT_WRITTEN: Both = Both("Not written", "Não gravou");

/// I2C keeps those under and over these for itself.
pub(crate) const ADDRESSES: core::ops::RangeInclusive<u8> = 0x08..=0x77;

/// What a chip with an address may be, and the models that have it. From the datasheets of what is sold for makers. The
/// first kind is the one that people have most, and a chip that is none of these has no kind.
const KNOWN: &[(core::ops::RangeInclusive<u8>, Both, &str)] = &[
    (0x0C..=0x0E, MOTION, "AK8963, MAG3110"),
    (0x10..=0x10, SENSOR, "VEML7700, VEML6075"),
    (0x11..=0x11, AUDIO, "ES8388, Si4713"),
    (0x18..=0x19, MOTION, "LIS3DH, MCP9808"),
    (0x1A..=0x1B, AUDIO, "WM8960, ES7210"),
    (0x1C..=0x1D, MOTION, "ADXL345, MMA8452, LSM303"),
    (0x1E..=0x1E, MOTION, "HMC5883L, LSM303"),
    (0x20..=0x22, PORT, "MCP23017, PCF8574, TCA9555"),
    (0x23..=0x23, SENSOR, "BH1750, MCP23017, PCF8574"),
    (0x24..=0x24, PORT, "PN532, MCP23017, PCF8574"),
    (0x25..=0x26, PORT, "MCP23017, PCF8574"),
    (0x27..=0x27, DISPLAY, "LCD PCF8574, MCP23017"),
    (0x28..=0x28, MOTION, "BNO055, MFRC522"),
    (0x29..=0x29, SENSOR, "VL53L0X, TSL2591, TCS34725"),
    (0x34..=0x34, ENERGY, "AXP192, AXP2101"),
    (0x35..=0x35, ENERGY, "AXP202"),
    (0x36..=0x36, ENERGY, "MAX17048, AS5600"),
    (0x38..=0x38, SENSOR, "AHT20, FT6236, PCF8574A"),
    (0x39..=0x39, SENSOR, "APDS-9960, TSL2561"),
    (0x3A..=0x3B, PORT, "PCF8574A"),
    (0x3C..=0x3D, DISPLAY, "SSD1306, SH1106"),
    (0x3E..=0x3E, DISPLAY, "ST7032, PCF8574A"),
    (0x3F..=0x3F, DISPLAY, "LCD PCF8574A"),
    (0x40..=0x40, SENSOR, "INA219, HTU21D, PCA9685"),
    (0x41..=0x43, SENSOR, "INA219, PCA9685"),
    (0x44..=0x45, SENSOR, "SHT31, INA219"),
    (0x48..=0x4B, SENSOR, "ADS1115, TMP102, LM75"),
    (0x50..=0x50, MEMORY, "24C EEPROM, FRAM"),
    (0x51..=0x51, CLOCK, "PCF8563, 24C EEPROM"),
    (0x52..=0x52, CLOCK, "RV-3028, 24C EEPROM, nunchuk"),
    (0x53..=0x53, MOTION, "ADXL345, 24C EEPROM"),
    (0x54..=0x57, MEMORY, "24C EEPROM"),
    (0x58..=0x59, SENSOR, "SGP30, SGP40"),
    (0x5A..=0x5B, SENSOR, "MLX90614, MPR121, CCS811"),
    (0x5C..=0x5D, SENSOR, "LPS22, BH1750, AM2320"),
    (0x60..=0x60, AUDIO, "Si5351, TEA5767, MCP4725"),
    (0x61..=0x61, SENSOR, "SCD30, MCP4725"),
    (0x62..=0x62, SENSOR, "SCD40, MCP4725"),
    (0x63..=0x63, AUDIO, "Si4703, Si4713"),
    (0x68..=0x68, CLOCK, "DS3231, DS1307, MPU-6050"),
    (0x69..=0x69, MOTION, "MPU-6050, BMI160"),
    (0x6A..=0x6B, MOTION, "LSM6DS3, BQ25896"),
    (0x70..=0x70, DISPLAY, "HT16K33, TCA9548A, SHTC3"),
    (0x71..=0x75, DISPLAY, "HT16K33, TCA9548A"),
    (0x76..=0x77, SENSOR, "BME280, BMP280, BMP180"),
];

pub(crate) fn known(address: u8) -> Option<(Both, &'static str)> {
    let known = KNOWN.iter().find(|(addresses, ..)| addresses.contains(&address));
    known.map(|(_, kind, models)| (*kind, *models))
}

#[derive(Stays)]
pub(crate) struct Chips {
    /// Every address that answered since this opened.
    seen: u128,
    /// Those that answer now.
    pub answers: u128,
    /// The address of the row, so that a chip that comes later does not take its place. After a stop the last row is
    /// none.
    selected: Option<u8>,
    is_on: bool,
    pub is_low: bool,
    chip: Option<Chip>,
}

#[derive(Stays)]
pub(crate) struct Chip {
    part: ChipPart,
    /// What it has, or what a program gives it.
    registers: [u8; 256],
    /// How many of them are there. They come from the first on.
    count: usize,
    state: State,
    scroll: Scroll,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum State {
    Still,
    Reading,
    /// It answered before, and does not any more.
    Gone,
    /// A program gave it the bytes of the part.
    Writing,
    Written,
    NotWritten,
}

impl Chip {
    const fn new(address: u8) -> Self {
        Self::part(ChipPart::first(address))
    }

    const fn part(part: ChipPart) -> Self {
        Self { part, registers: [0; 256], count: 0, state: State::Still, scroll: Scroll::down(0) }
    }

    const fn is_read(&self) -> bool {
        self.count != 0 && self.count == self.part.count as usize
    }

    const fn is_working(&self) -> bool {
        matches!(self.state, State::Reading | State::Writing)
    }

    /// The bytes that are there.
    pub fn read(&self) -> &[u8] {
        self.registers.get(..self.count).unwrap_or_default()
    }

    /// How many bytes it took from a program.
    pub fn written(&self) -> usize {
        if self.state == State::Written { self.part.count.into() } else { 0 }
    }

    pub fn models(&self) -> &'static str {
        known(self.part.address).map_or("", |(_, models)| models)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let address = self.part.address;
        let title = name(address);
        let title = Name(title.as_str());
        let read = Action::press(sight.say(READ));
        if self.is_read() {
            let byte = |at: usize| self.registers.get(at).copied();
            let bytes = Bytes { count: self.count, byte: &byte, name: None };
            let page = Sheet::of(Reading::Bytes(bytes), &self.scroll);
            let action = Some(Action::press(sight.say(words::SAVE)));
            return to.view("chip.registers", &View { action, ..View::new(title, Content::Page(page)) });
        }
        let back = Some(sight.say(common::STOP));
        let is_gone = match self.state {
            State::Reading => {
                let content = Content::Loading(sight.say(READING));
                return to.view("chip.reading", &View { back, ..View::new(title, content) });
            }
            State::Writing => {
                let content = Content::Loading(sight.say(WRITING));
                return to.view("chip.writing", &View { back, ..View::new(title, content) });
            }
            State::Written => {
                return to.view(
                    "chip.written",
                    &View::new(title, message(Picture::Icon(Icon::Check), sight.say(WRITTEN), "")),
                );
            }
            State::NotWritten => {
                let content =
                    message(Picture::Icon(Icon::Warning), sight.say(NOT_WRITTEN), sight.say(words::CHECK_WIRES));
                let again = Action::press(sight.say(common::TRY_AGAIN)).sends();
                return to.view("chip.written", &View { action: Some(again), ..View::new(title, content) });
            }
            State::Still => false,
            State::Gone => true,
        };
        let (write, read_from) = (hex(address << 1), hex(address << 1 | 1));
        let registers = sight.say(if is_gone { STOPPED_ANSWERING } else { NOT_READ });
        let facts = [
            Fact::new(sight.say(MAYBE), self.models()),
            Fact::new(sight.say(WRITE_TO), write.as_str()),
            Fact::new(sight.say(READ_FROM), read_from.as_str()),
            Fact::new(sight.say(REGISTERS), registers),
        ];
        let facts = if known(address).is_some() { &facts } else { facts.get(1..).unwrap_or_default() };
        let details = Details { facts, scroll: &self.scroll };
        to.view("chip", &View { action: Some(read), ..View::new(title, Content::Details(details)) });
    }
}

/// `0x3C`.
fn hex(byte: u8) -> Text<8> {
    Text::from_format(format_args!("0x{byte:02X}"))
}

pub(crate) fn name(address: u8) -> Text<8> {
    hex(address)
}

const fn bit(address: u8) -> u128 {
    1 << (address & 0x7F)
}

impl Chips {
    /// It looks at once.
    pub const fn new() -> Self {
        let (seen, answers, selected, chip) = (0, 0, None, None);
        Self { seen, answers, selected, is_on: true, is_low: false, chip }
    }

    /// One of them, as a program asked for it.
    pub fn reading(part: ChipPart) -> Self {
        Self::with(Chip { state: State::Reading, ..Chip::part(part) })
    }

    /// The same, for bytes that it takes.
    pub fn writing(address: u8, from: Register, bytes: &[u8]) -> Self {
        let mut chip = Chip::part(ChipPart { address, from, count: 0 });
        let bytes = chip.registers.iter_mut().zip(bytes);
        chip.part.count = bytes.map(|(place, byte)| *place = *byte).count() as u16;
        Self::with(Chip { state: State::Writing, ..chip })
    }

    fn with(chip: Chip) -> Self {
        Self { is_on: false, chip: Some(chip), ..Self::new() }
    }

    pub const fn chip(&self) -> Option<&Chip> {
        self.chip.as_ref()
    }

    /// All that answered.
    pub fn addresses(&self) -> impl Iterator<Item = u8> + Clone + use<> {
        let seen = self.seen;
        (0..0x80).filter(move |address| seen & bit(*address) != 0)
    }

    fn count(&self) -> usize {
        self.seen.count_ones() as usize
    }

    fn rows(&self) -> usize {
        self.count() + usize::from(!self.is_on && self.seen != 0)
    }

    fn row(&self) -> usize {
        match self.selected {
            Some(selected) => self.addresses().position(|address| address == selected).unwrap_or(0),
            None if self.is_on => 0,
            None => self.count(),
        }
    }

    fn look(&mut self) -> Went {
        (self.is_on, self.is_low) = (true, false);
        self.selected = self.selected.or_else(|| self.addresses().next());
        Change::Moved.into()
    }
}

impl Tool for Chips {
    fn nature(&self) -> Nature {
        let says = match &self.chip {
            Some(Chip { state: State::Writing, .. }) => Says::Signal(Signal::Sending),
            Some(Chip { state: State::Reading, .. }) => Says::Signal(Signal::Working),
            None if self.is_on => Says::Signal(Signal::Working),
            _ => Says::Nothing,
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(chip) = &self.chip {
            return chip.show(to, sight);
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(address) = self.addresses().nth(at) else {
                return show(Row::of(Action::press(sight.say(words::FIND))));
            };
            // What it may be says more than its address, so it comes first.
            let kind = known(address).map(|(kind, _)| sight.say(kind));
            let name = match kind {
                Some(kind) => Text::<24>::from_format(format_args!("{kind} {}", name(address).as_str())),
                None => Text::of(name(address).as_str()),
            };
            let value = match kind {
                _ if self.answers & bit(address) == 0 => sight.say(NO_ANSWER),
                Some(_) => "",
                None => sight.say(UNKNOWN),
            };
            let open = Action::press(sight.say(common::OPEN));
            show(Row::new(Name(name.as_str()), open).detail(Detail::News(value.into())));
        };
        let empty = if self.is_low {
            let picture = if self.is_on { Picture::Receiving(Icon::Pins) } else { Picture::Icon(Icon::Pins) };
            Message { picture, heading: sight.say(LINES_LOW), body: sight.say(CHECK_POWER), progress: None }
        } else {
            wires(TWO_WIRES, self.is_on, sight)
        };
        let list = List { count: self.rows(), selected: self.row(), row: &row, empty: Some(empty) };
        let find = (!self.is_on && self.seen == 0).then(|| Action::press(sight.say(words::FIND)));
        let back = self.is_on.then(|| sight.say(common::STOP));
        let is_looking = self.is_on && self.seen == 0 && !self.is_low && !is_upright(sight);
        let title = sight.say(if is_looking { LOOKING_FOR } else { words::CHIPS });
        to.view("chips", &View { action: find, back, ..View::new(title, Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return self.stop();
        }
        if let Some(chip) = &mut self.chip {
            if is_ok && chip.is_read() {
                let address = chip.part.address;
                return Went::Save(Keep::Chip { address }, Line::from_format(format_args!("Chip {address:02X}")));
            }
            if is_ok && matches!(chip.state, State::Still | State::Gone) {
                chip.state = State::Reading;
                return Change::Opened.into();
            }
            if is_ok && chip.state == State::NotWritten {
                chip.state = State::Writing;
                return Change::Opened.into();
            }
            chip.scroll.touch(touch);
            return Change::Stay.into();
        }
        if is_ok {
            let Some(address) = self.addresses().nth(self.row()) else { return self.look() };
            (self.selected, self.chip) = (Some(address), Some(Chip::new(address)));
            return Change::Opened.into();
        }
        if !is_move(touch) || self.seen == 0 {
            return Change::Stay.into();
        }
        self.selected = self.addresses().nth(leap(self.row(), self.rows(), touch));
        Change::Moved.into()
    }

    fn stop(&mut self) -> Went {
        match &mut self.chip {
            Some(chip) if chip.is_working() => (chip.state, chip.count) = (State::Still, 0),
            Some(_) => self.chip = None,
            None if self.is_on => {
                self.selected = self.selected.or_else(|| self.addresses().next());
                self.is_on = false;
            }
            None => return Went::Back,
        }
        Change::Returned.into()
    }

    fn again(&mut self) {
        match &mut self.chip {
            Some(chip) => chip.state = State::Reading,
            None => self.is_on = true,
        }
    }

    fn does(&self) -> Option<Does> {
        match &self.chip {
            Some(Chip { part, state: State::Reading, .. }) => Some(Does::ReadChip(*part)),
            Some(Chip { part, registers, state: State::Writing, .. }) => {
                let (bytes, _) = Many::new(registers.get(..part.count.into()).unwrap_or(registers));
                Some(Does::WriteChip { address: part.address, at: part.from, bytes })
            }
            Some(_) => None,
            None => self.is_on.then_some(Does::FindChips),
        }
    }

    fn begins(&mut self, _: &Does) {
        if let Some(chip) = &mut self.chip {
            (chip.count, chip.scroll) = (0, Scroll::default());
        }
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match (told, &mut self.chip) {
            (Told::Found(Found::Chips(answers)), None) => {
                let is_new = answers & !self.seen != 0;
                (self.answers, self.seen, self.is_low) = (answers, self.seen | answers, false);
                self.selected = self.selected.or_else(|| self.addresses().next());
                if is_new { Change::Heard(Signal::Done) } else { Change::Stay }.into()
            }
            (Told::Found(Found::LinesLow), None) => {
                (self.answers, self.is_low) = (0, true);
                Change::Stay.into()
            }
            (Told::Found(Found::Registers { at, bytes }), Some(chip)) => {
                let at = usize::from(at);
                if let Some(place) = chip.registers.get_mut(at..at + bytes.len()) {
                    place.copy_from_slice(&bytes);
                    // The last piece can be longer than what was asked for.
                    chip.count = (at + bytes.len()).min(chip.part.count.into());
                }
                Change::Progress.into()
            }
            (Told::Over(ending), Some(chip)) => {
                let is_done = ending == Ending::Done;
                chip.state = match chip.state {
                    State::Writing if is_done => State::Written,
                    State::Writing => State::NotWritten,
                    _ if ending == Ending::Failed(ProblemCode::NotFound) => State::Gone,
                    _ => State::Still,
                };
                if !is_done {
                    chip.count = 0;
                }
                Change::Opened.into()
            }
            (Told::Over(_), None) => {
                self.is_on = false;
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

impl Chips {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let all = bit(0x3C) | bit(0x57) | bit(0x68) | bit(0x0F);
        let some = |is_on, selected| Self { seen: all, answers: all & !bit(0x57), is_on, selected, ..Self::new() };
        let chip = |chip| Self { chip: Some(chip), ..some(true, Some(0x3C)) };
        give("", Self::new());
        give("low", Self { is_low: true, ..Self::new() });
        give("stopped", Self { is_on: false, ..Self::new() });
        give("some", some(true, Some(0x3C)));
        give("some-stopped", some(false, None));
        give("", chip(Chip::new(0x3C)));
        give("unknown", chip(Chip::new(0x0F)));
        give("gone", chip(Chip { state: State::Gone, ..Chip::new(0x68) }));
        give("", chip(Chip { state: State::Reading, ..Chip::new(0x68) }));
        let mut read = Chip::new(0x68);
        for (at, register) in read.registers.iter_mut().enumerate() {
            *register = (at * 37 % 251) as u8;
        }
        give("", chip(Chip { count: 256, ..read }));
        give("", chip(Chip { state: State::Writing, ..Chip::new(0x50) }));
        give("", chip(Chip { state: State::Written, ..Chip::new(0x50) }));
        give("not", chip(Chip { state: State::NotWritten, ..Chip::new(0x50) }));
    }
}
