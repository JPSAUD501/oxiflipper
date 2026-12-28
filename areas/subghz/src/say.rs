// SPDX-License-Identifier: GPL-3.0-only

//! What sensors and pages say, in the words and the units of the person.

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::ears::pages::{Call, Function};
use oxiflipper_ports::ears::weather::{Battery, Pressure, Wind};
use oxiflipper_ui::{
    Both, Language,
    settings::{Settings, Units},
};

use crate::{Celsius, Gist, Page, Report, facts::Value, words};

pub(crate) const TIRE: Both = Both("Tire", "Pneu");
pub(crate) const PAGE: Both = Both("Page", "Página");
/// What the text of a page has over it, and what stands there when nothing came with the call.
pub(crate) const TEXT: Both = Both("Text", "Texto");
pub(crate) const NO_TEXT: Both = Both("None", "Nenhum");
const TEMPERATURE: Both = Both("Temperature", "Temperatura");
const HUMIDITY: Both = Both("Humidity", "Umidade");

pub(crate) const fn function(function: Function) -> &'static str {
    match function {
        Function::A => "A",
        Function::B => "B",
        Function::C => "C",
        Function::D => "D",
    }
}

/// From tenths.
fn tenths(number: i32, language: Language) -> Text<12> {
    let (sign, all) = (if number < 0 { "−" } else { "" }, number.unsigned_abs());
    let point = if language == Language::Portuguese { "," } else { "." };
    Text::from_format(format_args!("{sign}{}{point}{}", all / 10, all % 10))
}

/// The nearest whole result of a division. A half goes away from zero.
const fn rounded(number: i32, by: i32) -> i32 {
    let half = if number < 0 { -by / 2 } else { by / 2 };
    (number + half) / by
}

fn degrees(celsius: Celsius, settings: &Settings) -> Text<16> {
    let hundredths = i32::from(celsius.hundredths());
    let (number, unit) = match settings.advanced.units {
        Units::Metric => (rounded(hundredths, 10), "°C"),
        Units::Imperial => (rounded(hundredths * 9, 50) + 320, "°F"),
    };
    Text::from_format(format_args!("{} {unit}", tenths(number, settings.language).as_str()))
}

fn pressure(millibars: u16, settings: &Settings) -> Text<16> {
    let pressure = Pressure::from_pascals(u32::from(millibars) * 100);
    let (number, unit) = match settings.advanced.units {
        Units::Metric => (pressure.bar(), "bar"),
        Units::Imperial => (pressure.psi(), "psi"),
    };
    Text::from_format(format_args!("{} {unit}", tenths(number as i32, settings.language).as_str()))
}

/// "12.3 km/h, 225°".
fn wind(wind: Wind, settings: &Settings) -> Value {
    let speed = wind.speed.min(1_000_000) as i32;
    let (number, unit) = match settings.advanced.units {
        Units::Metric => (rounded(speed * 36, 1_000), "km/h"),
        // A mile is 1609.344 m.
        Units::Imperial => (rounded(speed * 360, 16_093), "mph"),
    };
    let speed = tenths(number, settings.language);
    match wind.direction {
        Some(from) => Value::from_format(format_args!("{} {unit}, {}°", speed.as_str(), from / 10)),
        None => Value::from_format(format_args!("{} {unit}", speed.as_str())),
    }
}

/// One row of a list. The value comes first and the kind last, because the middle of a long row is what has no room.
/// `label` is the maker of a remote, or how the text of a page begins.
pub(crate) fn gist(gist: &Gist, label: Option<&str>, settings: &Settings) -> Line {
    let language = settings.language;
    let named = |kind: &str, tail: u16| Line::from_format(format_args!("{kind} {tail:04X}"));
    match *gist {
        Gist::Remote { protocol, tail } => named(label.unwrap_or(protocol.name()), tail),
        Gist::Unknown { tail } => named(words::UNKNOWN.of(language), tail),
        Gist::Weather { sensor, celsius, humidity } => {
            let mut line = Line::default();
            if let Some(celsius) = celsius {
                line = Line::from_format(format_args!("{} ", degrees(celsius, settings).as_str()));
            }
            if let Some(percent) = humidity {
                line = Line::from_format(format_args!("{}{percent}% ", line.as_str()));
            }
            Line::from_format(format_args!("{}{}", line.as_str(), sensor.name()))
        }
        Gist::Tire { millibars, celsius } => {
            let (pressure, celsius) = (pressure(millibars, settings), degrees(celsius, settings));
            let tire = TIRE.of(language);
            Line::from_format(format_args!("{} {} {tire}", pressure.as_str(), celsius.as_str()))
        }
        Gist::Page { address } => match label {
            Some(text) => Line::of(text),
            None => {
                let [low, middle, high] = address;
                let address = u32::from_le_bytes([low, middle, high, 0]);
                Line::from_format(format_args!("{} {address}", PAGE.of(language)))
            }
        },
    }
}

