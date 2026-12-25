// SPDX-License-Identifier: GPL-3.0-only

//! Our sensors beside Unitemp's own C, which `tools/codes/sensors/record.py` ran with the same chips. That program also
//! says which of them say what an example of their datasheet has.

use oxiflipper_golden::{Case, Golden};
use oxiflipper_sensors::{
    Address, Air, Bus, Entry, Fault, Kind, Look, Next, Pin, Place, PressureUnit, Reading, Reply, Search, Sensor,
    Settings, Step, TemperatureUnit, ThermocoupleFault, Trouble, choices, dew_point, distance, entries, heat_index,
    is_room,
};

fn recorded() -> Golden {
    oxiflipper_golden::open("apps/unitemp")
}

fn hex(digits: &str) -> Vec<u8> {
    let digits = digits.as_bytes().as_chunks().0;
    digits.iter().map_while(|[high, low]| Some(digit(*high)? << 4 | digit(*low)?)).collect()
}

fn digit(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).and_then(|digit| u8::try_from(digit).ok())
}

fn number(text: &str) -> f32 {
    text.parse().expect("a number")
}

/// The chip of a case, as `tools/codes/sensors/unitemp.c` has it.
struct Chip {
    has: Vec<(Vec<u8>, Vec<u8>)>,
    turns: Vec<[Vec<u8>; 3]>,
    lengths: Vec<u16>,
    spi: Vec<u8>,
    one_wire: Option<(Vec<u8>, Vec<u8>)>,
    last: Vec<u8>,
    /// Everything that it was told, each thing once.
    wrote: Vec<Vec<u8>>,
}

impl Chip {
    fn of(case: &Case) -> Self {
        let words = |key| case.all(key).map(|line: &str| line.split(' ').map(hex).collect::<Vec<_>>());
        let pair = |words: Vec<Vec<u8>>| <[_; 2]>::try_from(words).expect("a key and an answer").into();
        Self {
            has: words("has").map(pair).collect(),
            turns: words("turns").map(|words| words.try_into().expect("a key, a place and an answer")).collect(),
            lengths: case.find("lengths").map_or(Vec::new(), |lengths| {
                lengths.split(' ').map(|length| length.parse().expect("a length")).collect()
            }),
            spi: case.find("spi").map(hex).unwrap_or_default(),
            one_wire: words("chip").map(pair).next(),
            last: Vec::new(),
            wrote: Vec::new(),
        }
    }

    fn told(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() && !self.wrote.iter().any(|written| written == bytes) {
            self.wrote.push(bytes.to_vec());
        }
    }

    fn i2c(&mut self, write: &[u8], count: usize) -> Option<Vec<u8>> {
        if self.has.is_empty() {
            return None;
        }
        if !write.is_empty() {
            self.told(write);
            self.last = write.to_vec();
            for (_, at, answer) in
                self.turns.iter().map(|[key, at, answer]| (key, at, answer)).filter(|of| of.0 == write)
            {
                self.has.iter_mut().filter(|(key, _)| key == at).for_each(|(_, now)| now.clone_from(answer));
            }
        }
        if count == 0 {
            return Some(Vec::new());
        }
        let answer = |key: &[u8]| {
            self.has.iter().find_map(|(at, bytes)| match (at.as_slice(), key) {
                (at, key) if at == key => bytes.get(..count),
                (&[at], &[key]) => bytes.get(usize::from(key.checked_sub(at)?)..)?.get(..count),
                _ => None,
            })
        };
        answer(&self.last).or_else(|| if write.is_empty() { answer(&[]) } else { None }).map(<[u8]>::to_vec)
    }

    fn one_wire(&mut self, write: &[u8], count: usize) -> Option<Vec<u8>> {
        self.one_wire.as_ref()?;
        self.told(write);
        let (address, memory) = self.one_wire.as_ref()?;
        let is_meant =
            write.first() == Some(&0x55) && write.get(1..9) == Some(address) && write.get(9..) == Some(&[0xBE]);
        Some(if is_meant { memory[..count].to_vec() } else { vec![0xFF; count] })
    }

