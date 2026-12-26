// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;
use oxiflipper_kit::{Block, Crypt, Deed, Device, Glow, NoKey, NoRandom, Rgb};
use oxiflipper_totp::codes::{Algorithm, Digits, Encoding, Plain};
use oxiflipper_totp::config::Zone;
use oxiflipper_totp::keys::{Slot, chain};
use oxiflipper_totp::lock::{Arrow, Lock, Pin, Scheme};

fn bytes(case: &Case, key: &str) -> Vec<u8> {
    match case.get(key) {
        "-" => Vec::new(),
        text => text.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("a byte")).collect(),
    }
}

fn number<N: std::str::FromStr>(case: &Case, key: &str) -> N {
    case.get(key).parse().unwrap_or_else(|_| panic!("{}: {key} is no number", case.name()))
}

/// Gives the cases of this kind to `check`, and there has to be one.
fn each(kind: &str, check: impl Fn(&Case)) {
    let golden = oxiflipper_golden::open("apps/totp");
    let cases: Vec<&Case> = golden.cases().iter().filter(|case| case.name().starts_with(kind)).collect();
    assert!(!cases.is_empty(), "no case is called {kind}");
    cases.into_iter().for_each(check);
}

#[test]
fn the_codes_are_the_same() {
    each("count", |case| {
        let algorithm = Algorithm::named(case.get("algorithm")).expect("an algorithm that we know");
        let digits = Digits::new(number(case, "digits")).expect("as many digits as we have");
        let secret = Plain::new(&bytes(case, "secret")).expect("a secret");
        let code = algorithm.code(&secret, number(case, "counter"), digits);
        assert_eq!(code.as_str(), case.get("code"), "{}", case.name());
    });
    each("time", |case| {
        let zone = Zone(number(case, "zone"));
        let secret = Plain::new(&bytes(case, "secret")).expect("a secret");
        let counter = zone.counter(number(case, "time"), number(case, "seconds"));
        let code = Algorithm::Sha1.code(&secret, counter, Digits::Eight);
        assert_eq!(code.as_str(), case.get("code"), "{}", case.name());
    });
}

#[test]
fn a_written_secret_is_the_same() {
    each("base32", |case| {
        let text = String::from_utf8(case.quoted("text")).expect("a text");
        let secret = Plain::read(&text, Encoding::Base32).map(|secret| secret.as_slice().to_vec());
        // Upstream has a code for a secret of no bytes. Here it is not one.
        assert_eq!(secret.unwrap_or_default(), bytes(case, "secret"), "{}", case.name());
    });
}

/// The chip that the cases were recorded with: the first byte of each key is its slot.
struct Chip;

const ID: [u8; 8] = [0x80, 0xE1, 0x26, 0x00, 0x12, 0x34, 0x56, 0x78];

impl Device for Chip {
    fn use_slot(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        chain(&std::array::from_fn(|at| if at == 0 { slot } else { at as u8 }), crypt, start, blocks);
        Ok(())
    }

    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}
}

#[test]
fn a_secret_is_locked_and_opened_in_the_same_way() {
    let check = |case: &Case| {
        let mut pin = Pin::default();
        for arrow in bytes(case, "pin") {
            let arrows = [Arrow::Up, Arrow::Left, Arrow::Right, Arrow::Down];
            pin.push(arrows.into_iter().find(|known| *known as u8 == arrow).expect("an arrow"));
        }
        let slot = Slot::new(number(case, "slot")).expect("a slot");
        let scheme = Scheme::new(number(case, "scheme")).expect("a scheme");
        let salt = bytes(case, "salt").try_into().expect("16 bytes");
        let lock = Lock::new(scheme, slot, ID, &pin, &salt);
        let mark = bytes(case, "mark").try_into().expect("16 bytes");
        assert_eq!(lock.mark(&mut Chip), Ok(mark), "{}", case.name());
        assert_eq!(lock.fits(&mut Chip, &mark), Ok(true), "{}", case.name());

        let (secret, locked) = (bytes(case, "secret"), bytes(case, "locked"));
        let mut both = secret.clone();
        both.resize(locked.len(), 0);
        lock.close(&mut Chip, &mut both).expect("a key");
        assert_eq!(both, locked, "{}", case.name());
        lock.open(&mut Chip, &mut both).expect("a key");
        assert_eq!(both[..secret.len()], secret, "{}", case.name());
    };
    each("lock 2", check);
    each("lock 3", check);
}
