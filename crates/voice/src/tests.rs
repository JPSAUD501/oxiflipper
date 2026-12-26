// SPDX-License-Identifier: GPL-3.0-only

extern crate std;

use std::string::String;
use std::vec::Vec;

use crate::phrase::Phrase;
use crate::reader::Reader;
use crate::{LONGEST, Speech, Tongue, Voice};

/// The sounds of a text, with a line between two phrases and `_` for a pause.
fn sounds(text: &str, tongue: Tongue) -> String {
    let mut reader = Reader::new(text, tongue).expect("the text is short");
    let mut phrase = Phrase::new();
    let mut phrases = Vec::new();
    while reader.phrase(&mut phrase) {
        let names: Vec<_> = phrase.units().iter().map(|unit| unit.sound.row().name).collect();
        phrases.push(names.join(" ").trim_end().replace("  ", " "));
    }
    phrases.join(" | ")
}

fn samples(text: &str, voice: Voice) -> usize {
    let mut speech = Speech::new(text, Tongue::English, voice).expect("there is something to say");
    let mut piece = [0; 512];
    let mut total = 0;
    let mut percent = 0;
    loop {
        let written = speech.fill(&mut piece);
        total += written;
        assert!(speech.percent() >= percent, "it went back in {text:?}");
        percent = speech.percent();
        if written < piece.len() {
            assert_eq!(percent, 100);
            return total;
        }
    }
}

#[test]
fn english_is_read_by_its_rules() {
    for (text, expected) in [
        ("I read them.", "AY R IY D DH EH M"),
        ("The end. The box", "DH IY EH N D | DH AX B AA KX S"),
        ("Dr. Smith, 1st", "D AA KX T ER S M IH TH | F ER S T"),
        ("64 10", "S IH KX S D IY F AO RX W AH N Z IH R OW"),
        ("x-ray 3.5", "EH KX S R EY TH R IY P OY N T F AY V"),
        ("DVD tree", "D IY V IY D IY CH R IY"),
    ] {
        assert_eq!(sounds(text, Tongue::English), expected, "{text}");
    }
}

#[test]
fn portuguese_is_read_by_its_rules() {
    for (text, expected) in [
        ("Tia, cadê o João?", "CH IY AX | KX AA D EC UH ZH OC AX NV WX"),
        ("carro caro", "KX AA HH UH KX AA DX UH"),
        ("Uma noite de sol", "UW M AX N OY CH IY J IY S AO WX"),
        ("ninho, filha", "N IY NV Y UH | F IY L Y AX"),
        ("2,5%", "D OY S V IY RX GX UW L AX S IY NV KX UH P OC RX S EC NV T UH"),
    ] {
        assert_eq!(sounds(text, Tongue::Portuguese), expected, "{text}");
    }
}

#[test]
fn a_text_with_no_place_to_breathe_is_said_whole() {
    let one = samples("supercalifragilisticexpialidocious", Voice::default());
    assert!(one > 30_000);
    let long: String = "supercalifragilisticexpialidocious".chars().cycle().take(LONGEST).collect();
    assert!(samples(&long, Voice::default()) > one * 6);
    for letter in ["a", "x", "7", "%", "th"] {
        samples(&letter.repeat(LONGEST / letter.len()), Voice::default());
    }
}

#[test]
fn what_cannot_be_said_is_no_speech() {
    for text in ["", "  ", "...", "( )", "\n", &"a".repeat(LONGEST + 1)] {
        assert!(Speech::new(text, Tongue::English, Voice::default()).is_none(), "{text:?}");
    }
}

#[test]
fn every_setting_of_the_voice_can_be_heard() {
    let voice = Voice::default();
    let normal = samples("Hello", voice);
    assert!(samples("Hello", Voice { speed: 144, ..voice }).abs_diff(normal * 2) < 100);
    for end in [0, 255] {
        samples("Hello there?", Voice { speed: end, pitch: end, mouth: end, throat: end, sings: true });
    }
}
