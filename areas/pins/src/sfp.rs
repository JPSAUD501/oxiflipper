// SPDX-License-Identifier: GPL-3.0-only

//! An SFP module for a network: who made it, what it can do, and how warm and how bright it is right now. The places of
//! the fields are those of SFF-8472.

use core::fmt::Write as _;

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Line, Name, Picture, Scroll, Signal, Text, Touch, View};
use oxiflipper_ui::{Both, Change, Decimal, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    options::{Options, same},
    tool::{Near, TWO_WIRES, Tool, Went, is_back, is_upright, message, wires},
    words,
    work::{Does, Found, Keep, NoModule},
};

const LOOKING_FOR: Both = Both("Looking for a module", "Procurando módulo");
const NO_SENSE: Both = Both("It answers, but makes no sense", "Responde, mas não faz sentido");
const MAKER: Both = Both("Maker", "Fabricante");
const PART: Both = Both("Part", "Modelo");
const SERIAL_NUMBER: Both = Both("Serial number", "N. de série");
const REVISION: Both = Both("Revision", "Revisão");
const MADE_ON: Both = Both("Made on", "Fabricado em");
const TYPE: Both = Both("Type", "Tipo");
const CONNECTOR: Both = Both("Connector", "Conector");
const WAVELENGTH: Both = Both("Wavelength", "Onda");
const REACH_SINGLE: Both = Both("Reach, single", "Alcance mono");
const REACH_OM1: Both = Both("Reach, OM1", "Alcance OM1");
const REACH_OM2: Both = Both("Reach, OM2", "Alcance OM2");
const REACH_OM3: Both = Both("Reach, OM3", "Alcance OM3");
const REACH_OM4: Both = Both("Reach, OM4", "Alcance OM4");
const REACH_COPPER: Both = Both("Copper reach", "Cobre até");
const MAKER_CODE: Both = Both("Maker code", "Cód. fabric.");
const TEMPERATURE: Both = Both("Temperature", "Temperatura");
const LASER_CURRENT: Both = Both("Laser curr.", "Corr. laser");
const LIGHT_OUT: Both = Both("Light out", "Luz enviada");
const LIGHT_IN: Both = Both("Light in", "Luz recebida");
const TAKEN_OUT: Both = Both("Taken out", "Retirado");
const UNKNOWN: Both = Both("Unknown", "Desconhecido");
const NO_CONNECTOR: Both = Both("No separable connector", "Sem conector");

/// The most facts that a module has.
const FACTS: usize = 24;

/// What a module says about itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Module {
    /// The first 96 bytes at 0x50.
    id: [u8; Self::ID],
    live: Option<Live>,
}

/// What it measures, as it is measured by the module itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Live {
    /// In 256ths of a degree Celsius.
    temperature: i16,
    /// In tenths of a millivolt.
    voltage: u16,
    /// In 2 µA.
    current: u16,
    /// In tenths of a microwatt.
    light_out: u16,
    light_in: u16,
}

impl Module {
    /// How much of it there is to read at 0x50.
    pub const ID: usize = 96;
    /// How much of what it measures there is to read at 0x51.
    pub const LIVE: usize = 106;

    /// There is none when these bytes are of no module.
    pub fn new(id: [u8; Self::ID]) -> Option<Self> {
        let is_known = matches!(id[0], 1..=3);
        let is_text = id[20..36].iter().chain(&id[40..56]).all(|byte| matches!(byte, 0 | 0x20..=0x7E));
        (is_known && is_text).then_some(Self { id, live: None })
    }

    /// Whether there is something to read at 0x51, by the address that every such module has.
    pub const fn measures(&self) -> bool {
        self.id[92] & 0x40 != 0 && self.id[92] & 0x04 == 0
    }

