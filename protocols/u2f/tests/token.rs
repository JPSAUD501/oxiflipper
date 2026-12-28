// SPDX-License-Identifier: GPL-3.0-only

//! What a key answers, whatever program asks and whenever the power goes.

mod support;

use oxiflipper_pretend::KeyChip;
use oxiflipper_u2f::{
    Certificate, CertificateFault, ChipFault, File, Known, LONGEST, News, Opened, PATIENCE, Purpose, Question, Reply,
    Site, Slot, Start, Token, Trouble, about,
};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use p256::ecdsa::{Signature, VerifyingKey};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use support::{Files, Gone, run};

fn web(domain: &str) -> Site {
    Site::Web(Known::new(domain).expect("a site in the list"))
}

/// 14 November 2023.
const DATE: u32 = 1_700_000_000;

const CHALLENGE: [u8; 32] = [7; 32];

// The examples of "FIDO U2F Raw Message Formats v1.2", chapter 8.
const EXAMPLE_CERTIFICATE: &str = "\
    3082013c3081e4a003020102020a47901280001155957352300a06082a8648ce3d0403023017311530130603550403130c476e7562627920\
    50696c6f74301e170d3132303831343138323933325a170d3133303831343138323933325a3031312f302d0603550403132650696c6f7447\
    6e756262792d302e342e312d34373930313238303030313135353935373335323059301306072a8648ce3d020106082a8648ce3d03010703\
    4200048d617e65c9508e64bcc5673ac82a6799da3c1446682c258c463fffdf58dfd2fa3e6c378b53d795c4a4dffb4199edd7862f23abaf02\
    03b4b8911ba0569994e101300a06082a8648ce3d0403020347003044022060cdb6061e9c22262d1aac1d96d8c70829b2366531dda268832c\
    b836bcd30dfa0220631b1459f09e6330055722c8d89b7f48883b9089b88d60d1d9795902b30410df";
const EXAMPLE_KEY: &str = "f3fccc0d00d8031954f90864d43c247f4bf5f0665c6b50cc17749a27d1cf7664";
const EXAMPLE_REGISTRATION: &str = "\
    0504b174bc49c7ca254b70d2e5c207cee9cf174820ebd77ea3c65508c26da51b657c1cc6b952f8621697936482da0a6d3d3826a59095daf6\
    cd7c03e2e60385d2f6d9402a552dfdb7477ed65fd84133f86196010b2215b57da75d315b7b9e8fe2e3925a6019551bab61d16591659cbaf0\
    0b4950f7abfe6660e2e006f76868b772d70c253082013c3081e4a003020102020a47901280001155957352300a06082a8648ce3d04030230\
    17311530130603550403130c476e756262792050696c6f74301e170d3132303831343138323933325a170d3133303831343138323933325a\
    3031312f302d0603550403132650696c6f74476e756262792d302e342e312d34373930313238303030313135353935373335323059301306\
    072a8648ce3d020106082a8648ce3d030107034200048d617e65c9508e64bcc5673ac82a6799da3c1446682c258c463fffdf58dfd2fa3e6c\
    378b53d795c4a4dffb4199edd7862f23abaf0203b4b8911ba0569994e101300a06082a8648ce3d0403020347003044022060cdb6061e9c22\
    262d1aac1d96d8c70829b2366531dda268832cb836bcd30dfa0220631b1459f09e6330055722c8d89b7f48883b9089b88d60d1d9795902b3\
    0410df304502201471899bcc3987e62e8202c9b39c33c19033f7340352dba80fcab017db9230e402210082677d673d891933ade6f617e5db\
    de2e247e70423fd5ad7804a6d3d3961ef871";
const EXAMPLE_CHALLENGE: &str = "4142d21c00d94ffb9d504ada8f99b721f4b191ae4e37ca0140f696b6983cfacb";
const EXAMPLE_LOGIN: &str = "\
    0100000001304402204b5f0cd17534cedd8c34ee09570ef542a353df4436030ce43d406de870b847780220267bb998fac9b7266eb60e7cb0\
    b5eabdfd5ba9614f53c7b22272ec10047a923f";
const EXAMPLE_LOGIN_PUBLIC: &str = "\
    04d368f1b665bade3c33a20f1e429c7750d5033660c019119d29aa4ba7abc04aa7c80a46bbe11ca8cb5674d74f31f8a903f6bad105fb6ab7\
    4aefef4db8b0025e1d";
