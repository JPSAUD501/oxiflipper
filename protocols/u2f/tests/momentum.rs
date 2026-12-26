// SPDX-License-Identifier: GPL-3.0-only

//! The same programs talk with Momentum's own code (`tools/oracle`) and with ours, with the same files on the card.

mod support;

use oxiflipper_golden::{Case, Golden, folder};
use oxiflipper_pretend::KeyChip;
use oxiflipper_u2f::{File, Hid, LONGEST, Opened, Packet, Received, Reply, Start, Token};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use support::{Files, long, run, short};

const DATE: u32 = 1_700_000_000;
const SITE: [u8; 32] = [0xAA; 32];
const OTHER_SITE: [u8; 32] = [0xBB; 32];
const CHALLENGE: [u8; 32] = [0xCC; 32];

const BEFORE: [(&str, File); 3] =
    [("certificate_key", File::CertificateKey), ("key", File::Key), ("counter", File::Counter)];

/// Where ours says something else on purpose, and what. The rest is the same.
const DIFFERENT: &[(&str, &[&str])] = &[
    // Theirs starts again from 0, and a site that remembers a higher number locks the key out.
    ("a lost counter", &["1: 6985", "1: 9000 signed 1 1700000001"]),
    // Theirs makes a new one in its place, and every registration is gone. Ours does not start without a word of the
    // person.
    ("a damaged key", &[]),
    // Theirs does not start.
    ("no certificate", &["1: 6985", "1: 9000 signed 1 1"]),
    // Theirs asks for a touch before it looks whose key it is.
    ("a key of someone else", &["1: 6A80", "1: 6A80", "1: 6A80", "1: 6A80", "1: 6A80"]),
    // Theirs signs without asking.
    ("a consent that nobody knows", &["1: 6A86"]),
    // Theirs gives the touch to whoever comes first.
    ("a touch for another site", &["1: 6985", "1: 6985", "1: 9000 registered for AA"]),
    ("a touch and then a check", &["1: 6985", "1: 6985", "1: 9000 registered for AA"]),
    // Theirs looks at no length and no class.
    (
        "messages",
        &[
            "1: 9000 version",
            "1: 9000 version",
            "1: 9000 version",
            "1: 6700",
            "1: 6D00",
            "1: 6E00",
            "1: 6700",
            "1: 6700",
        ],
    ),
    // Theirs has one error for everything, or none.
    (
        "packets",
        &[
            "FFFFFFFF: a channel for 0102030405060708",
            "1: a channel for 0102030405060708",
            "FFFFFFFF: error 3",
            "0: error 11",
            "1: echo of 0 bytes, E3",
            "1: echo of 150 bytes, F2",
            "1: winked",
            "1: error 3",
            "1: error 1",
        ],
    ),
    ("packets out of order", &["1: error 4"]),
    // Theirs forgets the first message without a word.
    ("a message in the middle of another", &["2: error 6", "1: echo of 150 bytes, F2"]),
    ("a message that is cut", &["1: error 5"]),
    // Theirs says that it cannot be locked, and then does it by half.
    (
        "a lock",
        &[
            "1: locked",
            "2: error 6",
            "2: error 6",
            "FFFFFFFF: a channel for 0102030405060708",
            "1: 9000 version",
            "FFFFFFFF: a channel for 0102030405060708",
            "FFFFFFFF: a channel for 0102030405060708",
            "1: locked",
            "1: error 2",
            "1: error 3",
        ],
    ),
];

fn talks() -> Golden {
    let path = folder().join("u2f/talks.golden");
    Golden::parse(&std::fs::read_to_string(path).expect("it is recorded"))
}

fn card(case: &Case) -> Files {
    let card = Files::default().with(File::Certificate, &case.hex("certificate"));
    BEFORE
        .iter()
        .filter(|(key, _)| case.find(key).is_some())
        .fold(card, |card, (key, file)| card.with(*file, &case.quoted(key)))
}

