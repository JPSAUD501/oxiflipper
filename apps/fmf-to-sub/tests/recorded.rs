// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_fmf_to_sub::song::{Note, Notes, Tempo};
use oxiflipper_fmf_to_sub::tone::Tone;

/// The lines of a note, in pieces of this size.
fn text(note: &Note, tempo: &Tempo, size: usize) -> String {
    let (mut tone, mut text, mut piece) = (Tone::new(note, tempo), Vec::new(), vec![0; size]);
    while !tone.is_over() {
        let count = tone.fill(&mut piece);
        assert!(count > 0, "a piece has room for more");
        text.extend_from_slice(&piece[..count]);
    }
    String::from_utf8(text).expect("a text")
}

/// `RAW_Data: 500 -500 500 -500` is `500x2`.
fn short(line: &str) -> String {
    let pulses: Vec<&str> = line.strip_prefix("RAW_Data: ").expect("a line of a recording").split(' ').collect();
    assert!(pulses.chunks(2).all(|pair| *pair == [pulses[0], &format!("-{}", pulses[0])]), "{line}");
    format!("{}x{}", pulses[0], pulses.len() / 2)
}

#[test]
fn a_song_has_the_pulses_that_momentum_gives_it() {
    for case in oxiflipper_golden::open("apps/fmf-to-sub").cases() {
        let numbers: Vec<u32> = case.get("tempo").split(' ').map(|number| number.parse().expect("a number")).collect();
        let [beats, duration, octave] = *numbers else { panic!("{} has another tempo", case.name()) };
        let tempo = Tempo { beats, duration, octave };
        let mut notes = Notes::default();
        let mut song: Vec<Note> = case.get("notes").bytes().filter_map(|letter| notes.feed(letter)).collect();
        song.extend(notes.finish());
        for size in [64, 2048] {
            let text: String = song.iter().map(|note| text(note, &tempo, size)).collect();
            let lines: Vec<String> = text.lines().map(short).collect();
            assert_eq!(lines.join(" "), case.get("lines"), "{}", case.name());
        }
    }
}