const EXAMPLE_LOGIN_CHALLENGE: &str = "ccd6ee2e47baef244d49a222db496bad0ef5b6f93aa7cc4d30c4821b3b9dbc57";

const DONE: [u8; 2] = [0x90, 0x00];
const NOBODY_AGREED: [u8; 2] = [0x69, 0x85];
const REFUSED: [u8; 2] = [0x69, 0x86];
const WRONG_KEY: [u8; 2] = [0x6A, 0x80];
const TROUBLE: [u8; 2] = [0x6F, 0x00];

struct Device {
    card: Files,
    chip: KeyChip,
    token: Token,
    now: u64,
}

/// What a site keeps of a key.
struct Registered {
    public: VerifyingKey,
    handle: Vec<u8>,
}

fn open(card: &mut Files, chip: &mut KeyChip, start: Start) -> Result<Opened, Trouble<Gone>> {
    run(Token::open(card, chip, start, DATE, &mut [0; LONGEST]))
}

fn hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2).map(|pair| str::from_utf8(pair).expect("it is hex"));
    digits.map(|pair| u8::from_str_radix(pair, 16).expect("it is hex")).collect()
}

fn site(name: &str) -> [u8; 32] {
    Sha256::digest(name).into()
}

fn apdu(command: u8, consent: u8, data: &[u8]) -> Vec<u8> {
    [&[0, command, consent, 0, 0, 0, data.len() as u8], data, &[0, 0]].concat()
}

fn sign_in(consent: u8, name: &str, handle: &[u8]) -> Vec<u8> {
    apdu(2, consent, &[&CHALLENGE[..], &site(name), &[handle.len() as u8], handle].concat())
}

impl Device {
    fn new() -> Self {
        Self::with(Files::default())
    }

    fn with(mut card: Files) -> Self {
        let mut chip = KeyChip::default();
        let token = open(&mut card, &mut chip, Start::AsItIs).expect("the files are good").token;
        Self { card, chip, token, now: 0 }
    }

    /// The answer without its status, the status, and what happened.
    fn ask(&mut self, message: &[u8]) -> (Vec<u8>, [u8; 2], Option<News<Gone>>) {
        let mut room = vec![0; LONGEST];
        room[..message.len()].copy_from_slice(message);
        let Self { card, chip, token, now } = self;
        let answer = run(token.answer(card, chip, &mut room, message.len(), *now));
        let (data, status) = room[..answer.length].split_last_chunk().expect("there is a status");
        (data.to_vec(), *status, answer.news)
    }

    fn status(&mut self, message: &[u8]) -> [u8; 2] {
        self.ask(message).1
    }

    fn question(&self) -> Option<Question> {
        self.token.question(self.now)
    }

    fn reply(&mut self, reply: Reply) {
        let question = self.question().expect("someone asks");
        self.token.reply(question, reply, self.now);
    }

    /// As a program does it: it asks until the person agrees.
    fn agreed(&mut self, message: &[u8]) -> Vec<u8> {
        assert_eq!(self.status(message), NOBODY_AGREED);
        self.reply(Reply::Agree);
        let (data, status, _) = self.ask(message);
        assert_eq!(status, DONE);
        data
    }

    fn register(&mut self, name: &str) -> Registered {
        let data = self.agreed(&apdu(1, 3, &[CHALLENGE, site(name)].concat()));
        check_registration(name, &CHALLENGE, &data).0
    }

    /// The counter that the site sees.
    fn sign_in(&mut self, name: &str, key: &Registered) -> u32 {
        let data = self.agreed(&sign_in(3, name, &key.handle));
        check_login(name, &CHALLENGE, key, &data)
    }
}