    /// Takes what was read at 0x51.
    pub fn measure(self, from: &[u8; Self::LIVE]) -> Self {
        let word = |at: usize| u16::from_be_bytes([from[at], from[at + 1]]);
        // Some give what they measure as it is, and the numbers to make it right are at 56 to 95.
        let is_raw = self.id[92] & 0x10 != 0;
        let line = |value: u16, at: usize| {
            let (slope, offset) = (i64::from(word(at)), i64::from(word(at + 2) as i16));
            if is_raw { (i64::from(value) * slope / 256 + offset).clamp(0, 0xFFFF) as u16 } else { value }
        };
        let raw = word(96) as i16;
        let temperature = if is_raw {
            let (slope, offset) = (i64::from(word(84)), i64::from(word(86) as i16));
            (i64::from(raw) * slope / 256 + offset).clamp(i16::MIN.into(), i16::MAX.into()) as i16
        } else {
            raw
        };
        let live = Live {
            temperature,
            voltage: line(word(98), 88),
            current: line(word(100), 76),
            light_out: line(word(102), 80),
            light_in: if is_raw { received(from, word(104)) } else { word(104) },
        };
        Self { live: Some(live), ..self }
    }

    pub const fn id(&self) -> &[u8; Self::ID] {
        &self.id
    }

    fn text(&self, from: usize, to: usize) -> &str {
        let bytes = self.id.get(from..to).unwrap_or_default();
        core::str::from_utf8(bytes).unwrap_or_default().trim_matches([' ', '\0'])
    }

    pub fn maker(&self) -> &str {
        self.text(20, 36)
    }

    pub fn part(&self) -> &str {
        self.text(40, 56)
    }

    pub fn serial_number(&self) -> &str {
        self.text(68, 84)
    }

    /// Year, month and day: `211119`.
    pub fn made_on(&self) -> &str {
        self.text(84, 90)
    }

    /// Both sums, of what every module has and of what only this one has.
    pub fn is_right(&self) -> bool {
        let is_right = |from: usize, at: usize| {
            let sum = self.id[from..at].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
            sum == self.id[at]
        };
        is_right(0, 63) && is_right(64, 95)
    }

    /// Two of them are the same module when what they are is the same, whatever they measure.
    fn is_same(&self, other: &Self) -> bool {
        self.id == other.id
    }

    pub(crate) fn connector(&self) -> Both {
        match self.id[2] {
            0x01 => same("SC"),
            0x02 => same("Fibre Channel Style 1"),
            0x03 => same("Fibre Channel Style 2"),
            0x04 => same("BNC/TNC"),
            0x05 => same("Fibre Channel Coax"),
            0x06 => same("Fiber Jack"),
            0x07 => same("LC"),
            0x08 => same("MT-RJ"),
            0x09 => same("MU"),
            0x0A => same("SG"),
            0x0B => same("Optical Pigtail"),
            0x0C => same("MPO 1x12"),
            0x0D => same("MPO 2x16"),
            0x20 => same("HSSDC II"),
            0x21 => same("Copper Pigtail"),
            0x22 => same("RJ45"),
            0x23 => NO_CONNECTOR,
            0x24 => same("MXC 2x16"),
            0x25 => same("CS"),
            0x26 => same("SN"),
            0x27 => same("MPO 2x12"),
            0x28 => same("MPO 1x16"),
            _ => UNKNOWN,
        }
    }

