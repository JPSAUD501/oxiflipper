// SPDX-License-Identifier: GPL-3.0-only

//! The same signals and files as the C of Weather Station and TPMS Reader (`tools/codes/weather`) and as the weather
//! sensors of Momentum's own firmware (`tools/oracle`), and the messages that are published for some sensors.

use oxiflipper_files::{Decimal, Error, Fault, Writer, parts};
use oxiflipper_golden::{Case, unquote};
use oxiflipper_signal::{Decoder, Level, Pulse};
use oxiflipper_subghz::{Preset, Radio};
use oxiflipper_weather::{
    Added, Battery, Heard, Latest, Reading, Receiver, Saved, SavedReader, Sensor, Tire, TireReceiver,
};

/// The clocks of the two recorders.
const TIME: u32 = 1_735_689_600;
const ORACLE_TIME: u32 = 1_700_000_000;

fn open(file: &[u8]) -> Result<Saved, Error> {
    let mut reader = SavedReader::new();
    parts(file, |part| reader.read(&part))?;
    reader.finish()
}

fn write(saved: &Saved) -> String {
    let mut file = [0; 2048];
    let length = Writer::new(saved.lines()).fill(&mut file);
    String::from_utf8(file[..length].to_vec()).expect("a file is text")
}

/// What is heard in a signal. A sensor repeats itself, so the same twice in a row counts once.
fn hear<D: Decoder>(mut receiver: D, case: &Case, heard: fn(D::Found) -> Heard) -> Vec<Heard> {
    let pulses = case.pulses("pulses");
    let found = pulses.iter().filter_map(|pulse| {
        let level = if *pulse > 0 { Level::High } else { Level::Low };
        receiver.feed(Pulse::new(level, pulse.unsigned_abs()))
    });
    let mut all: Vec<Heard> = found.map(heard).collect();
    all.extend(receiver.silence().map(heard));
    all.dedup();
    all
}

/// What the C gets wrong, so that our line is another one.
fn is_better(heard: &Heard, key: &str) -> bool {
    match heard {
        // It takes 25 mbar for 2.5 psi and four flags for a part of the number, and has no numbers below 0 °C.
        Heard::Tire(tire) => matches!(key, "Pressure" | "Id") || (key == "Temp" && tire.temperature().celsius() < 0),
        Heard::Weather(reading) => match reading.sensor {
            // Bits of the message that was heard before, or of the preamble, are above those of this one.
            Sensor::AmbientWeather => key == "Data",
            // It takes what changes by itself and the channel for a part of the id.
            Sensor::OregonV1 => matches!(key, "Data" | "Batt" | "Id"),
            // It takes a bit of the id for the battery.
            Sensor::AuriolHg06061 => matches!(key, "Batt" | "Id"),
            // It calls a good battery low, or reads it from another field.
            Sensor::Acurite606Tx | Sensor::AuriolAhfl => key == "Batt",
            // The one of the firmware never calls the battery low.
            Sensor::SolightTe44 => key == "Batt" && reading.battery == Some(Battery::Low),
            // It counts the channels from 0, and the sensor from 1.
            Sensor::EmosE601x | Sensor::VaunoEn8822c => matches!(key, "Batt" | "Ch"),
            // It does not know that this one has a button.
            Sensor::Infactory => key == "Btn",
            // It says that nobody pressed a button that the sensor does not have.
            Sensor::Bl999 => key == "Btn",
            // It has no way to say that this message has no temperature.
            Sensor::LacrosseTx => key == "Temp" && reading.temperature.is_none(),
            _ => false,
        },
    }
}

fn is_same(ours: &str, theirs: &str) -> bool {
    let decimal = |text: &str| text.contains('.').then(|| text.parse::<Decimal>().ok()).flatten();
    match (decimal(ours), decimal(theirs)) {
        // They are floats there.
        (Some(ours), Some(theirs)) => ours.0.abs_diff(theirs.0) <= 10,
        _ => ours == theirs,
    }
}

/// The fields that both files have, and that are the same or better in ours.
fn compare(name: &str, heard: &Heard, ours: &str, theirs: &str) {
    assert_eq!(ours.lines().count(), theirs.lines().count(), "{name}: {ours}");
    for (line, their_line) in ours.lines().zip(theirs.lines()) {
        let (key, value) = line.split_once(": ").expect("each line has a key");
        let (their_key, their_value) = their_line.split_once(": ").expect("each line has a key");
        assert_eq!(key, their_key, "{name}");
        assert!(is_same(value, their_value) || is_better(heard, key), "{name}: {line}, not {their_line}");
    }
}