/// A message that came out, put together again.
struct Answer {
    channel: u32,
    command: u8,
    data: Vec<u8>,
}

fn join(packets: &[Packet]) -> Vec<Answer> {
    let mut answers: Vec<(Answer, usize)> = Vec::new();
    for packet in packets {
        if packet[4] & 0x80 != 0 {
            let [channel, command, length] = [&packet[..4], &packet[4..5], &packet[5..7]]
                .map(|bytes| bytes.iter().fold(0, |number, byte| number << 8 | u32::from(*byte)));
            let answer = Answer { channel, command: command as u8, data: packet[7..].to_vec() };
            answers.push((answer, length as usize));
        } else {
            let (answer, _) = answers.last_mut().expect("it follows another");
            answer.data.extend_from_slice(&packet[5..]);
        }
    }
    let whole = |(mut answer, length): (Answer, usize)| {
        answer.data.truncate(length);
        answer
    };
    answers.into_iter().map(whole).collect()
}

/// What an answer means, with every signature in it checked. `public` is the key that the site knows.
fn say(answer: &Answer, public: &VerifyingKey) -> String {
    let Answer { channel, command, data } = answer;
    let what = match command {
        0x81 => format!("echo of {} bytes, {:02X}", data.len(), Sha256::digest(data)[0]),
        0x83 => {
            let (data, status) = data.split_last_chunk::<2>().expect("there is a status");
            let meaning = match data {
                [] => String::new(),
                b"U2F_V2" => " version".into(),
                [5, ..] => {
                    format!(" registered for {:02X}", check_registration(data).1[0])
                }
                [flags, c0, c1, c2, c3, signature @ ..] => {
                    let signed = [&SITE[..], &data[..5], &CHALLENGE].concat();
                    assert!(is_right(public, &signed, signature));
                    format!(" signed {flags} {}", u32::from_be_bytes([*c0, *c1, *c2, *c3]))
                }
                _ => format!(" {data:02X?}"),
            };
            format!("{:04X}{meaning}", u16::from_be_bytes(*status))
        }
        0x84 => "locked".into(),
        0x86 => format!("a channel for {}", short(&data[..8])),
        0x88 => "winked".into(),
        0xBF => format!("error {}", data[0]),
        _ => format!("{command:02X} {data:02X?}"),
    };
    format!("{channel:X}: {what}")
}

/// The new key, and the site that it is for.
fn check_registration(data: &[u8]) -> (VerifyingKey, [u8; 32]) {
    let (public, rest) = data[1..].split_at(65);
    let (handle, rest) = rest[1..].split_at(64);
    let length = 4 + usize::from(u16::from_be_bytes([rest[2], rest[3]]));
    let (certificate, signature) = rest.split_at(length);
    let kind = b"\x03\x01\x07\x03\x42\x00";
    let at = certificate.windows(kind.len()).position(|bytes| bytes == kind).expect("it has a key") + kind.len();
    let signer = VerifyingKey::from_sec1_bytes(&certificate[at..at + 65]).expect("a key");
    let is_for =
        |site: &[u8; 32]| is_right(&signer, &[&[0], &site[..], &CHALLENGE, handle, public].concat(), signature);
    let site = [SITE, OTHER_SITE].into_iter().find(is_for).expect("the signature is right for a site");
    (VerifyingKey::from_sec1_bytes(public).expect("a key"), site)
}

fn is_right(public: &VerifyingKey, signed: &[u8], signature: &[u8]) -> bool {
    let signature = Signature::from_der(signature).expect("it is a signature");
    public.verify_prehash(&Sha256::digest(signed), &signature).is_ok()
}