    /// Gives each fact that is there, for a screen and for a file.
    pub(crate) fn facts(&self, say: &dyn Fn(Both) -> &'static str, give: &mut dyn FnMut(&'static str, &str)) {
        let (id, point) = (&self.id, say(Decimal::POINT));
        let mut give = |name: Both, value: &str| {
            if !value.is_empty() {
                give(say(name), value);
            }
        };
        give(MAKER, self.maker());
        give(PART, self.part());
        give(SERIAL_NUMBER, self.serial_number());
        give(REVISION, self.text(56, 60));
        let date = self.made_on();
        if let (6, Some(year), Some(month), Some(day)) = (date.len(), date.get(..2), date.get(2..4), date.get(4..6)) {
            give(MADE_ON, format(format_args!("20{year}-{month}-{day}")).as_str());
        }
        give(
            TYPE,
            match id[0] {
                1 => "GBIC",
                2 => "SFF",
                _ => "SFP/SFP+",
            },
        );
        give(CONNECTOR, say(self.connector()));
        // A cable has no light, and says what it is made of there.
        let is_cable = id[8] & 0x0C != 0;
        let wave = u16::from_be_bytes([id[60], id[61]]);
        if wave != 0 && !is_cable {
            give(WAVELENGTH, format(format_args!("{wave} nm")).as_str());
        }
        match u32::from(id[12]) {
            0 => {}
            rate @ ..10 => give(words::SPEED, format(format_args!("{} Mbit/s", rate * 100)).as_str()),
            rate => give(words::SPEED, format(format_args!("{}{point}{} Gbit/s", rate / 10, rate % 10)).as_str()),
        }
        if id[14] != 0 {
            give(REACH_SINGLE, format(format_args!("{} km", id[14])).as_str());
        }
        let copper = if is_cable { (REACH_COPPER, 18, 1) } else { (REACH_OM4, 18, 10) };
        for (name, at, metres) in [(REACH_OM1, 17, 10), (REACH_OM2, 16, 10), (REACH_OM3, 19, 10), copper] {
            if id[at] != 0 {
                give(name, format(format_args!("{} m", u32::from(id[at]) * metres)).as_str());
            }
        }
        give(MAKER_CODE, format(format_args!("{:02X}:{:02X}:{:02X}", id[37], id[38], id[39])).as_str());
        give(words::CHECKSUM, say(if self.is_right() { words::RIGHT } else { words::WRONG }));
        let names = [TEMPERATURE, words::VOLTAGE, LASER_CURRENT, LIGHT_OUT, LIGHT_IN];
        for (name, value) in names.into_iter().zip(self.measured(point).iter().flatten()) {
            give(name, value.as_str());
        }
    }

    /// How warm it is, its voltage, the current of its laser, and the light that goes out and that comes in.
    pub(crate) fn measured(&self, point: &str) -> Option<[Text<32>; 5]> {
        let live = self.live.as_ref()?;
        let degrees = i32::from(live.temperature) * 10 / 256;
        let sign = if degrees < 0 { "-" } else { "" };
        let degrees = degrees.unsigned_abs();
        let (volts, current) = (live.voltage / 100, live.current / 50);
        Some([
            format(format_args!("{sign}{}{point}{} °C", degrees / 10, degrees % 10)),
            format(format_args!("{}{point}{:02} V", volts / 100, volts % 100)),
            format(format_args!("{}{point}{} mA", current / 10, current % 10)),
            decibels(live.light_out, point),
            decibels(live.light_in, point),
        ])
    }

    /// The name that a file of it could have.
    fn name(&self) -> Line {
        let line = Line::from_format(format_args!("{} {} {}", self.maker(), self.part(), self.serial_number()));
        Line::of(line.as_str().trim())
    }
}

fn format(value: core::fmt::Arguments<'_>) -> Text<32> {
    Text::from_format(value)
}

/// The light that comes in, for a module that gives it raw: a sum of powers, with factors that are floats.
fn received(from: &[u8; Module::LIVE], raw: u16) -> u16 {
    let factor = |at: usize| f32::from_be_bytes([from[at], from[at + 1], from[at + 2], from[at + 3]]);
    // From the fourth power at 56 to the constant at 72.
    let sum = (0..5).fold(0.0, |sum, power| sum * f32::from(raw) + factor(56 + 4 * power));
    sum.clamp(0.0, 65535.0) as u16
}

