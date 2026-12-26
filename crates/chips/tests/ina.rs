// SPDX-License-Identifier: GPL-3.0-only

//! The INA chips against Momentum's INA Meter and the examples of their datasheets.

mod bench;

use bench::{Bench, fact, named, near, number};
use oxiflipper_chips::ina::{Averaging, Fact, Ina, Model, Precision, Reading, Settings, Shunt};

/// Registers of 16 bits, and of 24 when that many bytes are read.
struct Wide {
    registers: [u32; 256],
    place: u8,
    written: Vec<String>,
}

impl Bench for Wide {
    fn write(&mut self, bytes: &[u8]) {
        self.place = bytes[0];
        if let [register, high, low] = *bytes {
            let value = u16::from_be_bytes([high, low]);
            self.registers[usize::from(register)] = value.into();
            self.written.push(format!("{register:02x}={value:04x}"));
        }
    }

    fn read(&mut self, count: usize) -> Vec<u8> {
        self.registers[usize::from(self.place)].to_be_bytes()[4 - count..].to_vec()
    }
}

fn model(name: &str) -> Model {
    Model::ALL.into_iter().find(|model| model.name() == name).expect("a model")
}

/// A chip that has a reading, with these two in the registers of the model.
fn bench(model: Model, shunt: u32, bus: u32) -> Wide {
    let mut bench = Wide { registers: [0; 256], place: 0, written: Vec::new() };
    let registers: &[(usize, u32)] = match model {
        Model::Ina209 => &[(1, 0x20), (3, shunt), (4, bus)],
        Model::Ina219 => &[(1, shunt), (2, bus | 2)],
        Model::Ina226 => &[(0xFE, 0x5449), (0xFF, 0x2260), (6, 8), (1, shunt), (2, bus)],
        Model::Ina228 => &[(0x3E, 0x5449), (0x3F, 0x2281), (0x0B, 2), (4, shunt), (5, bus)],
    };
    for (register, value) in registers {
        bench.registers[*register] = *value;
    }
    bench
}

fn read(model: Model, shunt: u32, bus: u32) -> Reading {
    let mut ina = Ina::new(&Settings { model, ..Settings::default() });
    match fact(&mut ina, &mut bench(model, shunt, bus)) {
        Fact::Reading(reading) => reading,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_choice_is_told_to_the_chip_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/ina_meter");
    for (name, case) in named(golden.cases(), "config ") {
        let words = name.split(' ').collect::<Vec<_>>();
        let precision = |name: &str| Precision::ALL.into_iter().find(|one| one.name() == name).expect("a precision");
        let settings = Settings {
            model: model(words[0]),
            voltage: precision(words[1]),
            current: precision(words[2]),
            averaging: Averaging::ALL.into_iter().find(|one| one.name() == words[3]).expect("an averaging"),
            ..Settings::default()
        };
        let mut bench = bench(settings.model, 0, 0);
        fact(&mut Ina::new(&settings), &mut bench);
        assert_eq!(bench.written.join(" "), case.get("writes"), "{name}");
    }
}

#[test]
fn a_reading_is_the_same_current_and_voltage_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/ina_meter");
    for (name, case) in named(golden.cases(), "reading ") {
        let (_, model) = name.split_once(' ').expect("a number and a model");
        let hex = |key: &str| u32::from_str_radix(case.get(key), 16).expect("a register");
        let reading = read(self::model(model), hex("shunt"), hex("bus"));
        let shunt = Shunt::new((number::<f64>(case, "ohms") * 1e6).round() as u32).expect("a resistor");
        near(reading.nanoamperes(shunt) as f32 * 1e-9, number(case, "amperes"), name);
        near(reading.bus_nanovolts as f32 * 1e-9, number(case, "volts"), name);
    }
}

/// SBOS547 (INA226), SBOS448 (INA219) and SBOSA20 (INA228) have these in their examples and tables.
#[test]
fn a_reading_is_what_the_datasheets_say() {
    let millivolts = |reading: Reading| reading.shunt_picovolts as f64 * 1e-9;
    let ina226 = read(Model::Ina226, 0x1F40, 0x2570);
    assert_eq!((ina226.shunt_picovolts, ina226.bus_nanovolts), (20_000_000_000, 11_980_000_000));
    assert_eq!(ina226.nanoamperes(Shunt::new(2000).expect("2 mOhm")), 10_000_000_000);
    let ina219 = read(Model::Ina219, 0x07D0, 0x5D98);
    assert_eq!((ina219.shunt_picovolts, ina219.bus_nanovolts), (20_000_000_000, 11_980_000_000));
    assert_eq!(millivolts(read(Model::Ina219, 0x7D00, 0)), 320.0);
    assert_eq!(millivolts(read(Model::Ina219, 0x8300, 0)), -320.0);
    assert_eq!(millivolts(read(Model::Ina228, 311_040 << 4, 0)), 97.2);
    assert_eq!(millivolts(read(Model::Ina228, 0xB_4100 << 4, 0)), -97.2);
}

#[test]
fn a_file_is_read_and_written_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/ina_meter");
    for (name, case) in named(golden.cases(), "file ") {
        let settings = Settings::read(&case.quoted("read"));
        assert_eq!(settings.to_string().as_bytes(), case.quoted("written"), "{name}");
    }
}

#[test]
fn a_chip_that_lost_its_power_is_told_again() {
    let settings = Settings { model: Model::Ina226, ..Settings::default() };
    let mut ina = Ina::new(&settings);
    let mut bench = bench(settings.model, 0x1F40, 0x2570);
    let first = fact(&mut ina, &mut bench);
    // What it has by itself.
    bench.registers[0] = 0x4127;
    assert_eq!(fact(&mut ina, &mut bench), first);
    assert_eq!(bench.written[0], bench.written[1]);
}
