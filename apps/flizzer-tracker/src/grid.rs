// SPDX-License-Identifier: GPL-3.0-only

//! The patterns, row by row, as they are played. With the device flat all four channels are there. With it upright there
//! are two at a time, with more rows, air between them, and the step under the cursor in letters of the usual size.

use core::cmp::Ordering;

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Name, Weight, wrap};
use oxiflipper_kit::{Language, Mark, draw_key};
use oxiflipper_synth::VOICES;

use crate::{
    effects::{self, digit},
    list::Short,
    player::{Player, Plays},
    song::{Note, Song, Step},
    words::WORDS,
};

/// What of a step the cursor is on. The note has two places: one goes by semitones, the other by octaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Note,
    Octave,
    Instrument,
    Volume,
    Effect,
    High,
    Low,
}

impl Field {
    pub const ALL: [Self; 7] =
        [Self::Note, Self::Octave, Self::Instrument, Self::Volume, Self::Effect, Self::High, Self::Low];

    /// Where its signs are in the eight of a step, and how many there are.
    const fn signs(self) -> (i32, i32) {
        match self {
            Self::Note => (0, 2),
            _ => (self as i32 + 1, 1),
        }
    }

    pub const fn is_note(self) -> bool {
        matches!(self, Self::Note | Self::Octave)
    }
}

/// The cursor goes through all fields of all channels.
#[derive(Clone, Copy)]
pub struct Cursor(usize);

impl Cursor {
    pub const START: Self = Self(0);
    pub const COUNT: usize = Field::ALL.len() * VOICES;

    pub const fn channel(self) -> usize {
        self.0 / Field::ALL.len()
    }

    pub const fn field(self) -> Field {
        Field::ALL[self.0 % Field::ALL.len()]
    }

    pub const fn step(&mut self, by: isize) {
        self.0 = (self.0 + Self::COUNT).wrapping_add_signed(by) % Self::COUNT;
    }

    /// To the value of the effect of this step.
    pub const fn select_effect(&mut self) {
        self.0 = self.channel() * Field::ALL.len() + Field::High as usize;
    }

    /// To the same field of the channel beside this one.
    pub const fn step_channel(&mut self, by: isize) {
        self.step(by * Field::ALL.len() as isize);
    }
}

pub const NOTES: [&[u8; 2]; 12] = [b"C-", b"C#", b"D-", b"D#", b"E-", b"F-", b"F#", b"G-", b"G#", b"A-", b"A#", b"B-"];

/// "C#4", as everybody who makes music on a computer writes it.
pub fn note_signs(note: Note) -> [u8; 3] {
    match note {
        Note::Nothing => *b"...",
        Note::Release => *b"===",
        Note::Cut => *b"^^^",
        Note::Key(key) => {
            let [letter, sign] = *NOTES[usize::from(key % 12)];
            [letter, sign, digit(key / 12)]
        }
    }
}

fn signs(step: Step) -> [u8; 8] {
    let [letter, sign, octave] = note_signs(step.note());
    let [effect, high, low] = if step.command() == 0 { *b"..." } else { effects::signs(step.command()) };
    let value = |value: Option<u8>| value.map_or(b'.', digit);
    [letter, sign, octave, value(step.instrument()), value(step.volume()), effect, high, low]
}

/// A letter of three by five dots, for this grid only: eight of them are as wide as a quarter of the display. Each
/// digit is a row, from the top, and its bits are the dots.
const fn letter(sign: u8) -> u16 {
    match sign {
        b'0' => 0o75557,
        b'1' => 0o26227,
        b'2' => 0o71747,
        b'3' => 0o71317,
        b'4' => 0o55711,
        b'5' => 0o74717,
        b'6' => 0o74757,
        b'7' => 0o71122,
        b'8' => 0o75757,
        b'9' => 0o75717,
        b'A' => 0o25755,
        b'B' => 0o65656,
        b'C' => 0o34443,
        b'D' => 0o65556,
        b'E' => 0o74647,
        b'F' => 0o74644,
        b'G' => 0o34553,
        b'H' => 0o55755,
        b'I' => 0o72227,
        b'J' => 0o11152,
        b'K' => 0o55655,
        b'L' => 0o44447,
        b'M' => 0o57755,
        b'N' => 0o65555,
        b'O' => 0o25552,
        b'P' => 0o65644,
        b'Q' => 0o25563,
        b'R' => 0o65655,
        b'S' => 0o34216,
        b'T' => 0o72222,
        b'U' => 0o55557,
        b'V' => 0o55552,
        b'W' => 0o55775,
        b'X' => 0o55255,
        b'Y' => 0o55222,
        b'Z' => 0o71247,
        b'-' => 0o00700,
        b'#' => 0o57575,
        b'=' => 0o07070,
        b'^' => 0o02500,
        b'<' => 0o12421,
        b'>' => 0o42124,
        _ => 0o00002,
    }
}

