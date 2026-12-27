// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display};

use oxiflipper_design::Icon;
use oxiflipper_kit::{Both, Language};
use oxiflipper_subghz::{Codes as _, Engine, Preset, Protocol, Secret};

use crate::count::Counting;
use crate::facts::{Time, add};
use crate::numbers::{Chance, Encoding, Pattern, Randomness, loss, wavelength};
use crate::read::{FIELDS, Said};
use crate::sheet::Sheet;

/// What is known of a file, in parts that each answer one question.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Signal,
    Code,
    Recording,
    Timing,
    Range,
    Key,
}

impl Section {
    const ALL: [Self; 6] = [Self::Signal, Self::Code, Self::Recording, Self::Timing, Self::Range, Self::Key];

    /// Those that this file has something for.
    pub fn of(said: &Said) -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|section| match section {
            Self::Signal => true,
            Self::Code => said.code.is_some() || said.fields.iter().any(Option::is_some),
            Self::Recording => said.recording.is_some(),
            Self::Timing => said.pace.pulse.is_some() || said.pace.baud.is_some(),
            Self::Range => said.frequency.is_some(),
            Self::Key => !said.whole_key().is_empty(),
        })
    }

    pub fn name(self, language: Language) -> &'static str {
        let names = match self {
            Self::Signal => Both { english: "Signal", portuguese: "Sinal" },
            Self::Code => Both { english: "Code", portuguese: "Código" },
            Self::Recording => Both { english: "Recording", portuguese: "Gravação" },
            Self::Timing => Both { english: "Timing", portuguese: "Tempos" },
            Self::Range => Both { english: "Range", portuguese: "Alcance" },
            Self::Key => Both { english: "Key", portuguese: "Chave" },
        };
        names.of(language)
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Signal => Icon::Radio,
            Self::Code => Icon::Read,
            Self::Recording => Icon::Play,
            Self::Timing => Icon::Clock,
            Self::Range => Icon::Air,
            Self::Key => Icon::Key,
        }
    }

    pub fn write(self, sheet: &mut Sheet, said: &Said, counting: Option<&Counting>, language: Language) {
        match self {
            Self::Signal => signal(sheet, said, language),
            Self::Code => code(sheet, said, language),
            Self::Recording => {
                if let Some(counting) = counting {
                    recording(sheet, counting, said.size, language);
                }
            }
            Self::Timing => timing(sheet, said, language),
            Self::Range => range(sheet, said, language),
            Self::Key => key(sheet, said, language),
        }
    }
}

fn signal(sheet: &mut Sheet, said: &Said, language: Language) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    if let Some(frequency) = said.frequency {
        let (whole, rest) = (frequency / 1_000_000, frequency / 1_000 % 1_000);
        sheet.number(language, say("Frequency", "Frequência"), format_args!("{whole}.{rest:03} MHz"));
    }
    if !said.preset.as_str().is_empty() {
        let preset = match Preset::named(said.preset.as_str()) {
            Some(Preset::Am270) => "AM270",
            Some(Preset::Am650) => "AM650",
            Some(Preset::Fm238) => "FM238",
            Some(Preset::Fm476) => "FM476",
            _ => {
                let name = said.preset.as_str();
                name.strip_prefix("FuriHalSubGhzPreset").unwrap_or(name)
            }
        };
        sheet.add(say("Modulation", "Modulação"), format_args!("{preset}"));
    }
    if !said.protocol.as_str().is_empty() {
        sheet.add(say("Protocol", "Protocolo"), format_args!("{}", said.protocol.as_str()));
    }
    let kind = match Protocol::named(said.protocol.as_str()) {
        Some(protocol) if protocol.is_rolling() => {
            Some(say("Rolling: a new code each time", "Rolante: um código novo a cada vez"))
        }
        Some(_) => Some(say("Fixed: always the same code", "Fixo: sempre o mesmo código")),
        None if said.recording.is_some() => Some(say("A recording", "Uma gravação")),
        None => None,
    };
    if let Some(kind) = kind {
        sheet.add(say("Type", "Tipo"), format_args!("{kind}"));
    }
    if let (Some(bits), Some(bytes)) = (said.pace.bits, said.needed()) {
        sheet.add("Bits", format_args!("{bits} ({bytes} bytes)"));
    }
    if !said.whole_key().is_empty() {
        sheet.add(say("Key", "Chave"), format_args!("{}", Hex(said.key())));
    }
    if let Some(pulse) = said.pace.pulse {
        sheet.number(language, say("Pulse", "Pulso"), format_args!("{}", Time(pulse.into())));
    }
    if let Some(baud) = said.pace.baud {
        sheet.add(say("Speed", "Velocidade"), format_args!("{baud} bps"));
    }
    if let Some(guard) = said.guard {
        sheet.add(say("Silence", "Silêncio"), format_args!("{guard}"));
    }
    if let Some(repeats) = said.pace.repeats {
        sheet.add(say("Repeats", "Repetições"), format_args!("{repeats}"));
    }
    if let Some(delay) = said.pace.delay {
        sheet.add(say("Between", "Intervalo"), format_args!("{delay} ms"));
    }
    match said.version {
        Some(version) => sheet.add(say("File", "Arquivo"), format_args!("{} v{version}", said.kind.as_str())),
        None => sheet.add(say("File", "Arquivo"), format_args!("{}", said.kind.as_str())),
    }
    sheet.add(say("Size", "Tamanho"), format_args!("{} bytes", said.size));
    if let Some(error) = said.error {
        let why = say("Sub-GHz does not open it. See line", "O Sub-GHz não abre. Veja a linha");
        sheet.add(say("Problem", "Problema"), format_args!("{why} {}", error.line));
    }
}