/// Checks a registration as a site does, and gives the certificate too.
fn check_registration(name: &str, challenge: &[u8; 32], data: &[u8]) -> (Registered, Vec<u8>) {
    assert_eq!(data[0], 5);
    let (public, rest) = data[1..].split_at(65);
    let (handle, rest) = rest[1..].split_at(rest[0].into());
    let length = 4 + usize::from(u16::from_be_bytes([rest[2], rest[3]]));
    let (certificate, signature) = rest.split_at(length);
    // The key of a certificate is the only one in it that is not compressed.
    let kind = b"\x03\x01\x07\x03\x42\x00";
    let at = certificate.windows(kind.len()).position(|bytes| bytes == kind).expect("it has a key") + kind.len();
    let signed = [&[0], &site(name)[..], challenge, handle, public].concat();
    verify(&certificate[at..at + 65], &signed, signature);
    let registered =
        Registered { public: VerifyingKey::from_sec1_bytes(public).expect("a key"), handle: handle.into() };
    (registered, certificate.into())
}

fn check_login(name: &str, challenge: &[u8; 32], key: &Registered, data: &[u8]) -> u32 {
    let (said, signature) = data.split_at(5);
    let signed = [&site(name)[..], said, challenge].concat();
    verify(key.public.to_sec1_point(false).as_bytes(), &signed, signature);
    u32::from_be_bytes(said[1..].try_into().expect("four bytes"))
}

fn verify(public: &[u8], signed: &[u8], signature: &[u8]) {
    let key = VerifyingKey::from_sec1_bytes(public).expect("it is a key");
    let signature = Signature::from_der(signature).expect("it is a signature");
    key.verify_prehash(&Sha256::digest(signed), &signature).expect("the signature is right");
}

/// All tests here lean on these two checks, so they have to take what the specification takes.
#[test]
fn a_site_checks_what_the_specification_says() {
    let challenge = |text| hex(text).try_into().expect("32 bytes");
    let data = hex(EXAMPLE_REGISTRATION);
    let (_, certificate) = check_registration("http://example.com", &challenge(EXAMPLE_CHALLENGE), &data);
    assert_eq!(certificate, hex(EXAMPLE_CERTIFICATE));
    let public = VerifyingKey::from_sec1_bytes(&hex(EXAMPLE_LOGIN_PUBLIC)).expect("a key");
    let key = Registered { public, handle: Vec::new() };
    let address = "https://gstatic.com/securitykey/a/example.com";
    assert_eq!(check_login(address, &challenge(EXAMPLE_LOGIN_CHALLENGE), &key, &hex(EXAMPLE_LOGIN)), 1);
}

#[test]
fn a_person_agrees_to_one_request_and_no_other() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let [login, check] = [3, 7].map(|consent| sign_in(consent, "github.com", &key.handle));
    let other = apdu(1, 3, &[CHALLENGE, site("ssh:")].concat());

    assert_eq!(device.status(&check), NOBODY_AGREED);
    assert_eq!(device.question(), None, "whoever only checks shows nothing");
    assert_eq!(device.status(&login), NOBODY_AGREED);
    let question = Question { purpose: Purpose::SignIn, site: web("github.com") };
    assert_eq!(device.question(), Some(question));
    assert_eq!(device.status(&other), NOBODY_AGREED);
    assert_eq!(device.question(), Some(question), "the second program waits for the first");

    device.reply(Reply::Agree);
    assert_eq!(device.question(), None);
    assert_eq!(device.status(&other), NOBODY_AGREED);
    assert_eq!(device.status(&check), NOBODY_AGREED);
    let (_, status, news) = device.ask(&login);
    assert_eq!((status, news), (DONE, Some(News::Done(question))));
    assert_eq!(device.status(&login), NOBODY_AGREED, "one touch, one signature");
}

#[test]
fn a_question_goes_when_nobody_asks_any_more() {
    let mut device = Device::new();
    let request = apdu(1, 3, &[CHALLENGE, site("ssh:")].concat());
    for _ in 0..5 {
        assert_eq!(device.status(&request), NOBODY_AGREED);
        assert_eq!(device.token.question_ends(device.now), Some(device.now + PATIENCE));
        device.now += PATIENCE - 1;
        assert_eq!(device.question(), Some(Question { purpose: Purpose::Register, site: Site::Ssh }));
    }
    let seen = device.question().expect("it is still there");
    device.now += 1;
    assert_eq!(device.question(), None);
    device.token.reply(seen, Reply::Agree, device.now);
    assert_eq!(device.status(&request), NOBODY_AGREED, "a touch that comes too late does nothing");

    device.now += PATIENCE;
    let other = apdu(1, 3, &[CHALLENGE, site("github.com")].concat());
    device.status(&other);
    device.token.reply(seen, Reply::Agree, device.now);
    assert_eq!(device.status(&other), NOBODY_AGREED, "nor does it count for the site that asks next");
}

