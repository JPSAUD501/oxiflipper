// SPDX-License-Identifier: GPL-3.0-only

//! What a radio heard of a real tire sensor, with what rtl_433 says that it means, and the same signals and files in
//! the decoder that Momentum has in its firmware (`subghz/tires`).

use oxiflipper_files::{Error, Fault, Writer, parts};
use oxiflipper_golden::Case;
use oxiflipper_signal::{Decoder, Level, Pulse};
use oxiflipper_subghz::{Preset, Radio};
use oxiflipper_weather::{Heard, Saved, SavedReader, Tire, TireReceiver};

const RADIO: Radio = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None };
/// The clock of the oracle.
const TIME: u32 = 1_700_000_000;

fn hear(case: &Case) -> Option<Tire> {
    let mut receiver = TireReceiver::new();
    let mut heard = case.pulses("pulses").into_iter().filter_map(|pulse| {
        let level = if pulse > 0 { Level::High } else { Level::Low };
        receiver.feed(Pulse::new(level, pulse.unsigned_abs()))
    });
    let tire = heard.next();
    assert_eq!(heard.next(), None, "{}", case.name());
    tire
}

fn open(file: &[u8]) -> Result<Saved, Error> {
    let mut reader = SavedReader::new();
    parts(file, |part| reader.read(&part))?;
    reader.finish()
}

#[test]
fn a_tire_says_what_rtl_433_reads() {
    for case in oxiflipper_golden::open("subghz/tires").cases() {
        let tire = hear(case);
        let said = tire.map(|tire| {
            let (pascals, tenths) = (tire.pressure().pascals(), tire.temperature().celsius());
            format!("{:02X} {:07X} {pascals} {}", tire.flags(), tire.id(), tenths / 10)
        });
        assert_eq!(said.as_deref(), case.find("sent"), "{}", case.name());
    }
}

#[test]
fn a_file_goes_both_ways() {
    for case in oxiflipper_golden::open("subghz/tires").cases() {
        let Some(tire) = hear(case) else { continue };
        let saved = Saved { radio: RADIO, heard: Heard::Tire(tire), time: TIME };
        let mut file = [0; 1024];
        let length = Writer::new(saved.lines()).fill(&mut file);
        let ours = String::from_utf8(case.quoted("ours")).expect("it is text");
        assert_eq!(str::from_utf8(&file[..length]), Ok(ours.as_str()), "{}", case.name());
        let short = ours.replace("Bit: 64", "Bit: 63");
        assert_eq!(open(short.as_bytes()).map_err(|error| error.fault), Err(Fault::OutOfRange), "{}", case.name());
        // Momentum opened that one, and wrote what it had read of it.
        assert!(ours.as_bytes().ends_with(&case.quoted("saved")), "{}", case.name());

        if case.find("file").is_some() {
            let radio = ours.split_inclusive('\n').skip(1).take(3).collect::<String>();
            let theirs = [b"Filetype: Flipper SubGhz Key File\n", radio.as_bytes(), &case.quoted("file")].concat();
            assert_eq!(open(&theirs), Ok(saved), "{}", case.name());
        }
    }
}