    /// One measurement, to its end.
    fn measure(&mut self, sensor: &mut Sensor) -> Next {
        let mut next = sensor.measure(0);
        for _ in 0..100 {
            let Next::Do(step) = next else { return next };
            next = match step {
                Step::Wait { .. } => sensor.reply(Reply::DONE),
                Step::Listen { .. } => sensor.reply(Reply::Pulses(&self.lengths)),
                Step::Spi { read } => sensor.reply(Reply::Bytes(&self.spi[..read.into()])),
                Step::I2c { write, read } => answer(sensor, self.i2c(&write, read.into())),
                Step::OneWire { write, read, .. } => answer(sensor, self.one_wire(&write, read.into())),
            };
        }
        panic!("it never ends: {next:?}");
    }
}

fn answer(sensor: &mut Sensor, bytes: Option<Vec<u8>>) -> Next {
    sensor.reply(bytes.as_deref().map_or(Reply::NoAnswer, Reply::Bytes))
}

/// What Unitemp said.
fn theirs(case: &Case) -> Next {
    let value = |key| case.find(key).map(number);
    match case.get("status") {
        "ok" => Next::Reading(Reading {
            temperature: number(case.get("temperature")),
            humidity: value("humidity"),
            pressure: value("pressure"),
            co2: value("co2"),
        }),
        "timeout" => Next::Trouble(Trouble::NoAnswer),
        "checksum" => Next::Trouble(Trouble::Damaged),
        status => panic!("{} has the status {status}, so the test has to say what ours is", case.name()),
    }
}

/// What we say where Unitemp says something else, and why that is right.
fn expected(case: &Case) -> Next {
    let climate = |temperature, humidity| {
        Next::Reading(Reading { temperature, humidity: Some(humidity), pressure: None, co2: None })
    };
    let fault = |fault| Next::Trouble(Trouble::Thermocouple(fault));
    match case.name() {
        // It drops the tenths of the humidity.
        "DHT12" => climate(26.6, 56.8),
        // It asks for a checksum that the datasheet does not have.
        "AHT10 without a checksum" => climate(25.0, 55.0),
        // It rounds up below zero, with bits that say nothing.
        "LM75 with bits that do not count" => {
            Next::Reading(Reading { temperature: -25.0, humidity: None, pressure: None, co2: None })
        }
        // It rounds up below zero here too.
        "BMP180 on a cold day" => match theirs(case) {
            Next::Reading(theirs) => Next::Reading(Reading { temperature: theirs.temperature - 0.1, ..theirs }),
            _ => panic!("Unitemp had a reading"),
        },
        // It sees that it is another chip, and goes on.
        "HDC1080 that is another chip" => Next::Trouble(Trouble::OtherChip { id: 0x5449 }),
        "BME280 that is a BMP280" => Next::Trouble(Trouble::OtherChip { id: 0x58 }),
        // The right half gives 39.57 % with the formula that Bosch has for computers with floats.
        "BME280 with a wrong half" => {
            Next::Reading(Reading { temperature: 25.08, humidity: Some(39.57), pressure: Some(100_656.0), co2: None })
        }
        // It shows what is left of the numbers.
        "SCD30 with a wrong checksum" | "SCD40 with a wrong checksum" => Next::Trouble(Trouble::Damaged),
        // It has one word for all of these, and none for two at once.
        "MAX31855 that has no thermocouple" | "MAX31855 with two faults" | "MAX6675 that has no thermocouple" => {
            fault(ThermocoupleFault::Open)
        }
        "MAX31855 with a short to ground" => fault(ThermocoupleFault::ShortToGround),
        "MAX31855 with a short to the supply" => fault(ThermocoupleFault::ShortToSupply),
        // It takes the line that nobody holds for a thermocouple that is broken.
        "MAX6675 that is not there" => Next::Trouble(Trouble::NoAnswer),
        _ => theirs(case),
    }
}

/// How far a temperature and a humidity may be off. For the HTU21x, Unitemp rounds the numbers of its datasheet, and
/// takes the bits that say what was measured for a part of it.
fn tolerance(kind: Kind) -> f32 {
    match kind {
        Kind::Htu21 => 0.05,
        Kind::Bme280 => 0.01,
        _ => 0.001,
    }
}

fn is_near(ours: Next, wanted: Next, off: f32) -> bool {
    let (Next::Reading(ours), Next::Reading(wanted)) = (ours, wanted) else { return ours == wanted };
    let is_near = |ours: Option<f32>, wanted: Option<f32>, off: f32| match (ours, wanted) {
        (Some(ours), Some(wanted)) => (ours - wanted).abs() <= off,
        (ours, wanted) => ours == wanted,
    };
    is_near(Some(ours.temperature), Some(wanted.temperature), off)
        && is_near(ours.humidity, wanted.humidity, off)
        && is_near(ours.pressure, wanted.pressure, 0.1)
        && is_near(ours.co2, wanted.co2, 0.001)
}