#[test]
fn whoever_is_refused_does_not_ask_again() {
    let mut device = Device::new();
    let [first, second] = ["github.com", "google.com"].map(|name| apdu(1, 3, &[CHALLENGE, site(name)].concat()));
    device.status(&first);
    device.reply(Reply::Refuse);
    for _ in 0..3 {
        assert_eq!(device.status(&first), REFUSED);
        assert_eq!(device.question(), None);
        device.now += 250;
    }
    device.status(&second);
    assert_eq!(device.question().map(|question| question.site), Some(web("google.com")));
}

#[test]
fn a_key_is_only_for_its_own_site_and_its_own_device() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let mut other = Device::new();
    other.chip.random = 99;
    other.token = open(&mut other.card, &mut other.chip, Start::NewKey).expect("there is a chip").token;

    let mut changed = key.handle.clone();
    changed[40] ^= 1;
    for consent in [3, 7, 8] {
        assert_eq!(device.status(&sign_in(consent, "github.com.evil.org", &key.handle)), WRONG_KEY);
        assert_eq!(device.status(&sign_in(consent, "github.com", &changed)), WRONG_KEY);
        assert_eq!(device.status(&sign_in(consent, "github.com", &key.handle[..63])), WRONG_KEY);
        assert_eq!(other.status(&sign_in(consent, "github.com", &key.handle)), WRONG_KEY);
        assert_eq!(device.question(), None);
    }
}

#[test]
fn a_program_that_does_not_ask_gets_a_signature_that_says_so() {
    let mut device = Device::new();
    let key = device.register("ssh:");
    let (data, status, news) = device.ask(&sign_in(8, "ssh:", &key.handle));
    assert_eq!((status, news), (DONE, Some(News::SignedAlone(Site::Ssh))));
    assert_eq!(data[0], 0);
    assert_eq!(check_login("ssh:", &CHALLENGE, &key, &data), 1);
    assert_eq!(device.sign_in("ssh:", &key), 2);
}

/// Each is what a program sends when it only wants a touch: Chromium, python-fido2, libfido2 and Firefox.
#[test]
fn a_request_that_is_made_up_only_asks_for_a_touch() {
    let requests = [
        ([b'B'; 32], [b'A'; 32]),
        ([0; 32], [0; 32]),
        (site(""), site("localhost")),
        ([0xFF; 32], [0xFF; 32]),
        (CHALLENGE, site("make.me.blink")),
        ([b'B'; 32], site("github.com")),
    ];
    for (challenge, application) in requests {
        let mut device = Device::new();
        device.status(&apdu(1, 3, &[challenge, application].concat()));
        assert_eq!(device.question().map(|question| question.purpose), Some(Purpose::OnlyTouch));
    }
}

#[test]
fn a_key_goes_on_after_the_device_was_off() {
    let mut device = Device::new();
    let key = device.register("github.com");
    assert_eq!([(); 3].map(|()| device.sign_in("github.com", &key)), [1, 2, 3]);
    let mut device = Device::with(device.card);
    assert_eq!(device.sign_in("github.com", &key), 4);
}

/// The power goes at each write there is, from the first start on. Whatever left the device by then, a later signature
/// counts more.
#[test]
fn the_counter_never_goes_back_when_the_power_goes() {
    let mut whole = Device::new();
    let key = whole.register("github.com");
    let login = sign_in(3, "github.com", &key.handle);
    for writes in 0..6 {
        let mut card = Files { writes_left: Some(writes), ..whole.card.clone() };
        let mut chip = whole.chip.clone();
        let mut seen = 0;
        if let Ok(Opened { token, .. }) = open(&mut card, &mut chip, Start::AsItIs) {
            let mut device = Device { card, chip, token, now: 0 };
            for _ in 0..9 {
                device.status(&login);
                device.reply(Reply::Agree);
                let (data, status, news) = device.ask(&login);
                if status != DONE {
                    assert_eq!((status, news), (TROUBLE, Some(News::Trouble(Trouble::Card(Gone)))));
                    break;
                }
                seen = check_login("github.com", &CHALLENGE, &key, &data);
            }
            card = device.card;
        }
        let mut after = Device::with(Files { writes_left: None, ..card });
        assert!(after.sign_in("github.com", &key) > seen, "the power went after {writes} writes");
    }
}

