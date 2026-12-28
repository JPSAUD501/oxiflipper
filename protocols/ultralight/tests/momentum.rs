// SPDX-License-Identifier: GPL-3.0-only

//! Our tag in the conversations that Momentum's had, frame by frame, and our reader where Momentum's was.

use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as _, Checksum, Frame, Protocol, Reply, Technology, a};
use oxiflipper_ultralight::des::Tdes;
use oxiflipper_ultralight::{Card, Emulated, Loading, Login, Reading, Secret, Writing, password};

const RANDOM: u64 = 0x0102_0304_0506_0708;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

fn frame(text: &str) -> Frame {
    let mut frame = Frame::new();
    match text.split_once('/') {
        Some((byte, bits)) => frame.push_bits(hex(byte)[0], bits.parse().expect("a number of bits")),
        None => frame.extend(&hex(text)),
    }
    frame
}

fn written(frame: &Frame) -> String {
    let bytes: String = frame.bytes().iter().map(|byte| format!("{byte:02X}")).collect();
    if frame.is_whole() { bytes } else { format!("{bytes}/{}", frame.bits()) }
}

fn text(card: &Card) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    let mut piece = [0; 256];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn card(file: &str) -> Card {
    let mut card = Card::new();
    load(file.as_bytes(), Protocol::Ultralight, &mut Loading::new(&mut card)).expect("Momentum opens it");
    card
}

/// The file of the tag that a case is about, with the lines of this field instead of its own.
fn file(tags: &Golden, case: &Case, fields: &[&str]) -> String {
    let tag = tags.cases().iter().find(|tag| tag.name() == case.get("tag")).expect("it is in the list");
    let mut file = String::from_utf8(tag.quoted("file")).expect("a file is text");
    for line in fields.iter().flat_map(|field| case.all(field)) {
        let (key, _) = line.split_once(": ").expect("a line of a file");
        let start = file.find(&format!("\n{key}: ")).expect("the file has it") + 1;
        let end = start + file[start..].find('\n').expect("it ends");
        file.replace_range(start..end, line);
    }
    file
}

/// An Ultralight C hides a random number in its first answer, and a reader shows that it found it. Ours has another one than
/// Momentum's, so what Momentum's reader says to the one is taken apart here, and put together again for the other.
struct Riddle {
    theirs: [u8; 8],
    ours: [u8; 8],
}

impl Riddle {
    fn of(ours: &str, theirs: &str) -> Option<Self> {
        let number = |answer: &str| hex(answer.strip_prefix("AF")?).first_chunk().copied();
        Some(Self { theirs: number(theirs)?, ours: number(ours)? })
    }

    /// The proof for ours, and the number that the reader made up. None is when it does not have the key of the card.
    fn turn(&self, proof: &str, key: &[u8; 16]) -> Option<(String, [u8; 8])> {
        let tdes = Tdes::new(key);
        let open = |riddle: [u8; 8]| {
            let mut number = [riddle];
            tdes.decrypt(&mut [0; 8], &mut number);
            number[0].rotate_left(1);
            number[0]
        };
        let proof = hex(proof.strip_prefix("AF")?);
        let mut blocks: [[u8; 8]; 2] = proof[..16].as_chunks().0.try_into().ok()?;
        tdes.decrypt(&mut { self.theirs }, &mut blocks);
        let [random, number] = blocks;
        if number != open(self.theirs) {
            return None;
        }
        let mut blocks = [random, open(self.ours)];
        tdes.encrypt(&mut { self.ours }, &mut blocks);
        let mut turned = Frame::new();
        turned.push(0xAF);
        turned.extend(blocks.as_flattened());
        turned.push_checksum(Checksum::A);
        Some((written(&turned), random))
    }

    /// The number that a card gives back, to show that it has the key too.
    fn given_back(answer: &str, proof: &str, key: &[u8; 16]) -> Option<[u8; 8]> {
        let mut before = hex(proof)[9..17].try_into().ok()?;
        let mut number = [*hex(answer.strip_prefix("00")?).first_chunk()?];
        Tdes::new(key).decrypt(&mut before, &mut number);
        number[0].rotate_right(1);
        Some(number[0])
    }
}

/// Puts our tag where Momentum's was, and gives back what is on it then. A question that has another answer is in `other`.
fn replay(case: &Case, mut card: Card, other: &mut Vec<String>) -> Card {
    let key = card.key();
    let mut chip = a::Chip::new(card.identity, Emulated::new(&mut card, RANDOM));
    let hears = |chip: &mut a::Chip<_>, question: &str| match chip.heard(&frame(question)) {
        Reply::Send { frame, .. } => written(frame),
        _ => "-".to_owned(),
    };
    let mut riddle: Option<Riddle> = None;
    let mut fields = case.fields().peekable();
    while let Some((what, value)) = fields.next() {
        match (what, value) {
            ("then", "wake") => chip.chosen(),
            ("then", "off") => chip.field_lost(),
            ("reader", question) => {
                let _ = fields.next_if(|(what, _)| *what == "password");
                let theirs = fields.next_if(|(what, _)| *what == "card").map_or("-", |(_, answer)| answer);
                let turned = riddle.take().zip(key).and_then(|(riddle, key)| Some((riddle.turn(question, &key)?, key)));
                if let Some(((proof, random), key)) = turned {
                    let ours = hears(&mut chip, &proof);
                    assert_eq!(Riddle::given_back(theirs, question, &key), Some(random), "{}", case.name());
                    assert_eq!(Riddle::given_back(&ours, &proof, &key), Some(random), "{}", case.name());
                    continue;
                }
                let ours = hears(&mut chip, question);
                riddle = Riddle::of(&ours, theirs);
                if ours != theirs && riddle.is_none() {
                    other.push(format!("{}, {question}: ours {ours}, theirs {theirs}", case.name()));
                }
            }
            _ => {}
        }
    }
    card
}

