// SPDX-License-Identifier: GPL-3.0-only

//! The files with settings and with keys, against what Momentum reads in them.

use oxiflipper_files::{Error, Fault, Writer, parts};
use oxiflipper_subghz::{
    Cipher, Group, Hidden, LastSettings, LastSettingsReader, Learning, MakerKey, Name, Protocol, Registers, Sealer,
    SecretReader, Secrets, Settings, SettingsReader, real_frequency,
};

use crate::support::{each_part, text, write};

#[test]
fn the_frequencies_and_presets_are_those_of_upstream() {
    for case in oxiflipper_golden::open("subghz-engine/settings").cases() {
        let mut settings: Settings = Settings::new();
        let mut reader = SettingsReader::default();
        let mut errors = Vec::new();
        let _ = parts::<()>(text(case, "file").as_bytes(), |part| {
            errors.extend(reader.read(&part, &mut settings).err());
            Ok(())
        });
        assert_eq!(
            !errors.is_empty(),
            case.name() == "a frequency that the radio cannot have" || case.name() == "another version"
        );

        let list =
            |key| -> Vec<u32> { case.get(key).split(' ').map(|word| word.parse().expect("it is a number")).collect() };
        assert_eq!(settings.frequencies().collect::<Vec<_>>(), list("frequencies"), "{}", case.name());
        assert_eq!([settings.default_frequency()][..], list("default"), "{}", case.name());
        assert_eq!(settings.hopping().collect::<Vec<_>>(), list("hopping"), "{}", case.name());

        // The last three are not in the library of upstream but in its app (`subghz.c`).
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<String>();
        let presets: Vec<String> =
            settings.presets().map(|(name, preset)| format!("{} {name}", hex(preset.registers().bytes()))).collect();
        assert_eq!(presets[..presets.len() - 3], case.all("preset").collect::<Vec<_>>(), "{}", case.name());
    }
}

/// Whoever only gives the sample its name has changed nothing. With the key that its comment shows, there is that one.
#[test]
fn the_sample_for_maker_keys_has_none_until_one_is_added() {
    struct NoCipher;
    impl Cipher for NoCipher {
        fn decrypt(&mut self, _: [u32; 4]) -> [u32; 4] {
            unreachable!("nothing in it is encrypted")
        }

        fn encrypt(&mut self, _: [u32; 4]) -> [u32; 4] {
            unreachable!("it is only read")
        }
    }
    let read = |file: &str| {
        let mut reader = SecretReader::default();
        let mut found = Vec::new();
        parts(file.as_bytes(), |part| reader.read(&part, &mut NoCipher).map(|secret| found.extend(secret)))
            .expect("it is good");
        assert_eq!(reader.missing(), None);
        found
    };
    let sample = include_str!("../../samples/keeloq_mfcodes_user.example");
    assert_eq!(read(sample), []);
    let line = sample.lines().find_map(|line| line.strip_prefix("# ").filter(|line| line.ends_with(":Example")));
    let key = MakerKey {
        name: Name::new("Example").expect("it fits"),
        learning: Learning::Normal,
        key: 0x0123_4567_89AB_CDEF,
    };
    assert_eq!(read(&format!("{sample}{}\n", line.expect("it shows one"))), [Secrets::Key(key)]);
}

/// Upstream goes to the first frequency of all then, which is 300 MHz.
#[test]
fn a_default_frequency_that_is_not_in_the_list_is_added() {
    let file = "Filetype: Flipper SubGhz Setting File\nVersion: 1\nDefault_frequency: 433123000\n";
    let mut settings: Settings = Settings::new();
    let mut reader = SettingsReader::default();
    parts(file.as_bytes(), |part| reader.read(&part, &mut settings)).expect("it is good");
    assert_eq!(settings.default_frequency(), 433_123_000);
    assert_eq!(settings.frequencies().last(), Some(433_123_000));
}

/// The errors, and the presets that the file adds, read with so much room for a line.
fn own_presets<const ROOM: usize>(file: &str) -> (Vec<Error>, Vec<(String, usize)>) {
    let mut settings: Settings = Settings::new();
    let mut reader = SettingsReader::default();
    let mut errors = Vec::new();
    each_part::<ROOM>(file, |part| errors.extend(reader.read(part, &mut settings).err()));
    let standard: Vec<_> = Settings::<1, 1>::new().presets().map(|(name, _)| name.to_owned()).collect();
    let own = settings.presets().filter(|(name, _)| !standard.iter().any(|other| other == name));
    let own = own.map(|(name, preset)| (name.to_owned(), preset.registers().bytes().len())).collect();
    (errors, own)
}

