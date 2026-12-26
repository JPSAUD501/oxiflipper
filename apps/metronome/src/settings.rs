// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose, in a file of our own. Momentum's app keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Decimal, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Metronome", versions: 1..=1, kind: () }];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Quarter notes in a minute, in halves.
    pub tempo: u16,
    /// How many beats a bar has.
    pub beats: u8,
    /// Which part of a whole note a beat is.
    pub note: Beat,
    pub signal: Signal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beat {
    Half = 2,
    Quarter = 4,
    Eighth = 8,
    Sixteenth = 16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Sound,
    Vibration,
    /// Only the picture moves.
    Silent,
}

impl Beat {
    const ALL: [Self; 4] = [Self::Half, Self::Quarter, Self::Eighth, Self::Sixteenth];
}

impl Signal {
    const ALL: [Self; 3] = [Self::Sound, Self::Vibration, Self::Silent];

    /// Its word in the file.
    const fn key(self) -> &'static str {
        match self {
            Self::Sound => "Sound",
            Self::Vibration => "Vibration",
            Self::Silent => "Silent",
        }
    }
}

/// The one after it, or before it, and then the first again.
fn turn<T: Copy + PartialEq>(all: &[T], now: T, is_back: bool) -> T {
    let at = all.iter().position(|one| *one == now).unwrap_or(0);
    all[(at + if is_back { all.len() - 1 } else { 1 }) % all.len()]
}

impl Settings {
    pub const FIRST: Self = Self { tempo: 240, beats: 4, note: Beat::Quarter, signal: Signal::Sound };
    /// From 10 to 300.
    const SLOWEST: u16 = 20;
    const FASTEST: u16 = 600;
    const MOST_BEATS: u8 = 16;
    /// A held key goes in steps of 10.
    const LEAP: u16 = 20;

    /// From one beat to the next, in microseconds.
    pub const fn beat_time(&self) -> u32 {
        480_000_000 / self.tempo as u32 / self.note as u32
    }

    pub fn step_tempo(&mut self, is_faster: bool, is_held: bool) {
        let tempo = match (is_faster, is_held) {
            (true, false) => self.tempo + 1,
            (false, false) => self.tempo - 1,
            (true, true) => (self.tempo / Self::LEAP + 1) * Self::LEAP,
            (false, true) => (self.tempo - 1) / Self::LEAP * Self::LEAP,
        };
        self.tempo = tempo.clamp(Self::SLOWEST, Self::FASTEST);
    }

    pub fn step_beats(&mut self, is_back: bool) {
        self.beats = match self.beats {
            1 if is_back => Self::MOST_BEATS,
            beats if is_back => beats - 1,
            Self::MOST_BEATS => 1,
            beats => beats + 1,
        };
    }

    pub fn step_note(&mut self, is_back: bool) {
        self.note = turn(&Beat::ALL, self.note, is_back);
    }

    pub fn step_signal(&mut self, is_back: bool) {
        self.signal = turn(&Signal::ALL, self.signal, is_back);
    }

    /// What is not there, or makes no sense, is as it is at first.
    pub fn read(files: &mut dyn Files) -> Self {
        let (mut start, mut found) = (Header::new(KINDS), Self::FIRST);
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            let text = field.value.beginning().trim();
            match field.key {
                "Tempo" => {
                    let halves = text.parse().ok().and_then(|Decimal(number)| u16::try_from(number / 500_000).ok());
                    let is_known = |halves: &u16| (Self::SLOWEST..=Self::FASTEST).contains(halves);
                    found.tempo = halves.filter(is_known).unwrap_or(found.tempo);
                }
                "Beats" => {
                    let beats = text.parse().ok().filter(|beats| (1..=Self::MOST_BEATS).contains(beats));
                    found.beats = beats.unwrap_or(found.beats);
                }
                "Note" => {
                    let note = Beat::ALL.into_iter().find(|note| text.parse() == Ok(*note as u8));
                    found.note = note.unwrap_or(found.note);
                }
                "Signal" => {
                    let signal = Signal::ALL.into_iter().find(|signal| signal.key() == text);
                    found.signal = signal.unwrap_or(found.signal);
                }
                _ => {}
            }
            Ok(())
        });
        if result.is_ok() && start.missing().is_none() { found } else { Self::FIRST }
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let tempo = Decimal(i64::from(self.tempo) * 500_000);
        let lines = [
            Line::Field("Tempo", Data::Decimal(Some(tempo))),
            Line::Field("Beats", Data::Number(self.beats.into())),
            Line::Field("Note", Data::Number(self.note as u32)),
            Line::Field("Signal", Data::Text(self.signal.key())),
        ];
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
    }
}