#[test]
fn hears_and_saves_what_the_apps_do() {
    for case in oxiflipper_golden::open("apps/weather").cases() {
        let name = case.name();
        let heard = if name.starts_with("Schrader") {
            hear(TireReceiver::new(), case, Heard::Tire)
        } else {
            hear(Receiver::new(), case, Heard::Weather)
        };
        let files: Vec<Vec<u8>> = case.all("file").map(unquote).collect();
        if case.find("celsius").is_none() && !files.is_empty() {
            assert_eq!(heard.len(), files.len(), "{name}: {heard:?}");
        }
        for (heard, file) in heard.iter().zip(&files) {
            let theirs = open(file).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let ours = Saved { radio: theirs.radio, heard: *heard, time: TIME };
            let text = str::from_utf8(file).expect("a file is text");
            let written = write(&ours);
            compare(name, heard, &written, text);
            // What the C wrote opens as what we heard, and so does what we wrote.
            let is_half = matches!(heard, Heard::Weather(reading) if reading.sensor == Sensor::LacrosseTx);
            assert!(is_half || theirs == ours, "{name}: {theirs:?}, not {ours:?}");
            assert_eq!(open(written.as_bytes()), Ok(ours), "{name}");
        }
        if let Some(saved) = case.find("saved") {
            let saved = open(&unquote(saved)).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert_eq!(heard.first(), Some(&saved.heard), "{name}");
        }
        if let Some(tenths) = case.find("celsius") {
            let [Heard::Weather(reading)] = heard[..] else { panic!("{name}: {heard:?}") };
            assert_eq!(reading.temperature.map(|warm| warm.celsius().to_string()).as_deref(), Some(tenths), "{name}");
            assert_eq!(reading.humidity.map(|percent| percent.to_string()).as_deref(), case.find("humidity"), "{name}");
        }
        for heard in heard {
            let Heard::Weather(reading) = heard else { continue };
            assert_eq!(reading.checksum(), reading.more.map(|_| true), "{name}");
            let again = Reading::again(reading.sensor, reading.bits, reading.data, reading.beside());
            assert_eq!(again, reading, "{name}");
        }
    }
}

/// The firmware has another copy of these sensors than the app, and leaves them out of what it listens for.
#[test]
fn hears_what_the_firmware_would() {
    let signals = oxiflipper_golden::open("apps/weather");
    for case in oxiflipper_golden::open("subghz/weather").cases() {
        let name = case.name();
        let signal = signals.cases().iter().find(|signal| signal.name() == name).expect("the signal is there");
        let files: Vec<String> = case.all("file").map(|file| String::from_utf8(unquote(file)).expect("text")).collect();
        let heard = hear(Receiver::new(), signal, Heard::Weather);
        if files.is_empty() {
            continue;
        }
        assert_eq!(heard.len(), files.len(), "{name}: {heard:?}");
        for (heard, theirs) in heard.iter().zip(&files) {
            let radio = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None };
            let ours = write(&Saved { radio, heard: *heard, time: ORACLE_TIME });
            let ours = &ours[ours.find("Protocol: ").expect("it is there")..];
            compare(name, heard, ours, theirs);
        }
    }
}

fn file(sensor: Sensor, bits: u8, message: u64) -> String {
    format!(
        "Filetype: Flipper Weather Station Key File\nVersion: 1\nFrequency: 433920000\n\
         Preset: FuriHalSubGhzPresetOok650Async\nProtocol: {}\nBit: {bits}\nData: {}\nTs: 0\n",
        sensor.name(),
        message.to_be_bytes().map(|byte| format!("{byte:02X}")).join(" "),
    )
}

fn opened(sensor: Sensor, bits: u8, message: u64) -> Reading {
    match open(file(sensor, bits, message).as_bytes()).expect("the file is right").heard {
        Heard::Weather(reading) => reading,
        Heard::Tire(tire) => panic!("{tire:?}"),
    }
}

#[test]
fn a_file_with_another_length_is_not_opened() {
    let opened = open(file(Sensor::NexusTh, 40, 5 << 28 | 0xF32).as_bytes());
    assert_eq!(opened, Err(Error { line: 6, fault: Fault::OutOfRange }));
}