/// What a chip is told that Unitemp never tells it.
fn only_ours(kind: Kind) -> &'static [&'static str] {
    match kind {
        // To stop first, and to measure once.
        Kind::Sht30 => &["3093", "2400"],
        Kind::Gxht30 => &["3093"],
        // Without a bit that cannot be written.
        Kind::Hdc1080 => &["020000"],
        // Whether it corrects itself, before it is told to.
        Kind::Scd30 => &["5306"],
        // To stop, and whether there is something new.
        Kind::Scd40 => &["3F86", "E4B8"],
        _ => &[],
    }
}

#[test]
fn every_sensor_says_what_unitemp_makes_of_it() {
    let golden = recorded();
    for case in golden.cases().iter().filter(|case| case.find("file").is_some()) {
        let entry = Entry::read(case.get("file")).expect("a line that Unitemp reads");
        let kind = entry.wiring.kind();
        let (mut sensor, mut chip) = (Sensor::new(entry.wiring), Chip::of(case));
        let wanted = expected(case);
        // The second time it is started already.
        for _ in 0..2 {
            let ours = chip.measure(&mut sensor);
            assert!(is_near(ours, wanted, tolerance(kind)), "{}: {ours:?}, and not {wanted:?}", case.name());
        }
        let known: Vec<_> =
            case.find("wrote").unwrap_or_default().split(' ').chain(only_ours(kind).iter().copied()).collect();
        for written in chip.wrote.iter().map(|bytes| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<String>())
        {
            assert!(known.contains(&written.as_str()), "{}: nobody else writes {written}", case.name());
        }
    }
}

#[test]
fn the_kinds_are_those_of_unitemp() {
    let golden = recorded();
    let theirs = golden.cases().iter().find(|case| case.name() == "kinds").expect("the kinds").all("kind");
    let ours = Kind::ALL.map(|kind| {
        let bus = match kind.bus() {
            Bus::SingleWire => "Single wire",
            Bus::OneWire => "One wire",
            Bus::I2c => "I2C",
            Bus::Spi => "SPI",
        };
        let has = kind.measures();
        let letters = [(true, "t"), (has.humidity, "h"), (has.pressure, "p"), (has.co2, "c")];
        let letters: String = letters.into_iter().filter(|(has, _)| *has).map(|(_, letter)| letter).collect();
        let addresses =
            kind.addresses().map(|of| format!(", {:X} to {:X}", of.start() << 1, of.end() << 1)).unwrap_or_default();
        format!("{}, {bus}, {letters}, {} ms{addresses}", kind.key(), kind.interval_ms())
    });
    assert_eq!(ours.to_vec(), theirs.collect::<Vec<_>>());
}

#[test]
fn a_list_is_read_and_written_as_unitemp_does() {
    let golden = recorded();
    for case in golden.cases().iter().filter(|case| case.name().starts_with("list ")) {
        let text = case.quoted("read");
        let list: Vec<Entry> = entries(&text).flatten().collect();
        let saved: String = list.iter().map(|entry| format!("{entry}\n")).collect();
        assert_eq!(saved.as_bytes(), case.quoted("saved"), "{}", case.name());

        let places = || list.iter().map(|entry| entry.wiring.place());
        let is_spi = places().any(|place| place.bus() == Bus::Spi);
        for (bus, key) in
            [(Bus::SingleWire, "room for single wire"), (Bus::OneWire, "room for one wire"), (Bus::Spi, "room for spi")]
        {
            let mut wanted: Vec<u8> = case.get(key).split(' ').map(|pin| pin.parse().expect("a pin")).collect();
            // It locks a pin that no thermocouple uses, and lets the clock and the data of SPI select a chip.
            if is_spi && !places().any(|place| place == Place::Spi { select: Pin::A7 }) {
                wanted.insert(0, 2);
            }
            if bus == Bus::Spi {
                wanted.retain(|pin| !matches!(pin, 3 | 5));
            }
            let ours: Vec<u8> = choices(bus, places()).map(Pin::number).collect();
            assert_eq!(ours, wanted, "{} for {bus:?}", case.name());
        }
        assert_eq!(is_room(Bus::I2c, places()), case.get("room for i2c") == "yes", "{}", case.name());
    }

    let text = b"a DHT22 0 13\nb NTC 0 2\n\nc DHT22 0 1\n\xFF DHT22 0 13\n";
    let unread: Vec<_> = entries(text).filter_map(Result::err).map(|unread| (unread.line, unread.fault)).collect();
    let wanted: [(&[u8], Fault); 3] =
        [(b"b NTC 0 2", Fault::Kind), (b"c DHT22 0 1", Fault::Pin), (b"\xFF DHT22 0 13", Fault::Cut)];
    assert_eq!(unread, wanted, "a line that is no sensor comes back as it is");
}