/// From one letter to the next, and from one row to the next.
const WIDE: i32 = 4;
const HIGH: i32 = 6;
/// A step has eight signs, and the first column of dots is between two channels.
const CHANNEL: i32 = 8 * WIDE;
const LEFT: i32 = 1;
const HEADER: i32 = LINE;

/// How the rows lie, in each way to hold the device.
struct Places {
    /// From one row to the next.
    high: i32,
    /// From one channel to the next, and where the first one is.
    channel: i32,
    left: i32,
    /// How many dots of the dark row are over its letters and under them.
    edge: i32,
}

impl Places {
    const FLAT: Self = Self { high: HIGH, channel: CHANNEL, left: LEFT, edge: 1 };
    /// Two channels leave a dot more between them, so that the last effect of one is no part of the note beside it.
    const UPRIGHT: Self = Self { high: HIGH + 1, channel: CHANNEL + 1, left: 0, edge: 2 };

    const fn x(&self, channel: usize) -> i32 {
        self.left + channel as i32 * self.channel
    }
}

/// The step under the cursor, one sign beside the other: each has this much, and what belongs together is this far from
/// the rest.
const SIGN: i32 = 7;
const APART: i32 = 2;

fn write(canvas: &mut Canvas<'_>, signs: &[u8], x: i32, y: i32) {
    for (sign, x) in signs.iter().zip((x..).step_by(WIDE as usize)) {
        let dots = letter(*sign);
        for at in (0..15).filter(|at| dots >> (14 - at) & 1 != 0) {
            canvas.dot(x + at % 3, y + at / 3, Ink::Dark);
        }
    }
}

pub struct Grid<'a> {
    pub song: &'a Song,
    pub player: &'a Player,
    pub cursor: Cursor,
    pub is_editing: bool,
    pub language: Language,
}