/// The number that somebody listens to a sensor for, and what else it said.
pub(crate) struct Measured {
    pub number: Text<16>,
    pub heading: Text<32>,
    pub body: Text<16>,
}

/// None for what has no such number.
pub(crate) fn measured(gist: &Gist, settings: &Settings) -> Option<Measured> {
    let say = |words: Both| words.of(settings.language);
    // The large digits have no other minus.
    let number = |text: &str| match text.strip_prefix('−') {
        Some(rest) => Text::from_format(format_args!("-{rest}")),
        None => Text::of(text),
    };
    let first = |text: Text<16>| Text::<16>::of(text.as_str().split(' ').next().unwrap_or(""));
    match *gist {
        Gist::Weather { sensor, celsius: Some(celsius), humidity } => {
            let degrees = first(degrees(celsius, settings));
            Some(Measured {
                number: Text::from_format(format_args!("{}°", number(degrees.as_str()).as_str())),
                heading: match humidity {
                    Some(percent) => Text::from_format(format_args!("{} {percent}%", say(HUMIDITY))),
                    None => Text::of(say(TEMPERATURE)),
                },
                body: Text::of(sensor.name()),
            })
        }
        Gist::Tire { millibars, celsius } => {
            let unit = match settings.advanced.units {
                Units::Metric => Both("bar in the tire", "bar no pneu"),
                Units::Imperial => Both("psi in the tire", "psi no pneu"),
            };
            Some(Measured {
                number: number(first(pressure(millibars, settings)).as_str()),
                heading: Text::of(say(unit)),
                body: degrees(celsius, settings),
            })
        }
        _ => None,
    }
}

/// What a report says beside its kind and the text of a page. Nothing is there that the sensor did not say.
pub(crate) fn each_fact(report: &Report, settings: &Settings, tell: &mut dyn FnMut(Both, Value)) {
    const ID: Both = Both("Id", "Id");
    const CHECK: Both = Both("Check", "Verificação");
    let say = |words: Both| Value::of(words.of(settings.language));
    let number = |number: u32| Value::from_format(format_args!("{number}"));
    match report {
        Report::Weather(reading) => {
            // It is about all that comes after it.
            if reading.checksum() == Some(false) {
                tell(CHECK, say(Both("wrong", "errada")));
            }
            if let Some(temperature) = reading.temperature {
                tell(TEMPERATURE, Value::of(degrees(Celsius::of(temperature), settings).as_str()));
            }
            if let Some(percent) = reading.humidity {
                tell(HUMIDITY, Value::from_format(format_args!("{percent}%")));
            }
            if let Some(blows) = reading.wind() {
                tell(Both("Wind", "Vento"), wind(blows, settings));
            }
            if reading.battery == Some(Battery::Low) {
                tell(Both("Battery", "Bateria"), say(Both("Low", "Fraca")));
            }
            if let Some(channel) = reading.channel {
                tell(Both("Channel", "Canal"), number(channel.into()));
            }
            if reading.is_pressed == Some(true) {
                tell(words::BUTTON, say(Both("Pressed", "Apertado")));
            }
            tell(ID, Value::from_format(format_args!("{:X}", reading.id)));
        }
        Report::Tire(tire) => {
            let millibars = (tire.pressure().pascals() / 100) as u16;
            tell(Both("Pressure", "Pressão"), Value::of(pressure(millibars, settings).as_str()));
            tell(TEMPERATURE, Value::of(degrees(Celsius::of(tire.temperature()), settings).as_str()));
            tell(ID, Value::from_format(format_args!("{:07X}", tire.id())));
        }
        Report::Page(Page { call: Call { speed, address, function: kind, is_cut }, is_damaged, .. }) => {
            if *is_cut {
                tell(Both("End", "Fim"), say(Both("missing", "faltando")));
            }
            if *is_damaged {
                tell(CHECK, say(Both("some letters wrong", "letras erradas")));
            }
            tell(Both("Address", "Endereço"), number(*address));
            tell(Both("Kind", "Classe"), Value::of(function(*kind)));
            tell(Both("Speed", "Velocidade"), Value::from_format(format_args!("{} bit/s", speed.bits_per_second())));
        }
    }
}