/// `-2.1 dBm`, from tenths of a microwatt.
fn decibels(light: u16, point: &str) -> Text<32> {
    if light == 0 {
        return Text::of("-");
    }
    // The logarithm to the base of 2 in 65536ths, a bit at a time: the square of a number has twice its logarithm.
    let whole = light.ilog2();
    let mut part = (u64::from(light) << 31) >> whole;
    let mut log = whole;
    for _ in 0..16 {
        part = (part * part) >> 31;
        let is_over = part >> 32 != 0;
        log = log << 1 | u32::from(is_over);
        if is_over {
            part >>= 1;
        }
    }
    // Ten times the logarithm to the base of 10, in tenths, over a milliwatt, which is 10000 of these.
    let tenths = (i64::from(log) * 1_000_000 / 332_193 * 10 + (1 << 15)) >> 16;
    let tenths = tenths - 400;
    let sign = if tenths < 0 { "-" } else { "" };
    let tenths = tenths.unsigned_abs();
    format(format_args!("{sign}{}{point}{} dBm", tenths / 10, tenths % 10))
}

#[derive(Stays)]
pub(crate) struct Sfp {
    pub module: Option<Module>,
    /// It is not there any more.
    is_out: bool,
    is_nonsense: bool,
    is_on: bool,
    scroll: Scroll,
    /// All that the module says about itself, a fact on each line, for a program.
    pub facts: Text<512>,
}

impl Sfp {
    pub fn new() -> Self {
        let (module, scroll) = (None, Scroll::default());
        Self { module, is_out: false, is_nonsense: false, is_on: true, scroll, facts: Text::default() }
    }

    pub fn say_facts(&mut self) {
        self.facts = Text::default();
        let (Some(module), facts) = (&self.module, &mut self.facts) else { return };
        module.facts(&|Both(words, _)| words, &mut |name, value| {
            // A line that is cut would say something else.
            if facts.as_str().len() + name.len() + value.len() + 3 <= 512 {
                let space = if facts.as_str().is_empty() { "" } else { "\n" };
                let _ = write!(facts, "{space}{name}: {value}");
            }
        });
    }

    fn show_module(&self, module: &Module, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let mut facts: [(&'static str, Text<32>); FACTS] = core::array::from_fn(|_| ("", Text::default()));
        let mut count = 0;
        let mut give = |name: &'static str, value: &str| {
            if let Some(place) = facts.get_mut(count) {
                *place = (name, Text::of(value));
                count += 1;
            }
        };
        if self.is_out {
            give(words::MODULE.of(sight.language()), sight.say(TAKEN_OUT));
        }
        module.facts(&|words| words.of(sight.language()), &mut give);
        let facts: [Fact<'_>; FACTS] = core::array::from_fn(|at| {
            let (name, value) = &facts[at];
            Fact::new(name, value.as_str())
        });
        let title = Line::from_format(format_args!("{} {}", module.maker(), module.part()));
        let title = title.as_str().trim();
        let details = Details { facts: facts.get(..count).unwrap_or_default(), scroll: &self.scroll };
        let action = Some(Action::press(sight.say(words::SAVE)));
        let back = self.is_on.then(|| sight.say(common::STOP));
        to.view("sfp", &View { action, back, ..View::new(Name(title), Content::Details(details)) });
    }
}