/// The same for a card that fails and then works again, with no restart between.
#[test]
fn a_counter_that_was_not_saved_is_not_used_again() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let login = sign_in(3, "github.com", &key.handle);
    device.status(&login);
    device.reply(Reply::Agree);
    // It is written, and the card does not say so.
    device.card.writes_left = Some(1);
    assert_eq!(device.status(&login), TROUBLE);
    device.card.writes_left = None;
    assert_eq!(device.sign_in("github.com", &key), 2);
}

#[test]
fn a_lost_counter_goes_on_from_the_date() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let cut = device.card.text(File::Counter)[..60].to_owned();
    for lost in [None, Some(""), Some(cut.as_str())] {
        let mut card = device.card.clone();
        match lost {
            Some(text) => card = card.with(File::Counter, text.as_bytes()),
            None => _ = card.files.remove(File::Counter.path()),
        }
        assert_eq!(Device::with(card).sign_in("github.com", &key), DATE + 1, "{lost:?}");
    }
}

/// Upstream makes a new key here, and all that the person registered is gone.
#[test]
fn a_key_that_cannot_be_read_is_never_replaced_by_itself() {
    let device = Device::new();
    let good = device.card;
    let text = good.text(File::Key).to_owned();
    for bad in ["", &text[..100], &text.replace("Version: 1", "Version: 2"), &text.replace("Data: ", "Data: X")] {
        let mut card = good.clone().with(File::Key, bad.as_bytes());
        let opened = open(&mut card, &mut KeyChip::default(), Start::AsItIs);
        assert!(matches!(opened, Err(Trouble::File(File::Key, _))), "{bad}");
        assert_eq!(card.text(File::Key), bad);
        assert!(open(&mut card, &mut KeyChip::default(), Start::NewKey).is_ok_and(|opened| opened.is_new));
    }
    // A counter of a version to come may still be needed by who wrote it.
    let newer = good.text(File::Counter).replace("Version: 2", "Version: 3");
    let mut card = good.clone().with(File::Counter, newer.as_bytes());
    let opened = open(&mut card, &mut KeyChip::default(), Start::AsItIs);
    assert!(matches!(opened, Err(Trouble::File(File::Counter, _))));
}

#[test]
fn the_files_of_another_device_stay_as_they_are() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let mut card = device.card.clone();
    let mut other = KeyChip { own: Some([0x33; 32]), ..KeyChip::default() };
    assert!(matches!(open(&mut card, &mut other, Start::AsItIs), Err(Trouble::OtherDevice)));
    assert_eq!(card.files, device.card.files);

    let mut empty = KeyChip { own: None, ..KeyChip::default() };
    let opened = open(&mut card, &mut empty, Start::AsItIs);
    assert!(matches!(opened, Err(Trouble::Chip(ChipFault::NoKey(Slot::Own)))));

    // Only the counter is damaged, and the person keeps the key.
    let foreign = open(&mut Files::default(), &mut other, Start::AsItIs).is_ok();
    assert!(foreign);
    let mut theirs = Files::default();
    assert!(open(&mut theirs, &mut other, Start::AsItIs).is_ok());
    let mut card = card.with(File::Counter, theirs.text(File::Counter).as_bytes());
    let mut chip = KeyChip::default();
    assert!(matches!(open(&mut card, &mut chip, Start::AsItIs), Err(Trouble::OtherDevice)));
    let token = open(&mut card, &mut chip, Start::NewCounter).expect("the key is good").token;
    assert_eq!(Device { card, chip, token, now: 0 }.sign_in("github.com", &key), DATE + 1);
}