/// The lines that say something and that both can have. What was not read is only in ours.
fn lines(file: &str) -> impl Iterator<Item = &str> {
    file.lines().filter(|line| !line.starts_with('#') && !line.contains(" not read"))
}

/// Of two files, the lines that are not the same.
fn differences(ours: &str, theirs: &str) -> Vec<String> {
    assert_eq!(lines(ours).count(), lines(theirs).count());
    let lines = lines(ours).zip(lines(theirs)).filter(|(ours, theirs)| ours != theirs);
    lines.map(|(ours, theirs)| format!("ours {ours}, theirs {theirs}")).collect()
}

#[test]
fn our_tag_says_what_momentums_does() {
    let tags = open("nfc-ultralight/tags");
    let mut other = Vec::new();
    for golden in ["nfc-ultralight/cards", "nfc-ultralight/readers"].map(open) {
        for case in golden.cases() {
            let after = replay(case, card(&file(&tags, case, &["with"])), &mut other);
            if case.find("asked").is_none_or(|asked| asked == "write") {
                let theirs = file(&tags, case, &["with", "after"]);
                let lines = differences(&text(&after), &theirs);
                other.extend(lines.iter().map(|line| format!("{}, after: {line}", case.name())));
            }
        }
    }
    // Momentum's card says yes to a reader with another key too. The reader finds out, but it could have written by then.
    let wrong_key = "Mifare Ultralight C with a list of keys, AFDB0F8762BB26680FCCF89DF8E635F165B0C2: ours 00/4, theirs \
                     0077C0B08977A4A7D8430B";
    assert_eq!(other, [wrong_key]);
}

/// Lets one of our readers talk with a tag of ours, which answers as Momentum's does.
fn talk<D: oxiflipper_nfc::Dialog<a::Identity>>(dialog: D, tag: &mut Card) -> D {
    let mut reader = a::Reader::new(dialog);
    let mut chip = a::Chip::new(tag.identity, Emulated::new(tag, RANDOM));
    assert!(meet(&mut reader, &mut [(Technology::A, &mut chip)], |_| Harm::None, 20_000), "it never ends");
    assert_eq!(reader.result(), Some(Ok(())));
    reader.into_dialog()
}

fn secrets(case: &Case) -> Vec<Secret> {
    case.find("secrets")
        .unwrap_or("-")
        .split(',')
        .filter(|word| *word != "-")
        .map(|word| match hex(word)[..] {
            [a, b, c, d] => Secret::Password([a, b, c, d]),
            ref key => Secret::Key { key: key.try_into().expect("a key has 16 bytes"), random: [3; 8] },
        })
        .collect()
}

#[test]
fn a_tag_is_the_same_after_our_reader_and_momentums() {
    let tags = open("nfc-ultralight/tags");
    let golden = open("nfc-ultralight/readers");
    let mut other = Vec::new();
    for case in golden.cases() {
        let before = file(&tags, case, &["with"]);
        let mut tag = card(&before);
        let (ours, theirs) = if case.get("asked") == "write" {
            let new = card(&file(&tags, case, &["new"]));
            talk(Writing::new(&new, tag.password().map(|(password, _)| Secret::Password(password))), &mut tag);
            (text(&tag), file(&tags, case, &["with", "after"]))
        } else {
            let mut read = Card::new();
            for secret in secrets(case) {
                if talk(Reading::new(&mut read).open_with(secret), &mut tag).login() == Login::Right {
                    break;
                }
            }
            talk(Reading::new(&mut read), &mut tag);
            (text(&read), file(&tags, case, &["with", "after"]))
        };
        other.extend(differences(&ours, &theirs).iter().map(|line| format!("{}: {line}", case.name())));
    }
    assert_eq!(other, [""; 0]);
}

#[test]
fn a_password_is_the_one_that_momentum_works_out() {
    for case in open("nfc-ultralight/passwords").cases() {
        let (maker, uid) = case.name().split_once(' ').expect("two words");
        let uid = hex(uid).try_into().expect("7 bytes");
        let ours = if maker == "amiibo" { password::amiibo(&uid) } else { password::xiaomi(&uid) };
        assert_eq!(ours.to_vec(), hex(case.get("password")), "{}", case.name());
    }
}

/// The blank cards that Momentum offers are of this family and of another one.
#[test]
fn a_card_says_if_it_may_be_one() {
    for case in open("nfc/blanks").cases() {
        let saved = String::from_utf8(case.quoted("saved")).expect("a file is text");
        let field = |key: &str| {
            let line = saved.lines().find_map(|line| line.strip_prefix(key)).expect("it says so");
            hex(&line.replace(' ', ""))
        };
        let identity = a::Identity {
            uid: a::Uid::new(&field("UID: ")).expect("a length that there is"),
            atqa: field("ATQA: ").try_into().expect("two bytes"),
            sak: field("SAK: ")[0],
        };
        assert_eq!(Card::may_be(&identity), case.get("protocol") == "NTAG/Ultralight", "{}", case.name());
    }
}
