// SPDX-License-Identifier: GPL-3.0-only

//! What comes out, against Momentum's app and against what is published.

use oxiflipper_flip_crypt::{
    Bytes, Code, FlipCrypt, Form, Group, Input, Key, Keys, LONGEST, Method, Number, Phrase, Way, Wrong, lesson,
};
use oxiflipper_kit::{App, Language, shipped_name};

fn choose(keys: &mut Keys, number: Number, value: u8) {
    let found = (0..=u8::MAX).any(|_| {
        keys.step(number, false);
        keys.number(number) == value
    });
    assert!(found, "{number:?} has no {value}");
}

/// The key as the tests write it: a phrase, or the numbers with a space between them.
fn keys(method: Method, key: &str) -> Keys {
    let mut keys = Keys::default();
    let mut numbers = key.split(' ').map(|number| number.parse());
    for each in method.keys() {
        match each {
            Key::Number(number) => choose(&mut keys, *number, numbers.next().expect("a number").expect("a number")),
            Key::Phrase(phrase) => keys.set_phrase(*phrase, key),
        }
    }
    keys
}

fn work(method: Method, way: Way, keys: &Keys, text: &str) -> Result<(String, Form), Wrong> {
    let mut made = Bytes::default();
    let form = method.work(&Input { way, keys, text }, &mut made)?;
    Ok((made.as_str().to_owned(), form))
}

fn give(method: Method, way: Way, key: &str, text: &str) -> Result<String, Wrong> {
    work(method, way, &keys(method, key), text).map(|(result, _)| result)
}

fn every_method() -> impl Iterator<Item = Method> {
    Group::ALL.into_iter().flat_map(|group| group.methods()).copied()
}

#[test]
fn each_method_gives_what_momentum_gives() {
    let named = |name: &str| {
        let plain = |name: &str| name.to_lowercase().replace([' ', '-'], "").replace('è', "e");
        let name = if name == "murmurhash3" { "murmur3" } else { name };
        every_method().find(|method| plain(method.name(Language::English)) == plain(name)).expect("a method")
    };
    for case in oxiflipper_golden::open("apps/flip_crypt").cases() {
        let quoted = |key| String::from_utf8(case.quoted(key)).expect("a text");
        let method = named(case.get("method"));
        let way = if case.get("way") == "to" { Way::To } else { Way::From };
        let mut key = case.find("key").map(|_| quoted("key")).unwrap_or_default();
        if method == Method::Affine {
            // Momentum counts from A = 1, and its own lesson and everybody else from A = 0.
            let (a, b) = key.split_once(' ').expect("two numbers");
            let (a, b): (u8, u8) = (a.parse().expect("a number"), b.parse().expect("a number"));
            key = format!("{a} {}", (a + b - 1) % 26);
        }
        let result = give(method, way, &key, &quoted("text"));
        assert_eq!(result, Ok(quoted("result")), "{method:?} {way:?} {}", case.name());
    }
}