/// Most are from rtl_433, whose descriptions of the sensors say what the display of some showed.
#[test]
fn reads_the_published_messages() {
    let low = Some(Battery::Low);
    let fine = Some(Battery::Fine);
    let examples = [
        (Sensor::GtWt02, 37, 0x34_00ED_4760_u64 >> 3, 237, 35, 1, fine),
        // The text next to this one calls the battery fine, but the bit is one that the same text calls low.
        (Sensor::GtWt02, 37, 0x34_8F87_1590 >> 3, -121, 0, 1, low),
        // These are published with a 1 for each short pulse, which is a 0 here.
        (Sensor::GtWt03, 41, !(0x17CF_BEFA_6A80 >> 7), 261, 48, 1, fine),
        (Sensor::GtWt03, 41, !(0x01CF_6F11_B280 >> 7), 238, 48, 2, low),
        (Sensor::GtWt03, 41, !(0x01C8_D02B_7680 >> 7), -44, 55, 3, fine),
        // The text next to this one works its 0xFA2 out as -93, and the two's complement that it names gives -94.
        (Sensor::VaunoEn8822c, 42, 0xAF0F_A27C_01C0 >> 6, -94, 62, 1, fine),
        // Published with every bit turned around. This is the part that a file keeps.
        (Sensor::EmosE601x, 120, !0xE73F_36DA_FF5D & 0xFFFF_FFFF_FFFF, 201, 37, 1, low),
        (Sensor::AuriolAhfl, 42, 0xF200_EF7C_4140 >> 6, 239, 62, 1, low),
        (Sensor::Infactory, 40, 0x0F_305C_E761, 148, 76, 1, fine),
        // From the comment of the decoder in the firmware, which reads another battery and another id in it.
        (Sensor::AuriolHg06061, 37, 0xF_4904_CF5D << 1, 76, 93, 2, fine),
    ];
    for (sensor, bits, message, celsius, humidity, channel, battery) in examples {
        let reading = opened(sensor, bits, message);
        let temperature = reading.temperature.map(|temperature| temperature.celsius());
        let values = (temperature, reading.humidity, reading.channel, reading.battery);
        assert_eq!(values, (Some(celsius), Some(humidity), Some(channel), battery), "{sensor:?} {message:X}");
    }
}

#[test]
fn the_list_has_one_line_for_each_sensor() {
    let message = |id: u64, kind: u64, digits: u64| 0x0A << 36 | kind << 32 | id << 25 | digits << 12;
    let warm = opened(Sensor::LacrosseTx, 44, message(5, 0, 0x712));
    let damp = opened(Sensor::LacrosseTx, 44, message(5, 0xE, 0x480));
    let other = opened(Sensor::NexusTh, 36, 5 << 28 | 0xF00 | 50);
    let third = opened(Sensor::NexusTh, 36, 6 << 28 | 0xF00 | 50);

    let mut latest: Latest<Reading, (), 2> = Latest::new();
    assert_eq!(latest.add(warm, (), 0), Added::New(0));
    assert_eq!(latest.add(warm, (), 400), Added::Repeated);
    // It goes on for as long as the pauses are short.
    assert_eq!(latest.add(warm, (), 800), Added::Repeated);
    assert_eq!(latest.add(other, (), 900), Added::New(1), "another kind of sensor has the same id");
    assert_eq!(latest.add(third, (), 1000), Added::Full);
    assert_eq!(latest.add(damp, (), 1100), Added::Again(0), "a full list still hears those that are in it");

    let line = latest.get(0).expect("it is there");
    assert_eq!((line.heard.temperature, line.heard.humidity, line.time), (warm.temperature, Some(48), 1100));

    // Whoever keeps it in short has both too, and so does a file.
    assert_eq!(Reading::again(Sensor::LacrosseTx, 44, line.heard.data, line.heard.beside()), line.heard);
    let radio = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None };
    let saved = Saved { radio, heard: Heard::Weather(line.heard), time: TIME };
    assert_eq!(open(write(&saved).as_bytes()), Ok(saved));
}

/// In hundredths of a bar, from what rtl_433 says that a step is.
#[test]
fn a_tire_has_a_pressure_in_its_range() {
    for (data, bar, celsius) in [(0x3000_8784_5609_4CD0, 22, 26), (0x3000_8784_5607_4D01, 17, 27)] {
        let tire = Tire { sensor: oxiflipper_weather::TireSensor::SchraderGg4, data };
        assert_eq!((tire.pressure().pascals() / 1000, tire.temperature().celsius()), (bar, celsius * 10));
        assert_eq!(tire.id(), 0x0087_8456);
    }
}