fn code(sheet: &mut Sheet, said: &Said, language: Language) {
    if let Some(code) = &said.code {
        // Some makers need no key, and some files say it themselves.
        let engine = Engine::default();
        let owner = engine.owner(code, None);
        let code = engine.owned(code, owner.as_ref());
        let secret = owner.map_or(Secret::None, Secret::Maker);
        engine.facts(&code, &secret, &mut |fact| add(sheet, language, &code, fact));
    }
    for (name, value) in FIELDS.into_iter().zip(said.fields) {
        if let Some(value) = value {
            sheet.add(name, format_args!("{value:X} ({value})"));
        }
    }
}

fn recording(sheet: &mut Sheet, counting: &Counting, size: u32, language: Language) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    let counts = &counting.counts;
    if !counting.is_over {
        sheet.add(say("Counting", "Contando"), format_args!("{}%", counting.percent(size)));
    }
    sheet.number(language, say("Lasts", "Duração"), format_args!("{}", Time(counts.time)));
    sheet.add(say("Pulses", "Pulsos"), format_args!("{}", counts.high + counts.low));
    sheet.add(say("High", "Altos"), format_args!("{}", counts.high));
    sheet.add(say("Low", "Baixos"), format_args!("{}", counts.low));
    if let Some(shortest) = counts.shortest {
        sheet.number(language, say("Shortest", "Mais curto"), format_args!("{}", Time(shortest.into())));
        sheet.number(language, say("Longest", "Mais longo"), format_args!("{}", Time(counts.longest.into())));
        let rate = 1_000_000 / shortest.max(1);
        sheet.add(say("Symbols", "Símbolos"), format_args!("{rate} Hz"));
        possible(sheet, rate, ["Manchester", "PWM", "PPM"]);
    }
    if let Some(error) = counts.error {
        let what = say("Something else is in line", "Há outra coisa na linha");
        sheet.add(say("Problem", "Problema"), format_args!("{what} {}", error.line));
    }
}

