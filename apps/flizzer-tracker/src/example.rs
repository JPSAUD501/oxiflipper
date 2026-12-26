// SPDX-License-Identifier: GPL-3.0-only

//! A song to begin with: the Ode to Joy, by Ludwig van Beethoven, which belongs to everybody. It shows an instrument
//! of each kind, a program, and a few effects.

use crate::song::{Instrument, MIDDLE, Note, PROGRAM, Song, Step, flag, named, program, sound};

const LEAD: u8 = 0;
const BASS: u8 = 1;
const CHORD: u8 = 2;
const HAT: u8 = 3;
const SNARE: u8 = 4;

const fn steps(first: [u16; 4]) -> [u16; PROGRAM] {
    let mut all = [program::NOTHING; PROGRAM];
    [all[0], all[1], all[2], all[3]] = first;
    all
}

const INSTRUMENTS: [Instrument; 5] = [
    Instrument {
        name: *b"LEAD\0\0\0\0\0\0\0\0\0\0",
        decay: 0x40,
        sustain: 0x50,
        release: 0x20,
        vibrato: [0x60, 0x18, 0x10],
        width: 0x60,
        ..Instrument::NEW
    },
    Instrument {
        name: *b"BASS\0\0\0\0\0\0\0\0\0\0",
        wave: 8,
        flags: flag::SETS_FILTER | flag::SETS_WIDTH,
        sound: sound::STARTS_ANEW | sound::FILTER,
        base: MIDDLE - 24,
        decay: 0x50,
        sustain: 0x40,
        release: 0x18,
        cutoff: 0x38,
        resonance: 0x40,
        ..Instrument::NEW
    },
    Instrument {
        name: *b"CHORD\0\0\0\0\0\0\0\0\0",
        wave: 4,
        flags: flag::SETS_WIDTH,
        attack: 8,
        decay: 0x60,
        sustain: 0x30,
        release: 0x20,
        volume: 0x60,
        // The notes of the pattern's arpeggio, by turns.
        program: steps([0x0000, 0x00f0, 0x00f1, program::JUMP]),
        period: 2,
        ..Instrument::NEW
    },
    Instrument {
        name: *b"HAT\0\0\0\0\0\0\0\0\0\0\0",
        wave: 16,
        flags: 0,
        base: MIDDLE + 36,
        attack: 1,
        decay: 0x0c,
        volume: 0x30,
        ..Instrument::NEW
    },
    Instrument {
        name: *b"SNARE\0\0\0\0\0\0\0\0\0",
        wave: 1,
        flags: 0,
        base: MIDDLE + 24,
        attack: 1,
        decay: 0x20,
        volume: 0x58,
        ..Instrument::NEW
    },
];

/// A letter each two rows. The small g is the one under the C.
const MELODY: [&[u8; 32]; 3] =
    [b"E-E-F-G-G-F-E-D-C-C-D-E-E--DD---", b"E-E-F-G-G-F-E-D-C-C-D-E-D--CC---", b"D-D-E-C-D-EFE-C-D-EFE-D-C-D-g---"];
/// A chord each eight rows.
const CHORDS: [&[u8; 8]; 3] = [b"CCGGCCCG", b"CCGGCCGC", b"GCGCGCCG"];
/// Which patterns the lead has, and then the bass, the chords and the drums.
const ORDER: [[u8; 4]; 4] = [[1, 4, 7, 10], [2, 5, 8, 10], [3, 6, 9, 10], [2, 5, 8, 10]];

const ARPEGGIO: u16 = 0x0047;
const SLOW_FADE: u16 = 0x0a01;

const fn key(letter: u8) -> Option<u8> {
    let above = match letter {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'g' => return Some(MIDDLE - 5),
        _ => return None,
    };
    Some(MIDDLE + above)
}

fn put(song: &mut Song, pattern: u8, row: usize, key: u8, instrument: u8, command: u16) {
    let mut step = Step::EMPTY;
    step.set_note(Note::Key(key));
    step.set_instrument(Some(instrument));
    step.set_command(command);
    song.set_step(pattern, row as u16, step);
}

/// Puts it in the place of this song.
pub fn write(song: &mut Song) {
    song.clear();
    song.name = named("ODE TO JOY");
    INSTRUMENTS.into_iter().enumerate().for_each(|(at, instrument)| match song.instrument_mut(at as u8) {
        Some(place) => *place = instrument,
        None => song.push_instrument(instrument),
    });
    while song.patterns() < 11 {
        // Each one has something in it before the next.
        let last = song.patterns() - 1;
        put(song, last, 0, MIDDLE, LEAD, 0);
        if song.add_pattern().is_none() {
            break;
        }
    }
    (0..song.patterns()).for_each(|pattern| song.clear_pattern(pattern));

    for (at, (melody, chords)) in (1..).zip(MELODY.into_iter().zip(CHORDS)) {
        for (beat, letter) in melody.iter().enumerate() {
            if let Some(key) = key(*letter) {
                put(song, at, beat * 2, key + 12, LEAD, 0);
            }
        }
        for (bar, letter) in chords.iter().enumerate() {
            let Some(root) = key(*letter) else { continue };
            // The G is under the C here, so that the bass stays low.
            let root = if root > MIDDLE { root - 12 } else { root };
            put(song, at + 3, bar * 8, root, BASS, 0);
            put(song, at + 3, bar * 8 + 4, root + 12, BASS, SLOW_FADE);
            put(song, at + 6, bar * 8, root, CHORD, ARPEGGIO);
        }
    }
    for beat in 0..16 {
        let instrument = if beat % 4 == 2 { SNARE } else { HAT };
        put(song, 10, beat * 4, MIDDLE, instrument, 0);
        put(song, 10, beat * 4 + 2, MIDDLE, HAT, 0);
    }
    song.set_at(0, ORDER[0]);
    for (position, patterns) in (1..).zip(&ORDER[1..]) {
        song.repeat_position(position - 1);
        song.set_at(position, *patterns);
    }
    (song.loop_start, song.loop_end) = (0, 3);
}
