// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the file, by the keys that a person presses. The codes are read where a computer would get them.

use oxiflipper_design::{Key, Turn};
use oxiflipper_golden::{Case, Golden};
use oxiflipper_kit::{Card, Language, Stroke, Through};
use oxiflipper_stage::{Body, Slot, Stage};
use oxiflipper_totp::Authenticator;
use oxiflipper_totp::codes::{Algorithm, Digits, Encoding, Plain};
use oxiflipper_totp::typing::Layout;

const FILE: &str = "totp.conf";
const HEADER: &str = "Filetype: Flipper TOTP plugin config file\n";
/// The clock of the stage, in periods of 30 seconds.
const PERIOD: u64 = 1_798_209_120 / 30;

fn golden() -> Golden {
    oxiflipper_golden::open("apps/totp")
}

fn case<'a>(golden: &'a Golden, name: &str) -> &'a Case {
    golden.cases().iter().find(|case| case.name() == name).unwrap_or_else(|| panic!("no case is called {name}"))
}

fn slot(text: &str) -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, text.as_bytes());
    slot
}

/// On the device of the recordings, where Momentum's app made its keys, with a computer at the cable.
fn open(slot: Slot) -> Stage<Authenticator> {
    let mut body = Body::default();
    body.chip = "80E1260012345678";
    let key = |slot| std::array::from_fn(|at| if at == 0 { slot } else { at as u8 });
    body.slots = (12..=40).map(|slot| (slot, key(slot))).collect();
    open_on(body, slot)
}

fn open_on(body: Body, slot: Slot) -> Stage<Authenticator> {
    let mut stage = Stage::with_body(slot, body, Language::English, Turn::Landscape);
    stage.connect(Through::Cable, true);
    stage
}

fn press(stage: &mut Stage<Authenticator>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn text(stage: &Stage<Authenticator>) -> &str {
    stage.slot().text(FILE).expect("a file")
}

fn backups(stage: &Stage<Authenticator>) -> Vec<&str> {
    let names = stage.slot().names().filter(|name| name.starts_with("backups/"));
    names.map(|name| stage.slot().text(name).expect("a text")).collect()
}

/// What a computer has once the account on the screen is typed there.
fn typed(stage: &mut Stage<Authenticator>) -> String {
    let before = stage.typed().len();
    press(stage, &[Key::Ok, Key::Ok]);
    stage.wait(3_000);
    let letters = || (b'0'..=b'9').chain(b'A'..=b'Z');
    let read = |stroke: &Stroke| {
        letters().find(|letter| Layout::Qwerty.stroke(*letter) == Some(*stroke)).map_or('?', char::from)
    };
    stage.typed()[before..].iter().map(read).collect()
}

fn code(algorithm: Algorithm, secret: &[u8], counter: u64, digits: Digits) -> String {
    algorithm.code(&Plain::new(secret).expect("a secret"), counter, digits).as_str().to_owned()
}

fn bytes(case: &Case, key: &str) -> Vec<u8> {
    match case.get(key) {
        "-" => Vec::new(),
        text => text.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("a byte")).collect(),
    }
}

/// The keys of the PIN in a case, and OK.
fn pin(case: &Case) -> Vec<Key> {
    let key = |arrow: &u8| match arrow {
        2 => Key::Up,
        5 => Key::Left,
        8 => Key::Right,
        _ => Key::Down,
    };
    let keys: Vec<Key> = bytes(case, "pin").iter().map(key).collect();
    if keys.is_empty() { keys } else { [keys, vec![Key::Ok]].concat() }
}

/// An account that counts its uses, so that its code does not depend on when it is asked for.
fn counting(name: &str, case: &Case, counter: u8) -> String {
    let (locked, length) = (case.get("locked"), bytes(case, "secret").len());
    format!(
        "TokenName: {name}\nTokenSecret: {locked}\nTokenSecretLength: {length}\nTokenAlgo: 0\nTokenDigits: 8\n\
         TokenDuration: 30\nTokenAutomationFeatures: 0\nTokenType: 1\n\
         TokenCounter: {counter:02X} 00 00 00 00 00 00 00\n"
    )
}

/// Two accounts with no PIN, as Momentum writes them, and lines of somebody else.
fn two(golden: &Golden) -> [String; 3] {
    let [first, second] = ["20", "7"].map(|count| case(golden, &format!("lock 3 in 12 with no PIN, {count} bytes")));
    let (salt, mark) = (first.get("salt"), first.get("mark"));
    let head = format!(
        "{HEADER}Version: 14\nCryptoVersion: 3\nCryptoKeySlot: 12\n# Mine\nTimezone: -3.000000\nNotificationMethod: 3\n\
         AutomationMethod: 1\nAutomationKbLayout: 0\nBadBTProfile: 0\nAutomationInitialDelay: 500\nFont: 0\n\
         UITokenDigitGrouping: 0\nSalt: {salt}\nCrypto: {mark}\nPinIsSet: false\n"
    );
    [head, counting("Mail", first, 5) + "TokenColor: blue\n# The first\n", counting("Bank", second, 9)]
}

