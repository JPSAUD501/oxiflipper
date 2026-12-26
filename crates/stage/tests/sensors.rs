// SPDX-License-Identifier: GPL-3.0-only

//! An app hears a weather sensor, a tire and a pager in what the radio gives it, says it in the units of the person, and
//! keeps it in the files that Momentum's apps have.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    News, Part, Right, Rights, Tuning, Units, With, read_lines, save_lines,
    signal::{Decoder, Level, Pulse},
    subghz::{self, Preset, SILENCE},
};
use oxiflipper_pocsag::{self as pocsag, PageFile, PageReader};
use oxiflipper_weather::{Heard, Receiver, Saved, SavedReader, Temperature, TireReceiver};
use plain::{Does, stage};

const HERE: Tuning = Tuning::new(433_920_000, Preset::Am650);

struct Station {
    weather: Receiver,
    tires: TireReceiver,
    pages: pocsag::Receiver,
    said: Vec<String>,
}

fn tenths(number: i32) -> String {
    format!("{}{}.{}", if number < 0 { "-" } else { "" }, number.abs() / 10, number.abs() % 10)
}

fn degrees(temperature: Temperature, units: Units) -> String {
    match units {
        Units::Metric => tenths(temperature.celsius()) + " °C",
        Units::Imperial => tenths(temperature.fahrenheit()) + " °F",
    }
}

impl Station {
    fn heard(&mut self, heard: Heard, with: &mut With<'_>) {
        let (name, text) = match heard {
            Heard::Weather(reading) => {
                let temperature = reading.temperature.expect("this one has it");
                let humidity = reading.humidity.expect("this one has it");
                ("weather.sub", format!("{} {humidity}%", degrees(temperature, with.units)))
            }
            Heard::Tire(tire) => {
                let pressure = match with.units {
                    Units::Metric => tenths(tire.pressure().bar() as i32) + " bar",
                    Units::Imperial => tenths(tire.pressure().psi() as i32) + " psi",
                };
                ("tire.sub", format!("{} {pressure}", degrees(tire.temperature(), with.units)))
            }
        };
        self.said.push(text);
        let radio = subghz::Radio { frequency: HERE.frequency, preset: HERE.preset, position: None };
        let saved = Saved { radio, heard, time: with.clock.time.seconds() };
        save_lines(with.files, name, oxiflipper_kit::Over::Itself, saved.lines()).expect("there is room");
        let mut reader = SavedReader::new();
        read_lines::<64>(with.files, name, |part| reader.read(&part)).expect("it is there");
        assert_eq!(reader.finish(), Ok(saved));
    }

    fn page(&mut self, heard: &pocsag::Heard, with: &mut With<'_>) {
        let page = heard.page();
        let alphabet = page.call.function.alphabet().expect("this one has a text");
        self.said.push(page.text(alphabet).collect::<String>().trim_end().to_owned());
        let file = PageFile::new(page, HERE.frequency, &HERE.preset);
        save_lines(with.files, "page.pcsg", oxiflipper_kit::Over::Itself, file.lines()).expect("there is room");
        let mut reader = PageReader::new();
        read_lines::<64>(with.files, "page.pcsg", |part| reader.read(&part)).expect("it is there");
        assert!(reader.finish().expect("it is whole").page.page().is_same(&page));
    }
}

impl Does for Station {
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);

    fn open(with: &mut With<'_>) -> Self {
        with.hardware.subghz().listen_raw(&HERE, SILENCE).expect("the radio is free");
        let (weather, tires, pages) = (Receiver::new(), TireReceiver::new(), pocsag::Receiver::new());
        Self { weather, tires, pages, said: Vec::new() }
    }

    fn key(&mut self, _key: Key, _with: &mut With<'_>) {}

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        let News::Pulses(Part::SubGhz, pulses) = news else { return };
        for pulse in pulses {
            if let Some(reading) = self.weather.feed(*pulse) {
                self.heard(Heard::Weather(reading), with);
            }
            if let Some(tire) = self.tires.feed(*pulse) {
                self.heard(Heard::Tire(tire), with);
            }
            if let Some(page) = self.pages.feed(*pulse) {
                self.page(&page, with);
            }
        }
    }
}

#[test]
fn what_is_heard_is_in_the_units_of_the_person_and_in_a_file() {
    let signals = [("apps/weather", "ThermoPRO-TX4 2"), ("subghz/tires", "gfile007"), ("apps/pocsag", "512 digits")];
    for (units, expected) in [
        (Units::Metric, ["26.3 °C 22%", "23.0 °C 4.0 bar", "0800 555-1234"]),
        (Units::Imperial, ["79.3 °F 22%", "73.4 °F 58.0 psi", "0800 555-1234"]),
    ] {
        let mut stage = stage::<Station>();
        stage.change_body(|body| body.units = units);
        for (file, name) in signals {
            let golden = oxiflipper_golden::open(file);
            let case = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
            let level = |pulse: i32| if pulse > 0 { Level::High } else { Level::Low };
            let pulses = case.pulses("pulses").into_iter().map(|pulse| Pulse::new(level(pulse), pulse.unsigned_abs()));
            // They come in pieces, and a long pause ends them.
            let pulses: Vec<Pulse> = pulses.chain([Pulse::new(Level::Low, 100_000)]).collect();
            pulses.chunks(100).for_each(|pulses| assert!(stage.news(News::Pulses(Part::SubGhz, pulses))));
        }
        let mut said = stage.app().0.said.clone();
        // A sensor says it more than once.
        said.dedup();
        assert_eq!(said, expected);
    }
}
