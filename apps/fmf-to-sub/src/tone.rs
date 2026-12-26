// SPDX-License-Identifier: GPL-3.0-only

//! A note as a radio sends it: on and off as often as it swings. A receiver with its sound on plays that.
//!
//! The numbers are those of Momentum's app, so both give the same file.

use core::fmt::{self, Write};

use crate::song::{Note, Tempo};

/// In microseconds. What is between two notes is made of pulses that are no longer than this.
const LONGEST_REST: f32 = 20_000.0;
/// So many pulses, high and low, are in one line.
const IN_LINE: u32 = 256;
/// Nobody hears a higher one, and from there on the pulses are too short for the radio.
const HIGHEST: u32 = 9;

/// The text of a note, from the first line of its pulses to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone {
    /// How long it is on, and then off, in microseconds.
    pulse: u32,
    count: u32,
    rest: u32,
    rests: u32,
    /// The piece of the text that comes next.
    next: u32,
}

/// The octave that the others are counted from.
fn frequency(note: &Note) -> f32 {
    match (note.letter, note.is_sharp) {
        (b'C', false) => 130.0,
        (b'C', true) => 138.6,
        (b'D', false) => 146.8,
        (b'D', true) => 155.6,
        (b'E', _) => 164.8,
        (b'F', false) => 174.6,
        (b'F', true) => 185.0,
        (b'G', false) => 196.0,
        (b'G', true) => 207.7,
        (b'A', false) => 220.0,
        (b'A', true) => 233.1,
        (b'B', _) => 246.9,
        // A pause is a hum that a speaker hardly has.
        _ => 6.0,
    }
}

impl Tone {
    pub fn new(note: &Note, tempo: &Tempo) -> Self {
        let octave = note.octave.unwrap_or(tempo.octave).min(HIGHEST);
        let frequency = match octave.checked_sub(2) {
            Some(above) => frequency(note) * (1_u32 << above) as f32,
            None => frequency(note) / 2.0,
        };
        let duration = note.duration.unwrap_or(tempo.duration) as f32;
        let beats = tempo.beats as f32;

        let pulse = (1_000_000.0 / frequency / 2.0) as u32;
        let mut count = 1_000_000.0 / (pulse as f32 * 2.0) * 2.0 / duration;
        count *= 120.0;
        count /= beats;
        if note.has_dot {
            count += count / 2.0;
        }
        count = count.max(1.0);
        // The end of it is silent, so that two of the same are two.
        count *= if duration <= 1.0 {
            0.98
        } else if duration <= 2.0 {
            0.95
        } else {
            0.90
        };
        let count = count as u32;

        let sounds = count.saturating_mul(pulse).saturating_mul(2) as f32;
        let lasts = 1_000_000.0 * 2.0 / duration * 120.0 / beats * if note.has_dot { 1.5 } else { 1.0 };
        let (mut rest, mut rests) = (((lasts - sounds) / 2.0).max(0.0), 1);
        while rest > LONGEST_REST {
            rest /= 2.0;
            rests *= 2;
        }
        let rest = rest as u32;
        Self { pulse, count, rest, rests: if rest == 0 { 0 } else { rests }, next: 0 }
    }

    /// Whether all of it is written.
    pub const fn is_over(&self) -> bool {
        self.next == self.count + self.rests
    }

    /// Writes as much more of its lines at the start of `out` as there is room for, and says how much.
    pub fn fill(&mut self, out: &mut [u8]) -> usize {
        let mut text = Room { out, length: 0 };
        while !self.is_over() && text.out.len() - text.length >= LONGEST_PIECE {
            // There is room for any piece, so this has no error.
            let _ = self.write_next(&mut text);
            self.next += 1;
        }
        text.length
    }

    fn write_next(&self, out: &mut Room<'_>) -> fmt::Result {
        let (rests, length) =
            if self.next < self.count { (0, self.pulse) } else { (self.next - self.count, self.rest) };
        let begins_line = match self.next {
            0 => true,
            next if next < self.count => next % IN_LINE == IN_LINE - 1,
            _ => rests == 0,
        };
        out.write_str(match (begins_line, self.next) {
            (true, 0) => "RAW_Data:",
            (true, _) => "\nRAW_Data:",
            _ => "",
        })?;
        write!(out, " {length} -{length}")?;
        out.write_str(if self.next + 1 == self.count + self.rests { "\n" } else { "" })
    }
}

/// The key and the longest pulse twice, between two ends of a line.
const LONGEST_PIECE: usize = "\nRAW_Data: 4294967295 -4294967295\n".len();

struct Room<'a> {
    out: &'a mut [u8],
    length: usize,
}

impl Write for Room<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.length + text.len();
        self.out.get_mut(self.length..end).ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}