#[test]
fn a_file_opens_with_the_keys_that_momentum_made() {
    let golden = golden();
    let is_here = |case: &&Case| case.name().starts_with("lock") && case.get("slot") != "2";
    for case in golden.cases().iter().filter(is_here) {
        let (scheme, slot_number) = (case.get("scheme"), case.get("slot"));
        let (salt, mark, has_pin) = (case.get("salt"), case.get("mark"), case.get("pin") != "-");
        let old = format!(
            "{HEADER}Version: 14\nCryptoVersion: {scheme}\nCryptoKeySlot: {slot_number}\nSalt: {salt}\nCrypto: {mark}\n\
             PinIsSet: {has_pin}\n{}",
            counting("Mail", case, 5)
        );
        let expected = code(Algorithm::Sha1, &bytes(case, "secret"), 5, Digits::Eight);

        let mut stage = open(slot(&old));
        press(&mut stage, &pin(case));
        if scheme == "3" {
            assert_eq!(text(&stage), old, "{}", case.name());
        } else {
            assert_eq!(backups(&stage), [old.as_str()], "{}", case.name());
            assert!(text(&stage).contains("\nCryptoVersion: 3\nCryptoKeySlot: 12\n"), "{}", case.name());
            stage.wait(1_000);
            stage.press(Key::Ok);
        }
        assert_eq!(typed(&mut stage), expected, "{}", case.name());

        let mut again = open(stage.slot().clone());
        press(&mut again, &pin(case));
        assert_eq!(typed(&mut again), expected, "{} again", case.name());
    }
}

#[test]
fn a_file_that_only_momentum_can_open_stays_as_it_is() {
    let golden = golden();
    let lock = case(&golden, "lock 1 in 2 with no PIN, 20 bytes");
    let (salt, mark, locked) = (lock.get("salt"), lock.get("mark"), lock.get("locked"));
    let old = format!(
        "{HEADER}Version: 1\nBaseIV: {salt}\nCrypto: {mark}\nPinIsSet: false\nTokenName: Mail\nTokenSecret: {locked}\n"
    );
    let mut stage = open(slot(&old));
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    assert_eq!((text(&stage), backups(&stage).len()), (old.as_str(), 0));
}

#[test]
fn locked_secrets_without_their_mark_are_not_locked_once_more() {
    let [head, first, second] = two(&golden());
    let head: String = head.replace("\nCrypto: ", "\nCrypt0: ");
    let old = head + &first + &second;
    let mut stage = open(slot(&old));
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    assert_eq!((text(&stage), backups(&stage).len()), (old.as_str(), 0));
}

#[test]
fn a_device_without_the_keys_of_momentum_locks_with_its_own() {
    let mut stage = open_on(Body::default(), Slot::new(Card::In(&[])));
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Ok]);
    stage.type_text("Mail");
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("JBSWY3DPEHPK3PXP");
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    // No slot of the chip, so that Momentum's app says that it cannot open it and leaves it as it is.
    assert!(text(&stage).contains("\nCryptoVersion: 3\nCryptoKeySlot: 0\n"));
    let expected = typed(&mut stage);
    assert_eq!(expected.len(), 6);
    assert_eq!(typed(&mut open_on(Body::default(), stage.slot().clone())), expected);

    let mut other = Body::default();
    other.own_key = Some([1; 32]);
    let mut erased = open_on(other, stage.slot().clone());
    let told = erased.draw();
    assert_eq!(typed(&mut erased), "");
    assert!(erased.draw() == told, "it says that the key is another one, and asks for no PIN");
    assert_eq!(text(&erased), text(&stage));
}