#[test]
fn with_another_card_in_nothing_is_signed_and_nothing_is_written() {
    let mut device = Device::new();
    let key = device.register("github.com");
    let home = device.card.clone();
    let mut other = Files::default();
    let mut chip = KeyChip { random: 77, ..KeyChip::default() };
    assert!(open(&mut other, &mut chip, Start::AsItIs).is_ok());

    for card in [other, Files::default()] {
        for request in [sign_in(3, "github.com", &key.handle), apdu(1, 3, &[CHALLENGE, site("ssh:")].concat())] {
            device.card = card.clone();
            device.now += PATIENCE;
            device.status(&request);
            device.reply(Reply::Agree);
            let (_, status, news) = device.ask(&request);
            assert_eq!((status, news), (TROUBLE, Some(News::Trouble(Trouble::OtherCard))));
            assert_eq!(device.card.files, card.files);
        }
    }
    device.card = home;
    device.now += PATIENCE;
    assert_eq!(device.sign_in("github.com", &key), 1);
}

/// The example of the specification as a person would put it on the card, with its key as it is.
fn example_certificate() -> (Vec<u8>, String) {
    let digits: Vec<_> = EXAMPLE_KEY.as_bytes().chunks(2).map(|pair| str::from_utf8(pair).expect("hex")).collect();
    let digits = digits.join(" ").to_uppercase();
    let text = format!("Filetype: Flipper U2F Certificate Key File\nVersion: 1\nType: 2\nData: {digits}\n");
    (hex(EXAMPLE_CERTIFICATE), text)
}

#[test]
fn a_certificate_on_the_card_goes_with_each_new_key() {
    let (certificate, key_file) = example_certificate();
    let about = about(&certificate).expect("it says who it is of");
    assert_eq!((about.name, about.until), ("PilotGnubby-0.4.1-47901280001155957352", (2013, 8, 14)));
    let mut card =
        Files::default().with(File::Certificate, &certificate).with(File::CertificateKey, key_file.as_bytes());
    let mut chip = KeyChip::default();
    let opened = open(&mut card, &mut chip, Start::AsItIs).expect("the files are good");
    assert_eq!(opened.certificate, Certificate::Card);
    assert!(card.text(File::CertificateKey).contains("Type: 1\n"), "the key does not stay readable");
    assert!(!card.text(File::CertificateKey).contains(&key_file[80..100]));

    let mut device = Device::with(card);
    let data = device.agreed(&apdu(1, 3, &[CHALLENGE, site("github.com")].concat()));
    assert_eq!(check_registration("github.com", &CHALLENGE, &data).1, certificate);
}

#[test]
fn a_certificate_that_cannot_be_used_is_said_and_the_key_works_without_it() {
    let (certificate, key_file) = example_certificate();
    let other = key_file.replace("Data: ", "Data: 01 ");
    let sealed = "Filetype: Flipper U2F Certificate Key File\nVersion: 1\nType: 0\nIV:".to_owned()
        + &" 00".repeat(16)
        + "\nData:"
        + &" 00".repeat(48);
    let cases = [
        (&certificate[1..], Some(&key_file), CertificateFault::NotCertificate),
        (&certificate[..200], Some(&key_file), CertificateFault::NotCertificate),
        (&certificate, None, CertificateFault::NoKeyFile),
        (&certificate, Some(&other), CertificateFault::OtherKey),
        (&certificate, Some(&sealed), CertificateFault::Chip(ChipFault::NoKey(Slot::Factory))),
    ];
    for (certificate, key_file, fault) in cases {
        let mut card = Files::default().with(File::Certificate, certificate);
        if let Some(text) = key_file {
            card = card.with(File::CertificateKey, text.as_bytes());
        }
        let mut chip = KeyChip { factory: None, ..KeyChip::default() };
        let opened = open(&mut card, &mut chip, Start::AsItIs).expect("the key itself is good");
        assert_eq!(opened.certificate, Certificate::Broken(fault));
        let mut device = Device { card, chip, token: opened.token, now: 0 };
        let key = device.register("github.com");
        assert_eq!(device.sign_in("github.com", &key), 1);
    }
}

proptest! {
    /// Any program on the computer can send anything.
    #[test]
    fn whatever_is_sent_gets_an_answer(
        head in prop::array::uniform4(prop_oneof![Just(0u8), 0u8..9, any::<u8>()]),
        rest in prop::collection::vec(any::<u8>(), 0..200),
        cut in 0usize..204,
    ) {
        let mut device = Device::new();
        let message = [&head[..], &rest].concat();
        let (data, status, news) = device.ask(&message[..cut.min(message.len())]);
        prop_assert!(data.is_empty() || (status == DONE && data == b"U2F_V2"));
        prop_assert_eq!(news, None);
    }
}