/// How fast the bits are, for each way that they may be sent in.
fn possible(sheet: &mut Sheet, rate: u32, names: [&'static str; 3]) {
    for (name, pulses) in names.into_iter().zip(2..) {
        sheet.add(name, format_args!("{} bps?", rate / pulses));
    }
}

fn timing(sheet: &mut Sheet, said: &Said, language: Language) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    let pace = &said.pace;
    if let Some(pulse) = pace.pulse {
        let rate = 1_000_000 / pulse;
        sheet.number(language, say("Symbol", "Símbolo"), format_args!("{}", Time(pulse.into())));
        sheet.add(say("Symbols", "Símbolos"), format_args!("{rate} Hz"));
        if pace.baud.is_none() {
            possible(sheet, rate, ["Manchester", "3-PWM", "4-PWM"]);
        }
    }
    if let Some(tenths) = pace.pulses_in_bit() {
        sheet.number(language, say("In a bit", "Em um bit"), format_args!("{}.{}", tenths / 10, tenths % 10));
        let encoding = match pace.encoding() {
            Some(Encoding::Nrz) => "NRZ",
            Some(Encoding::Manchester) => "Manchester",
            Some(Encoding::ThreePwm) => "3-PWM",
            Some(Encoding::FourPwm) => "4-PWM",
            None => say("Not known", "Não se sabe"),
        };
        sheet.add(say("Encoding", "Codificação"), format_args!("{encoding}"));
    }
    if let Some(baud) = pace.baud {
        let kilo = |value: u64| (value / 1_000, value % 1_000 / 100);
        let ((least, rest), (usual, tenth)) = (kilo(baud.into()), kilo(2 * u64::from(baud)));
        sheet.number(language, say("Bit", "Bit"), format_args!("{}", Time(u64::from(1_000_000 / baud))));
        sheet.number(
            language,
            say("Speed", "Velocidade"),
            format_args!("{}.{:02} kbps", baud / 1_000, baud % 1_000 / 10),
        );
        sheet.number(language, say("Least width", "Banda mín."), format_args!("{least}.{rest} kHz"));
        sheet.number(language, say("Usual width", "Banda usual"), format_args!("{usual}.{tenth} kHz"));
    }
    if let Some(sending) = pace.sending() {
        sheet.number(language, say("One time", "Uma vez"), format_args!("{}", Time(sending.once)));
        if let Some(all) = sending.all {
            sheet.number(language, say("All times", "Todas"), format_args!("{}", Time(all.time)));
            if let Some(rest) = all.rest {
                let (whole, tenth) = (rest.current / 1_000, rest.current % 1_000 / 100);
                sheet.add(say("On the air", "No ar"), format_args!("{}%", rest.duty));
                sheet.number(language, say("Takes about", "Gasta cerca"), format_args!("{whole}.{tenth} mA"));
            }
        }
    }
}

fn range(sheet: &mut Sheet, said: &Said, language: Language) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    let Some(frequency) = said.frequency else { return };
    let wave = wavelength(frequency);
    sheet.number(language, say("Wave", "Onda"), format_args!("{}.{} cm", wave / 10, wave % 10));
    let quarter = wave / 4;
    sheet.number(language, say("Antenna", "Antena"), format_args!("{}.{} cm", quarter / 10, quarter % 10));
    let names = [say("Loss, 1 m", "Perda, 1 m"), say("At 10 m", "A 10 m"), say("At 100 m", "A 100 m")];
    for (name, more) in names.into_iter().zip([0, 200, 400]) {
        let tenths = loss(frequency) + more;
        let sign = if tenths < 0 { "-" } else { "" };
        sheet.number(language, name, format_args!("{sign}{}.{} dB", tenths.abs() / 10, tenths.abs() % 10));
    }
}

fn key(sheet: &mut Sheet, said: &Said, language: Language) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    let (key, whole) = (said.key(), said.whole_key().len());
    let Some(chance) = Chance::of(key) else { return };
    sheet.add(say("Key", "Chave"), format_args!("{}", Hex(key)));
    sheet.add(say("Hex digits", "Dígitos hex"), format_args!("{}", 2 * key.len()));
    sheet.add("Bytes", format_args!("{}", key.len()));
    if let Some(needed) = said.needed() {
        let fits = if needed == key.len() { say("Yes", "Sim") } else { say("No", "Não") };
        sheet.add(say("Fits the bits", "Tem os bits"), format_args!("{fits}"));
    }
    if whole > key.len() {
        sheet.add(say("Zeros before", "Zeros antes"), format_args!("{} bytes", whole - key.len()));
    }
    let pattern = match chance.pattern {
        Some(Pattern::Zeros) => Some(say("All zeros", "Só zeros")),
        Some(Pattern::Ones) => Some(say("All FF", "Só FF")),
        Some(Pattern::Same) => Some(say("All bytes the same", "Bytes todos iguais")),
        None => None,
    };
    if let Some(pattern) = pattern {
        sheet.add(say("Pattern", "Padrão"), format_args!("{pattern}"));
    }
    sheet.add(say("Different", "Diferentes"), format_args!("{} / {}", chance.different, key.len()));
    let (whole, rest) = (chance.entropy / 100, chance.entropy % 100);
    sheet.number(language, say("Entropy", "Entropia"), format_args!("{whole}.{rest:02} bits"));
    let randomness = match chance.randomness() {
        Randomness::Low => say("Low", "Baixo"),
        Randomness::Medium => say("Medium", "Médio"),
        Randomness::High => say("High", "Alto"),
    };
    sheet.add(say("Randomness", "Acaso"), format_args!("{randomness}"));
}

struct Hex<'a>(&'a [u8]);

impl Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().enumerate().try_for_each(|(at, byte)| {
            let space = if at > 0 { " " } else { "" };
            write!(f, "{space}{byte:02X}")
        })
    }
}