#[test]
fn a_file_of_an_old_version_becomes_a_new_one() {
    let golden = golden();
    let lock = case(&golden, "lock 2 in 12 with a short PIN, 20 bytes");
    let (salt, mark, locked) = (lock.get("salt"), lock.get("mark"), lock.get("locked"));
    let secret = bytes(lock, "secret");
    let versions = [
        (1, "", Algorithm::Sha1, Digits::Six),
        (4, "TokenAlgo: sha256\nTokenDigits: 8\nTokenDuration: 30\n", Algorithm::Sha256, Digits::Eight),
        (5, "TokenAlgo: 2\nTokenDigits: 8\nTokenDuration: 30\n", Algorithm::Sha512, Digits::Eight),
    ];
    for (version, rest, algorithm, digits) in versions {
        let old = format!(
            "{HEADER}Version: {version}\nCryptoVersion: 2\nCryptoKeySlot: 12\nBaseIV: {salt}\nCrypto: {mark}\n\
             Timezone: 0\nTokenName: Mail\nTokenSecret: {locked}\n{rest}"
        );
        let mut stage = open(slot(&old));
        press(&mut stage, &pin(lock));
        stage.press(Key::Ok);
        assert_eq!(typed(&mut stage), code(algorithm, &secret, PERIOD, digits), "version {version}");
        assert_eq!(backups(&stage), [old.as_str()]);
        assert!(text(&stage).starts_with(&format!("{HEADER}Version: 14\n")));
    }
}

#[test]
fn a_secret_that_somebody_wrote_in_the_file_is_locked() {
    let old = format!(
        "{HEADER}Version: 14\nCryptoVersion: 3\nCryptoKeySlot: 12\n# By hand\nTokenName: Mail\n\
         TokenSecret: JBSWY3DPEHPK3PXP\n# Not a secret\nTokenName: Bank\nTokenSecret: 0189\n"
    );
    let mut stage = open(slot(&old));
    // No PIN.
    stage.press(Key::Ok);
    let secret = Plain::read("JBSWY3DPEHPK3PXP", Encoding::Base32).expect("a secret");
    assert_eq!(typed(&mut stage), Algorithm::Sha1.code(&secret, PERIOD, Digits::Six).as_str());
    let new = text(&stage);
    assert!(!new.contains("JBSWY3DPEHPK3PXP") && new.contains("\nTokenSecretLength: 10\n"));
    // What cannot be read stays for whoever wrote it.
    assert!(
        new.contains("\n# By hand\n") && new.contains("\n# Not a secret\n") && new.contains("\nTokenSecret: 0189\n")
    );
}

#[test]
fn a_new_file_has_what_momentum_looks_for() {
    let mut stage = open(Slot::new(Card::In(&[])));
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Ok]);
    stage.type_text("Mail");
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text("jbsw y3dp ehpk 3pxp");
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);

    // Noise and what comes of it.
    let is_locked = |line: &str| ["Salt: ", "Crypto: ", "TokenSecret: "].iter().any(|key| line.starts_with(key));
    let lines: Vec<&str> = text(&stage).lines().map(|line| if is_locked(line) { "..." } else { line }).collect();
    let expected = "Filetype: Flipper TOTP plugin config file\nVersion: 14\nCryptoVersion: 3\nCryptoKeySlot: 12\n\
        # Config file format specification can be found here: https://t.ly/zwQjE\nTimezone: 0.000000\n\
        NotificationMethod: 3\nAutomationMethod: 1\nAutomationKbLayout: 0\nBadBTProfile: 0\n\
        AutomationInitialDelay: 500\nFont: 0\nUITokenDigitGrouping: 0\n...\n...\nPinIsSet: false\n\
        TokenName: Mail\n...\nTokenSecretLength: 10\nTokenAlgo: 0\nTokenDigits: 6\nTokenDuration: 30\n\
        TokenAutomationFeatures: 0\nTokenType: 0\nTokenCounter: 00 00 00 00 00 00 00 00";
    assert_eq!(lines.join("\n"), expected);
    assert_eq!(typed(&mut stage), typed(&mut open(stage.slot().clone())));
}

#[test]
fn a_long_secret_is_typed_at_once() {
    let golden = golden();
    let mut stage = open(slot(&two(&golden)[0]));
    let secret = "GEZDGNBVGY3TQOJQ".repeat(6);
    press(&mut stage, &[Key::Ok, Key::Ok]);
    stage.type_text("Mail");
    press(&mut stage, &[Key::Down, Key::Ok]);
    stage.type_text(&secret);
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    // The clock is three hours behind UTC in this file.
    let counter = PERIOD + 3 * 60 * 2;
    assert_eq!(typed(&mut stage), code(Algorithm::Sha1, "1234567890".repeat(6).as_bytes(), counter, Digits::Six));
}