/// With registers missing, the radio would do something that nobody asked for.
#[test]
fn a_preset_with_a_damaged_line_is_not_there_at_all() {
    let registers = (1..=45).flat_map(|register| [register, 0x11]).chain([0; 10]);
    let bytes: Vec<String> = registers.map(|byte| format!("{byte:02X}")).collect();
    let file = |name: &str, bytes: &[String]| {
        format!(
            "Filetype: Flipper SubGhz Setting File\nVersion: 1\nCustom_preset_name: First\n\
             Custom_preset_name: {name}\nCustom_preset_data: {}\n\
             Custom_preset_name: Good\nCustom_preset_data: 02 0D 00 00 00 C0 00 00 00 00 00 00\n",
            bytes.join(" ")
        )
    };
    let good = |name: &str, length| (name.to_owned(), length);
    let first = Error { line: 4, fault: Fault::Missing("Custom_preset_data") };
    let whole = file("Mine", &bytes);
    assert_eq!(own_presets::<256>(&whole), (vec![first], vec![good("Mine", 100), good("Good", 12)]));
    assert_eq!(own_presets::<64>(&whole), own_presets::<256>(&whole));
    for at in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[at] = "0G".to_owned();
        let file = file("Mine", &damaged);
        let expected = (vec![first, Error { line: 5, fault: Fault::NotHex }], vec![good("Good", 12)]);
        assert_eq!(own_presets::<256>(&file), expected, "byte {at}");
        assert_eq!(own_presets::<64>(&file), expected, "byte {at}");
    }
    // Registers do not go to the name before the one that is wrong, which is all that line 4 says then.
    let (errors, own) = own_presets::<256>(&file(&"long".repeat(10), &bytes));
    assert_eq!(errors.iter().map(|error| error.line).collect::<Vec<_>>(), [4, 5]);
    assert_eq!(own, [good("Good", 12)]);
}

#[test]
fn registers_that_would_do_something_else_are_refused() {
    let good = [0x02, 0x0D, 0x21, 0xB6, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0];
    assert_eq!(Registers::new(&good).map(|registers| registers.pairs().count()), Ok(2));
    assert_eq!(Registers::new(&good[..13]), Err(Fault::TooFew));
    assert_eq!(Registers::new(&good[..4]), Err(Fault::TooFew));
    // To the chip this address is the order to transmit.
    let mut sends = good;
    sends[2] = 0x35;
    assert_eq!(Registers::new(&sends), Err(Fault::OutOfRange));
}

#[test]
fn the_last_settings_are_read_and_written_as_upstream_does() {
    for case in oxiflipper_golden::open("subghz-engine/last_settings").cases() {
        let mut settings = LastSettings::default();
        let mut reader = LastSettingsReader::default();
        let _ = parts::<()>(text(case, "file").as_bytes(), |part| {
            let _ = reader.read(&part, &mut settings);
            Ok(())
        });
        if case.name() == "a frequency and a preset that are not there" {
            // Whoever has the list of presets looks for it there.
            assert_eq!(settings.preset, 90);
            settings.preset = 1;
        }
        assert_eq!(write(settings.lines()), text(case, "saved"), "{}", case.name());
    }
}

#[test]
fn a_hidden_group_is_what_upstream_filters() {
    let golden = oxiflipper_golden::open("subghz/protocols");
    for (group, name) in [
        (Group::Cars, "cars"),
        (Group::Alarms, "alarms"),
        (Group::Sensors, "sensors"),
        (Group::Princeton, "princeton"),
        (Group::NiceFlorS, "nice_flor_s"),
    ] {
        let selection = Hidden::default().set(group, true).selection();
        for case in golden.cases() {
            let Some(protocol) = Protocol::named(case.name()) else { continue };
            let is_hidden = case.find("filters").is_some_and(|filters| filters.split(' ').any(|filter| filter == name));
            assert_eq!(selection.has(protocol), !is_hidden, "{}", case.name());
        }
    }
}

#[test]
fn the_protocols_hear_in_the_order_of_upstream() {
    let golden = oxiflipper_golden::open("subghz/protocols");
    let hears = |kind: &str| kind == "static" || kind == "dynamic";
    let theirs = golden.cases().iter().filter(|case| hears(case.get("type"))).map(|case| case.name());
    assert!(theirs.eq(Protocol::all().map(Protocol::name)));
}

/// Made up, and only here: it turns words around and adds to them, so that a mistake in the order of bytes, words or
/// blocks does not go unseen.
struct Made;

const PAD: [u32; 4] = [0x0102_0304, 0x1122_3344, 0x5566_7788, 0x99AA_BBCC];

impl Cipher for Made {
    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        let [a, b, c, d] = block;
        [d.wrapping_add(PAD[0]), a.wrapping_add(PAD[1]), b.wrapping_add(PAD[2]), c.wrapping_add(PAD[3])]
    }

    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        let [d, a, b, c] = block;
        [a.wrapping_sub(PAD[1]), b.wrapping_sub(PAD[2]), c.wrapping_sub(PAD[3]), d.wrapping_sub(PAD[0])]
    }
}

/// Made up, with sums that overflow in the middle of a word, where a carry would show.
const IV: [u8; 16] = 0xF12E_D344_9A75_C80B_6FE2_51BC_37A9_80FA_u128.to_be_bytes();