impl Tool for Sfp {
    fn nature(&self) -> Nature {
        let says = if self.is_on { Says::Signal(Signal::Working) } else { Says::Nothing };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(module) = &self.module {
            return self.show_module(module, to, sight);
        }
        let back = self.is_on.then(|| sight.say(common::STOP));
        let action = (!self.is_on).then(|| Action::press(sight.say(words::FIND)));
        let content = if self.is_nonsense {
            let picture = if self.is_on { Picture::Receiving(Icon::Pins) } else { Picture::Icon(Icon::Pins) };
            message(picture, sight.say(NO_SENSE), sight.say(words::CHECK_WIRES))
        } else {
            Content::Message(wires(TWO_WIRES, self.is_on, sight))
        };
        let is_looking = self.is_on && !self.is_nonsense && !is_upright(sight);
        let title = sight.say(if is_looking { LOOKING_FOR } else { words::SFP });
        to.view("sfp", &View { action, back, ..View::new(title, content) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return self.stop();
        }
        match &self.module {
            Some(module) if is_ok => Went::Save(Keep::Module, module.name()),
            None if is_ok => {
                self.is_on = true;
                Change::Moved.into()
            }
            _ => {
                self.scroll.touch(touch);
                Change::Stay.into()
            }
        }
    }

    fn stop(&mut self) -> Went {
        if !self.is_on {
            return Went::Back;
        }
        self.is_on = false;
        Change::Returned.into()
    }

    fn again(&mut self) {
        self.is_on = true;
    }

    fn does(&self) -> Option<Does> {
        self.is_on.then_some(Does::FindSfp)
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Sfp(Ok(module))) => {
                let is_same = self.module.as_ref().is_some_and(|before| before.is_same(&module));
                (self.module, self.is_out) = (Some(module), false);
                if is_same {
                    return Change::Stay.into();
                }
                self.scroll = Scroll::default();
                Change::Heard(Signal::Done).into()
            }
            Told::Found(Found::Sfp(Err(why))) => {
                (self.is_out, self.is_nonsense) = (self.module.is_some(), why == NoModule::Nonsense);
                Change::Stay.into()
            }
            Told::Over(_) => {
                self.is_on = false;
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

/// A made-up module, for the pictures and the tests.
fn made_up() -> [u8; Module::ID] {
    let mut id = [0; Module::ID];
    (id[0], id[2], id[12], id[14], id[92]) = (3, 7, 103, 10, 0x68);
    id[20..36].copy_from_slice(b"ACME OPTICS     ");
    id[37..40].copy_from_slice(&[0x00, 0x1B, 0x21]);
    id[40..56].copy_from_slice(b"SFP-10G-LR      ");
    id[56..60].copy_from_slice(b"A2  ");
    id[60..62].copy_from_slice(&1310u16.to_be_bytes());
    id[68..84].copy_from_slice(b"AO2147X0093     ");
    id[84..92].copy_from_slice(b"211119  ");
    let sum = |id: &[u8]| id.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    id[63] = sum(&id[..63]);
    id[95] = sum(&id[64..95]);
    id
}

impl Sfp {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let live = Live { temperature: 0x2380, voltage: 33_010, current: 18_200, light_out: 6166, light_in: 0 };
        let module = Module::new(made_up()).map(|module| Module { live: Some(live), ..module });
        give("", Self::new());
        give("nonsense", Self { is_nonsense: true, ..Self::new() });
        give("stopped", Self { is_on: false, ..Self::new() });
        give("module", Self { module, ..Self::new() });
        give("taken-out", Self { module, is_out: true, ..Self::new() });
    }
}

#[cfg(test)]
mod tests {
    use super::{Both, Module, decibels, made_up};

    /// Only from our reading of SFF-8472: no module was at hand.
    #[test]
    fn a_module_says_what_it_is() {
        let module = Module::new(made_up()).expect("it is one");
        let mut measured = [0; Module::LIVE];
        measured[96..106].copy_from_slice(&[0xFE, 0x80, 0x80, 0xE8, 0x07, 0xD0, 0x27, 0x10, 0x00, 0x01]);
        let mut facts = Vec::new();
        module.measure(&measured).facts(&|Both(words, _)| words, &mut |name, value| {
            facts.push(format!("{name}: {value}"));
        });
        for fact in [
            "Maker: ACME OPTICS",
            "Made on: 2021-11-19",
            "Speed: 10.3 Gbit/s",
            "Maker code: 00:1B:21",
            "Checksum: Right",
            "Temperature: -1.5 °C",
            "Voltage: 3.30 V",
            "Laser curr.: 4.0 mA",
            "Light out: 0.0 dBm",
            "Light in: -40.0 dBm",
        ] {
            assert!(facts.iter().any(|other| other == fact), "{fact} in {facts:#?}");
        }
    }

    #[test]
    fn light_is_a_logarithm() {
        for (light, words) in [(6166, "-2.1 dBm"), (20_000, "3.0 dBm"), (5, "-33.0 dBm"), (0, "-")] {
            assert_eq!(decibels(light, ".").as_str(), words);
        }
    }
}