#[test]
fn a_change_leaves_all_that_it_is_not_about() {
    let golden = golden();
    let [head, first, second] = two(&golden);
    let whole = [head.as_str(), &first, &second].concat();
    let after = |keys: &[Key]| {
        let mut stage = open(slot(&whole));
        press(&mut stage, keys);
        text(&stage).to_owned()
    };
    use Key::{Back, Down, Left, Ok, Right, Up};

    let counted = first.replace("Counter: 05", "Counter: 06");
    assert_eq!(after(&[Ok, Down, Ok]), [head.as_str(), &counted, &second].concat(), "the next code");
    assert_eq!(after(&[Ok, Down, Down, Down, Right, Back]), [head.as_str(), &second, &first].concat(), "the place");
    assert_eq!(after(&[Right, Ok, Down, Down, Down, Left, Down]), [head.as_str(), &second, &first].concat());
    assert_eq!(after(&[Ok, Up, Ok, Ok]), whole, "the first answer keeps it");
    assert_eq!(after(&[Ok, Up, Ok, Down, Ok]), [head.as_str(), &second].concat(), "one less");
    let quiet = head.replace("NotificationMethod: 3", "NotificationMethod: 2");
    let sound = [Down, Down, Ok, Down, Down, Down, Down, Ok, Back];
    assert_eq!(after(&sound), [quiet.as_str(), &first, &second].concat(), "the settings");
    // Name, secret, what makes a new code, the algorithm.
    let edit = [Right, Ok, Down, Down, Ok, Down, Down, Down, Ok, Up, Up, Up, Up, Ok];
    let changed = second.replace("TokenAlgo: 0\nTokenDigits: 8", "TokenAlgo: 1\nTokenDigits: 6");
    assert_eq!(after(&edit), [head.as_str(), &first, &changed].concat(), "the account");
}

#[test]
fn a_card_that_goes_away_leaves_the_old_pin_or_the_new_one() {
    let golden = golden();
    let whole = two(&golden).concat();
    let secret = bytes(case(&golden, "lock 3 in 12 with no PIN, 20 bytes"), "secret");
    let expected = code(Algorithm::Sha1, &secret, 5, Digits::Eight);
    let new_pin = [Key::Up, Key::Left, Key::Ok];
    let mut has_changed = false;
    for writes in 0..60 {
        let mut stage = open(slot(&whole));
        press(&mut stage, &[Key::Down, Key::Down, Key::Ok, Key::Up, Key::Ok]);
        stage.change_slot(|slot| slot.writes = Some(writes));
        press(&mut stage, &new_pin);
        press(&mut stage, &new_pin);

        let mut card = stage.slot().clone();
        (card.trouble, card.writes) = (None, None);
        let mut again = open(card);
        has_changed = text(&again) != whole;
        if has_changed {
            press(&mut again, &new_pin);
        }
        assert_eq!(typed(&mut again), expected, "after {writes} pieces");
        if has_changed {
            assert_eq!(backups(&again), [whole.as_str()]);
            break;
        }
    }
    assert!(has_changed);
}

#[test]
fn the_accounts_close_after_a_minute() {
    let golden = golden();
    let lock = case(&golden, "lock 3 in 12 with a short PIN, 7 bytes");
    let old = format!(
        "{HEADER}Version: 14\nCryptoVersion: 3\nCryptoKeySlot: 12\nSalt: {}\nCrypto: {}\nPinIsSet: true\n{}",
        lock.get("salt"),
        lock.get("mark"),
        counting("Mail", lock, 5)
    );
    let closed = open(slot(&old)).draw();
    let mut stage = open(slot(&old));
    press(&mut stage, &[Key::Up, Key::Ok]);
    let refused = stage.draw();
    press(&mut stage, &pin(lock));
    assert!(stage.draw() != refused, "the right one opens it after a wrong one");
    let is_open = stage.draw();
    stage.wait(50_000);
    stage.press(Key::Left);
    stage.wait(50_000);
    assert!(stage.draw() == is_open);
    stage.wait(12_000);
    assert!(stage.draw() == closed);
}

#[test]
fn a_code_that_waited_for_the_computer_is_that_of_now() {
    let old = format!(
        "{HEADER}Version: 14\nCryptoVersion: 3\nCryptoKeySlot: 12\nPinIsSet: false\nTokenName: Mail\n\
         TokenSecret: JBSWY3DPEHPK3PXP\n"
    );
    let mut stage = open(slot(&old));
    stage.press(Key::Ok);
    stage.connect(Through::Cable, false);
    press(&mut stage, &[Key::Ok, Key::Ok]);
    stage.wait(60_000);
    stage.connect(Through::Cable, true);
    stage.wait(3_000);
    let secret = Plain::read("JBSWY3DPEHPK3PXP", Encoding::Base32).expect("a secret");
    let codes = [1, 2, 3].map(|later| {
        let code = Algorithm::Sha1.code(&secret, PERIOD + later, Digits::Six);
        code.as_str().bytes().filter_map(|letter| Layout::Qwerty.stroke(letter)).collect::<Vec<_>>()
    });
    assert!(codes.iter().any(|code| code == stage.typed()));
}