/// What upstream's own `subghz_keystore_mess_with_iv` makes of it. It is assembly of the chip, which the oracle leaves
/// out, so it ran on an emulated Cortex-M4.
const STIRRED: [u8; 16] = 0xF11F_0117_DE0F_3DD3_7A51_330D_F3E0_297A_u128.to_be_bytes();

/// The same secrets, as they are encrypted for a file.
fn sealed(secrets: &[Secrets]) -> String {
    let mut sealer = Sealer::new(IV);
    let mut file = vec![0; 256];
    let length = Writer::new(sealer.header(&secrets[0])).fill(&mut file);
    file.truncate(length);
    for secret in secrets {
        file.extend(sealer.seal(secret, &mut Made).as_bytes());
    }
    String::from_utf8(file).expect("it is text")
}

/// One line of an encrypted file: the text up to a whole number of blocks, each mixed with the one before it.
fn encrypted(before: &mut [u8; 16], text: &[u8]) -> String {
    let mut line = String::new();
    for block in text.chunks(16) {
        let mut mixed = *before;
        mixed.iter_mut().zip(block).for_each(|(byte, plain)| *byte ^= plain);
        let words = [0, 1, 2, 3].map(|at| u32::from_le_bytes(mixed[at * 4..][..4].try_into().expect("four bytes")));
        let bytes: Vec<u8> = Made.encrypt(words).iter().flat_map(|word| word.to_le_bytes()).collect();
        before.copy_from_slice(&bytes);
        line.extend(bytes.iter().map(|byte| format!("{byte:02X}")));
    }
    line + "\n"
}

fn read_secrets(file: &str) -> (Vec<Secrets>, Vec<Error>, Option<Fault>) {
    let mut reader = SecretReader::default();
    let (mut secrets, mut errors) = (Vec::new(), Vec::new());
    let _ = parts::<()>(file.as_bytes(), |part| {
        match reader.read(&part, &mut Made) {
            Ok(secret) => secrets.extend(secret),
            Err(error) => errors.push(error),
        }
        Ok(())
    });
    (secrets, errors, reader.missing())
}

fn key(name: &str, learning: Learning, key: u64) -> Secrets {
    Secrets::Key(MakerKey { name: Name::new(name).expect("it is short"), learning, key })
}

#[test]
fn keys_are_read_one_at_a_time() {
    const START: &str = "Filetype: Flipper SubGhz Keystore File\nVersion: 0\n";
    let plain = format!(
        "{START}Encryption: 0\n# mine\n1A2B3C4D5E6F7081:1:Test_Simple\n0000000000000005:9:Test\n\
         0000000000000005:8:A_name_of_31_letters_is_the_mos\n"
    );
    let (secrets, errors, missing) = read_secrets(&plain);
    let expected = [
        key("Test_Simple", Learning::Simple, 0x1A2B_3C4D_5E6F_7081),
        key("A_name_of_31_letters_is_the_mos", Learning::MagicSerial3, 5),
    ];
    assert_eq!((secrets, missing), (expected.to_vec(), None));
    assert_eq!(errors, [Error { line: 6, fault: Fault::Unknown }]);

    let mut before = STIRRED;
    let iv: String = IV.iter().map(|byte| format!(" {byte:02X}")).collect();
    let mut file = format!("{START}Encryption: 1\nIV:{iv}\n");
    for line in ["1A2B3C4D5E6F7081:1:Test_Simple", "0000000000000005:8:A_name_of_31_letters_is_the_mos"] {
        let mut padded = line.as_bytes().to_vec();
        padded.resize(padded.len().next_multiple_of(16), 0);
        file += &encrypted(&mut before, &padded);
    }
    assert_eq!(read_secrets(&file), (expected.to_vec(), vec![], None));
    assert_eq!(sealed(&expected), file);
}

#[test]
fn a_table_is_read() {
    let table: [u8; 32] = std::array::from_fn(|at| at as u8 * 7);
    let iv: String = IV.iter().map(|byte| format!(" {byte:02X}")).collect();
    let file = format!(
        "Filetype: Flipper SubGhz Keystore RAW File\nVersion: 0\nEncryption: 1\nIV:{iv}\nEncrypt_data: RAW\n{}",
        encrypted(&mut { STIRRED }, &table)
    );
    assert_eq!(read_secrets(&file), (vec![Secrets::Table(table)], vec![], None));
    assert_eq!(read_secrets(&(file.clone() + "\n\n")).0.len(), 1, "what follows it is not the same table again");
    assert_eq!(sealed(&[Secrets::Table(table)]), file.trim_end());
    let half = &file[..file.len() - 20];
    assert_eq!(read_secrets(half), (vec![], vec![], Some(Fault::TooFew)));
}

/// What Momentum shows on its display for the two that most remotes have.
#[test]
fn a_radio_is_tuned_to_the_nearest_step_below() {
    assert_eq!([433_920_000, 315_000_000].map(real_frequency), [433_919_830, 314_999_664]);
}