impl Grid<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let area = canvas.area();
        if canvas.is_portrait() {
            const FOOT: i32 = 3 * LINE + 4;
            const LABELS: i32 = HIGH;
            let first = self.cursor.channel() / 2 * 2;
            self.draw_channels(canvas.width() - 24, 2, canvas);
            for side in 0..2 {
                let label = [b'C', b'H', digit((first + side) as u8 + 1)];
                write(canvas, &label, Places::UPRIGHT.x(side) + 10, HEADER + 1);
            }
            let top = HEADER + LABELS + 2;
            let rows = Area::new(0, top, area.width, area.height - top - FOOT);
            self.draw_rows(first, 2, &Places::UPRIGHT, &mut canvas.part(rows));
            canvas.rule(area.height - FOOT);
            let mut foot = Area::new(0, area.height - FOOT + 2, area.width, 3 * LINE + 2);
            self.draw_step(foot.take_top(LINE + 2), canvas);
            self.draw_words(foot, Align::Center, canvas);
        } else {
            let rows = Area::new(0, HEADER, area.width, area.height - HEADER);
            self.draw_rows(0, VOICES, &Places::FLAT, &mut canvas.part(rows));
            let mut words = Area::new(46, 0, area.width - 47, LINE);
            if self.player.plays == Plays::Song {
                self.draw_channels(46, 2, canvas);
                words.take_left(26);
            }
            self.draw_words(words, Align::Right, canvas);
        }
        let [position, positions, row] =
            [self.player.position + 1, self.song.positions(), self.player.row].map(u32::from);
        let place = Short::from_format(format_args!("{position}/{positions} · {row}"));
        // The largest song leaves no room for all three.
        let place = if Weight::Regular.width(place.as_str()) > 38 {
            Short::from_format(format_args!("{position}·{row}"))
        } else {
            place
        };
        canvas.write(place.as_str(), 1, 1, Align::Left, Weight::Regular);
        if self.is_editing {
            canvas.fill(Area::new(0, 0, area.width, HEADER), Ink::Flip);
        }
    }

    /// A box for each channel: full when it is heard, and empty when it is muted.
    fn draw_channels(&self, x: i32, y: i32, canvas: &mut Canvas<'_>) {
        for (channel, is_muted) in self.player.muted.into_iter().enumerate() {
            let place = Area::new(x + 6 * channel as i32, y, 5, 6);
            canvas.outline(place);
            if !is_muted {
                canvas.fill(place.inset(1, 1), Ink::Dark);
            }
        }
    }

    /// The row where the song is stays in the middle, and what comes next is under it.
    fn draw_rows(&self, first: usize, channels: usize, places: &Places, canvas: &mut Canvas<'_>) {
        let (width, count) = (canvas.width(), canvas.height() / places.high);
        let edge = places.edge;
        let patterns = self.song.at(self.player.position);
        for line in 0..count {
            let row = i32::from(self.player.row) + line - count / 2;
            let Ok(row) = u16::try_from(row) else { continue };
            if row >= self.song.rows() {
                break;
            }
            // The dark row needs room for its edge, and a dot of air under it.
            let y = line * places.high
                + match row.cmp(&self.player.row) {
                    Ordering::Less => 0,
                    Ordering::Equal => edge - 1,
                    Ordering::Greater => edge,
                };
            for (at, pattern) in patterns[first..first + channels].iter().enumerate() {
                let x = places.x(at);
                let step = self.song.step(*pattern, row);
                write(canvas, &signs(step), x, y);
                // Beside a note the line would be a part of its letter.
                if at > 0 && step.note() == Note::Nothing {
                    // Each fourth row is a beat, and its line has no gaps.
                    let gap = if row % 4 == 0 { 1 } else { 2 };
                    (0..5).step_by(gap).for_each(|dot| canvas.dot(x - 1, y + dot, Ink::Dark));
                }
            }
            if row == self.player.row {
                canvas.fill(Area::new(0, y - edge, width, 5 + 2 * edge), Ink::Flip);
                let channel = places.x(self.cursor.channel() - first);
                // Only the channel counts while it plays.
                let (start, length) = match self.player.plays {
                    Plays::Song => (0, 8),
                    Plays::Nothing | Plays::Key => self.cursor.field().signs(),
                };
                let cell = Area::new(channel + start * WIDE - 1, y + 1 - edge, length * WIDE + 1, 3 + 2 * edge);
                canvas.fill(cell, Ink::Flip);
            }
        }
    }

    /// The step under the cursor, large enough to read at a glance.
    fn draw_step(&self, area: Area, canvas: &mut Canvas<'_>) {
        let pattern = self.song.at(self.player.position)[self.cursor.channel()];
        let signs = signs(self.song.step(pattern, self.player.row));
        // The note, the instrument, the volume and the effect.
        let x =
            |at: i32| area.x + 1 + at * SIGN + [3, 4, 5].iter().filter(|start| at >= **start).count() as i32 * APART;
        for (sign, at) in signs.iter().zip(0..) {
            let mut letter = Short::EMPTY;
            letter.push(char::from(*sign));
            canvas.write(letter.as_str(), x(at) + 3, area.y + 1, Align::Center, Weight::Regular);
        }
        if self.player.plays != Plays::Song {
            let (start, length) = self.cursor.field().signs();
            canvas.select(Area::new(x(start) - 1, area.y, length * SIGN, LINE));
        }
    }

    /// What is under the cursor, or what the keys do while the song plays.
    fn draw_words(&self, area: Area, align: Align, canvas: &mut Canvas<'_>) {
        let words = WORDS.of(self.language);
        if self.player.plays == Plays::Song {
            if area.height > LINE {
                let middle = area.x + area.width / 2;
                draw_key(canvas, (Mark::Up, words.mute), middle, area.y, Align::Center);
                draw_key(canvas, (Mark::Down, words.solo), middle, area.y + LINE, Align::Center);
            } else {
                draw_key(canvas, (Mark::Ok, words.stop), area.right(), area.y, Align::Right);
            }
            return;
        }
        let pattern = self.song.at(self.player.position)[self.cursor.channel()];
        let step = self.song.step(pattern, self.player.row);
        let field = self.cursor.field();
        let text = if field.is_note() {
            match step.note() {
                Note::Release => words.release,
                Note::Cut => words.cut,
                Note::Nothing | Note::Key(_) if field == Field::Octave => words.octave,
                Note::Nothing | Note::Key(_) => words.note,
            }
        } else if field == Field::Instrument {
            // Its name came from a person or a file.
            let name = step.instrument().and_then(|number| self.song.instrument(number)).map_or("", |own| own.name());
            if !name.is_empty() {
                let name = if align == Align::Center {
                    name
                } else {
                    wrap(name, area.width, Weight::Regular).next().unwrap_or(name)
                };
                canvas.write_lines(Name(name), area, align, Weight::Regular);
                return;
            }
            words.instrument
        } else if field == Field::Volume {
            words.volume
        } else if step.command() == 0 {
            words.effect
        } else {
            effects::name(step.command(), self.language).unwrap_or(words.effect)
        };
        canvas.write_lines(text, area, align, Weight::Regular);
    }
}