#[test]
fn the_settings_are_read_and_written_as_unitemp_does() {
    let golden = recorded();
    for case in golden.cases().iter().filter(|case| case.name().starts_with("settings ")) {
        let saved = Settings::read(&case.quoted("read")).to_string();
        assert_eq!(saved.as_bytes(), case.quoted("saved"), "{}", case.name());
    }
}

#[test]
fn a_search_finds_everybody_on_the_bus() {
    let golden = recorded();
    for case in golden.cases().iter().filter(|case| case.name().starts_with("search ")) {
        let chips: Vec<Vec<u8>> = case.all("chip").map(hex).collect();
        let mut still: Vec<&[u8]> = Vec::new();
        let mut found: Vec<Address> = Vec::new();
        let (mut search, mut bit) = (Search::default(), 0);
        let mut look = search.next();
        loop {
            look = match look {
                Look::Begin => {
                    still = chips.iter().map(Vec::as_slice).collect();
                    bit = 0;
                    search.begun(!chips.is_empty())
                }
                Look::Bit { or_else } => {
                    let of = |chip: &[u8]| chip[bit / 8] >> (bit % 8) & 1 == 1;
                    // Whoever says 0 pulls the line down.
                    let (first, second) = (still.iter().all(|chip| of(chip)), still.iter().all(|chip| !of(chip)));
                    let written = if first == second { or_else } else { first };
                    still.retain(|chip| of(chip) == written);
                    bit += 1;
                    search.heard(first, second)
                }
                Look::Found(address) => {
                    found.push(address);
                    search.next()
                }
                Look::Over => break,
                Look::Trouble(trouble) => {
                    assert_eq!((trouble, chips.len()), (Trouble::NoAnswer, 0), "{}", case.name());
                    break;
                }
            };
        }
        let found: Vec<String> = found.iter().map(Address::to_string).collect();
        assert_eq!(found, case.all("found").collect::<Vec<_>>(), "{}", case.name());
    }
}

#[test]
fn units_and_distances_are_those_of_the_apps() {
    let is_near = |ours: f32, theirs: f32| (ours - theirs).abs() <= theirs.abs() * 1e-5;
    let golden = recorded();
    for case in golden.cases().iter().filter(|case| case.name().starts_with("units ")) {
        let [temperature, humidity, pressure] =
            ["temperature", "humidity", "pressure"].map(|key| number(case.get(key)));
        assert!(is_near(TemperatureUnit::Fahrenheit.of_celsius(temperature), number(case.get("fahrenheit"))));
        for (unit, theirs) in PressureUnit::ALL.into_iter().zip(case.get("pressures").split(' ')) {
            assert!(is_near(unit.of_pascals(pressure), number(theirs)), "{}: {unit:?}", case.name());
        }
        // Below 80 °F its formula does not hold: a room of 20 °C does not feel like 25 °C.
        let wanted = if temperature < 26.0 { 19.68 } else { number(case.get("heat index")) };
        assert!((heat_index(temperature, humidity) - wanted).abs() < 0.01, "{}", case.name());
    }
    for case in golden.cases() {
        let Some(us) = case.name().strip_prefix("echo ") else { continue };
        let ours = distance(us.parse().expect("a time"), Air::default()).expect("something is there");
        assert!(is_near(ours, number(case.get("meters"))), "{}", case.name());
    }
}

/// Air that is full settles at once, and the middle one is in every table of dew points.
#[test]
fn water_settles_where_the_tables_say() {
    for (temperature, humidity, wanted) in [(25.0, 100.0, 25.0), (25.0, 50.0, 13.9), (-5.0, 100.0, -5.0)] {
        let ours = dew_point(temperature, humidity).expect("there is water");
        assert!((ours - wanted).abs() < 0.1, "{temperature} °C and {humidity} %: {ours}");
    }
}