/// What ours answers to each packet of the talk.
fn replay(case: &Case, card: &mut Files) -> Vec<Packet> {
    let mut chip = KeyChip { random: 100, ..KeyChip::default() };
    let opened = run(Token::open(card, &mut chip, Start::AsItIs, DATE, &mut [0; LONGEST]));
    let Ok(Opened { mut token, .. }) = opened else { return Vec::new() };
    let mut hid = Hid::new(0x0101_0101);
    let mut out = Vec::new();
    for (key, value) in case.fields() {
        let (at, packet) = value.split_once(' ').unwrap_or((value, ""));
        match key {
            "in" => {
                let now = at.parse().expect("a time");
                out.extend(hid.tick(now));
                match hid.receive(&long(packet), now) {
                    Received::Nothing => {}
                    Received::Answer(packets) | Received::Wink(packets) => out.extend(packets),
                    Received::Message(message) => {
                        let answer = run(token.answer(card, &mut chip, message.room, message.length, now));
                        out.extend(message.answer(answer.length));
                    }
                }
            }
            "agrees" => {
                let now = at.parse().expect("a time");
                // Some of these touches come when nobody asks.
                if let Some(question) = token.question(now) {
                    token.reply(question, Reply::Agree, now);
                }
            }
            _ => {}
        }
    }
    out
}

/// The files of a first start with a certificate, after a registration and two signatures, and the answer to the
/// registration.
fn ours() -> (Files, Vec<u8>) {
    let talks = talks();
    let case = &talks.cases()[0];
    let mut card = card(case);
    let mut chip = KeyChip::default();
    let opened = run(Token::open(&mut card, &mut chip, Start::AsItIs, DATE, &mut [0; LONGEST]));
    let mut token = opened.expect("the files are good").token;
    let mut agreed = |command, data: &[&[u8]]| {
        let data = data.concat();
        let message = [&[0, command, 3, 0, 0, 0, data.len() as u8], &data[..]].concat();
        let mut room = [0; LONGEST];
        let mut ask = |token: &mut Token| {
            room[..message.len()].copy_from_slice(&message);
            let answer = run(token.answer(&mut card, &mut chip, &mut room, message.len(), 0));
            room[..answer.length].to_vec()
        };
        ask(&mut token);
        token.reply(token.question(0).expect("someone asks"), Reply::Agree, 0);
        ask(&mut token)
    };
    let registration = agreed(1, &[&CHALLENGE, &SITE]);
    for _ in 0..2 {
        agreed(2, &[&CHALLENGE, &SITE, &registration[66..131]]);
    }
    (card, registration)
}

/// The message of a program without its status.
fn done(answer: &[u8]) -> &[u8] {
    answer.strip_suffix(&[0x90, 0]).expect("it is done")
}

/// Each talk starts with files that the other one made and saved, so a key goes from one firmware to the other and back.
#[test]
fn a_key_works_in_both_firmwares() {
    let talks = talks();
    let first: Vec<Packet> = talks.cases()[0].all("out").map(long).collect();
    let (of_theirs, _) = check_registration(done(&join(&first).last().expect("it is registered").data));
    let (files, registration) = ours();
    let (of_ours, _) = check_registration(done(&registration));

    for case in talks.cases() {
        let name = case.name();
        let is_ours = name == "files that Oxiflipper made";
        if is_ours {
            assert_eq!(card(case).files, files.files, "put these in tools/oracle/recorder/src/u2f/ours");
        }
        let public = if is_ours { of_ours } else { of_theirs };
        let meaning =
            |packets: &[Packet]| -> Vec<String> { join(packets).iter().map(|answer| say(answer, &public)).collect() };
        let theirs = meaning(&case.all("out").map(long).collect::<Vec<_>>());
        let ours = meaning(&replay(case, &mut card(case)));
        match DIFFERENT.iter().find(|(other, _)| *other == name) {
            Some((_, expected)) => {
                assert_eq!(ours, *expected, "{name}");
                assert_ne!(ours, theirs, "{name} is the same now");
            }
            None => assert_eq!(ours, theirs, "{name}"),
        }
    }
}