#[test]
fn each_method_gives_what_is_published() {
    let sixteen = "\0\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\u{8}\t\n\u{b}\u{c}\r\u{e}\u{f}";
    let fifteen = &sixteen[..15];
    let cases = [
        // The secret of the Wikipedia page of each, which quotes the books.
        (Method::Vigenere, "LEMON", "attackatdawn", "lxfopvefrnhr"),
        (Method::Beaufort, "FORTIFICATION", "DEFENDTHEEASTWALLOFTHECASTLE", "CKMPVCPVWPIWUJOGIUAPVWRIWUUK"),
        (Method::Porta, "FORTIFICATION", "DEFENDTHEEASTWALLOFTHECASTLE", "SYNNJSCVRNRLAHUTUKUCVRYRLANY"),
        (Method::Playfair, "playfair example", "hide the gold in the tree stump", "bmodzbxdnabekudmuixmmouvif"),
        (Method::Affine, "5 8", "AFFINE CIPHER", "IHHWVC SWFRCP"),
        (Method::RailFence, "3", "WEAREDISCOVEREDFLEEATONCE", "WECRLTEERDSOEEFEAOCAIVDEN"),
        (Method::Scytale, "4", "IAMHURTVERYBADLYHELP", "IRYYATBHMVAEHEDLURLP"),
        (Method::Rc4, "Key", "Plaintext", "BBF316E8D940AF0AD3"),
        (Method::Rc4, "Secret", "Attack at dawn", "45A01F645FC35B383552544B9BF5"),
        // RFC 7693, RFC 1319, RFC 1321 and FIPS 180-4.
        (Method::Blake2s, "", "abc", "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"),
        (Method::Md2, "", "abc", "da853b0d3f88d99b30283a69e6ded6bb"),
        (Method::Md5, "", "abc", "900150983cd24fb0d6963f7d28e17f72"),
        (Method::Sha1, "", "abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (Method::Sha224, "", "abc", "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7"),
        (Method::Sha256, "", "abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (
            Method::Sha384,
            "",
            "abc",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
        ),
        (
            Method::Sha512,
            "",
            "abc",
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        // The first test cases of GCM, whose counter begins at 0 too: what each block hides nothing with.
        (
            Method::Aes128,
            &"\0".repeat(16),
            &"\0".repeat(48),
            "66E94BD4EF8A2C3B884CFA59CA342B2E58E2FCCEFA7E3061367F1D57A4E7455A0388DACE60B6A392F328C2B971B2FE78",
        ),
        // The page of MurmurHash, whose number is 2e4ff723.
        (Method::Murmur3, "", "The quick brown fox jumps over the lazy dog", "776992547"),
        // The paper of SipHash, whose number is a129ca6149be45e5, and the pages of FNV and xxHash.
        (Method::SipHash, sixteen, fifteen, "e545be4961ca29a1"),
        (Method::Fnv1a, "", "foobar", "0xbf9cf968"),
        (Method::XxHash64, "", "abc", "44BC2CF5AD770999"),
        // RFC 4648, and the draft of Base58.
        (Method::Base32, "", "foobar", "MZXW6YTBOI======"),
        (Method::Base64, "", "foobar", "Zm9vYmFy"),
        (Method::Base58, "", "Hello World!", "2NEpo7TZRRrLZSi2U"),
    ];
    for (method, key, text, result) in cases {
        assert_eq!(give(method, Way::To, key, text).as_deref(), Ok(result), "{method:?}");
    }
}

#[test]
fn a_lesson_says_what_the_app_gives() {
    let cases = [
        (Method::Affine, "5 8", "HELLO"),
        (Method::Atbash, "", "HELLO"),
        (Method::Baconian, "", "HI"),
        (Method::Beaufort, "KEY", "HELLO"),
        (Method::Caesar, "3", "HELLO"),
        (Method::Playfair, "MONARCHY", "HELLO"),
        (Method::Polybius, "", "HELLO"),
        (Method::Porta, "KEY", "HELLO"),
        (Method::RailFence, "3", "HELLO"),
        (Method::Rot13, "", "HELLO"),
        (Method::Scytale, "3", "HELLO"),
        (Method::Vigenere, "KEY", "HELLO"),
        (Method::Base32, "", "Hello"),
        (Method::Base58, "", "Hello"),
        (Method::Base64, "", "Hello"),
    ];
    for (method, key, text) in cases {
        let result = give(method, Way::To, key, text).expect("a result");
        for language in [Language::English, Language::Portuguese] {
            let name = lesson(Some(method), language);
            let lesson = FlipCrypt::FILES.iter().find(|file| shipped_name(name.as_str()) == Some(file.name));
            let lesson = str::from_utf8(lesson.expect("it comes with the app").bytes).expect("a text");
            assert!(lesson.contains(&result), "{method:?} {language:?} {result}");
        }
    }
}

/// Also where Momentum's app does not: with a rod that the text does not fill, and with letters of more than one byte.
#[test]
fn what_goes_there_comes_back() {
    let letters = "Olá, você! Ação às 7 em São João: não esqueça. ";
    let longest: String = letters.chars().cycle().take(420).collect();
    let texts: Vec<String> = (1..=30).chain([420]).map(|count| longest.chars().take(count).collect()).collect();
    let mut keys = Keys::default();
    keys.set_phrase(Phrase::Word, "Maçã 1");
    keys.set_phrase(Phrase::Secret, "Sixteen letters!");
    let loses = |method| matches!(method, Method::Baconian | Method::Playfair | Method::Polybius);
    for method in every_method().filter(|method| method.group() != Group::Hashes && !loses(*method)) {
        // More steps than any number has, so each of them is there.
        for _ in 0..31 {
            for text in &texts {
                let (there, _) = work(method, Way::To, &keys, text).expect("a secret");
                let back = work(method, Way::From, &keys, &there);
                assert_eq!(back, Ok((text.clone(), Form::Text)), "{method:?} {there}");
            }
            for key in method.keys() {
                if let Key::Number(number) = key {
                    keys.step(*number, false);
                }
            }
        }
    }
}

/// Also the longest that a method makes, because it can be saved, and a file is of no use when it does not open again.
#[test]
fn the_longest_result_can_be_read() {
    let mut keys = Keys::default();
    keys.set_phrase(Phrase::Word, "Word");
    keys.set_phrase(Phrase::Secret, "Sixteen letters!");
    let loses = |method| matches!(method, Method::Playfair | Method::Polybius);
    for method in every_method().filter(|method| method.group() != Group::Hashes && !loses(*method)) {
        // The first one that has no room.
        let fits = |count: &usize| work(method, Way::To, &keys, &"Z".repeat(*count)).is_ok();
        let count = (1..=LONGEST).rev().find(fits).expect("a text that it takes");
        let text = "Z".repeat(count);
        let (there, _) = work(method, Way::To, &keys, &text).expect("a secret");
        assert_eq!(work(method, Way::From, &keys, &there), Ok((text, Form::Text)), "{method:?}");
        if count < LONGEST {
            let more = "Z".repeat(count + 1);
            assert_eq!(work(method, Way::To, &keys, &more), Err(Wrong::TooLong), "{method:?}");
        }
    }
    // Bytes that are no text take two letters each.
    let read = |count| give(Method::Base64, Way::From, "", &"_".repeat(count));
    assert_eq!(read(1704), Ok("F".repeat(2556)));
    assert_eq!(read(1708), Err(Wrong::TooLong));
}

#[test]
fn a_secret_that_others_wrote_is_read() {
    let read = |method, key, text| give(method, Way::From, key, text);
    assert_eq!(read(Method::Rc4, "Key", "bbf316e8 d940af0a\nd3").as_deref(), Ok("Plaintext"));
    assert_eq!(
        read(Method::Playfair, "Playfair example", "BMODZ BXDNA BEKUD MUIXM MOUVI F").as_deref(),
        Ok("hidethegoldinthetrexestump")
    );
    assert_eq!(read(Method::Baconian, "", "aabbb abaaa").as_deref(), Ok("HI"));
    assert_eq!(read(Method::Polybius, "", "23 15 31 31 34").as_deref(), Ok("HELLO"));
    // Without the "=", in small letters, and as it is in an address.
    assert_eq!(read(Method::Base32, "", "mzxw 6ytb oi").as_deref(), Ok("foobar"));
    assert_eq!(read(Method::Base64, "", "Zm9vYg").as_deref(), Ok("foob"));
    assert_eq!(read(Method::Base64, "", "Pz8_Pj4-").as_deref(), Ok("???>>>"));
    // The zeros at the start are ones, and no text.
    assert_eq!(read(Method::Base58, "", "11233QC4").as_deref(), Ok("0000287FB4CD"));
}

#[test]
fn what_cannot_be_read_is_said() {
    let read = |method, key, text| give(method, Way::From, key, text);
    for text in ["ABC", "0x41", "4G"] {
        assert_eq!(read(Method::Rc4, "Key", text), Err(Wrong::Code(Code::Hex)), "{text}");
    }
    for text in ["MZXW6YT1", "MZ=XW6YT", "MZXW6Y"] {
        assert_eq!(read(Method::Base32, "", text), Err(Wrong::Code(Code::Base32)), "{text}");
    }
    assert_eq!(read(Method::Base58, "", "Hello"), Err(Wrong::Code(Code::Base58)));
    for text in ["Zm9v!", "Zm9vY", "Zg==Zg=="] {
        assert_eq!(read(Method::Base64, "", text), Err(Wrong::Code(Code::Base64)), "{text}");
    }
    assert_eq!(read(Method::Base64, "", "===="), Err(Wrong::Nothing));
    assert_eq!(read(Method::Aes128, "Fifteen letters", "41"), Err(Wrong::KeyLength(15)));
    assert_eq!(read(Method::Playfair, "Key", "Hello"), Err(Wrong::Alone(5)));
    assert_eq!(read(Method::Vigenere, "123", "Hello"), Err(Wrong::KeyLetters));
    // Five that are no letter, a digit that the square does not have, and what is left at the end.
    assert_eq!(read(Method::Baconian, "", "BBBBB AACAA AAAAB AB").as_deref(), Ok("??B?"));
    assert_eq!(read(Method::Polybius, "", "11 60 12 1").as_deref(), Ok("A?B?"));
}
