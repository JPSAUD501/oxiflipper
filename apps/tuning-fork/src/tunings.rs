// SPDX-License-Identifier: GPL-3.0-only

//! What each instrument is tuned to, as Momentum's app has it.

use oxiflipper_kit::{Both, Pitch};

pub struct Instrument {
    pub name: Both<&'static str>,
    /// With only one, there is nothing to choose.
    pub tunings: &'static [Tuning],
}

pub struct Tuning {
    pub name: Both<&'static str>,
    pub notes: Notes,
}

pub enum Notes {
    /// The first string is the thinnest one. Each is a key of the piano, as MIDI counts them.
    Strings(&'static [u8]),
    /// Tones that are no key of a piano of today.
    Tones(&'static [Tone]),
}

pub struct Tone {
    pub name: Both<&'static str>,
    pub pitch: Pitch,
}

const fn same(name: &'static str) -> Both<&'static str> {
    Both { english: name, portuguese: name }
}

const fn strings(english: &'static str, portuguese: &'static str, strings: &'static [u8]) -> Tuning {
    Tuning { name: Both { english, portuguese }, notes: Notes::Strings(strings) }
}

const fn standard(keys: &'static [u8]) -> Tuning {
    strings("Standard", "Padrão", keys)
}

const fn named(name: &'static str, keys: &'static [u8]) -> Tuning {
    strings(name, name, keys)
}

const fn tone(name: &'static str, hundredths: u32) -> Tone {
    Tone { name: same(name), pitch: Pitch(hundredths) }
}

const GUITAR: &[Tuning] = &[
    standard(&[64, 59, 55, 50, 45, 40]),
    named("Drop D", &[64, 59, 55, 50, 45, 38]),
    named("DADGAD", &[62, 57, 55, 50, 45, 38]),
    strings("Standard D", "Padrão em D", &[62, 57, 53, 48, 43, 38]),
    // Its strings are C# G# C# F# G# C#, which is a name too long for a row: DADGAD, all a semitone lower.
    named("DADGAD −1", &[61, 56, 54, 49, 44, 37]),
    named("Drop C", &[62, 57, 53, 48, 43, 36]),
    named("CGCFGC", &[60, 55, 53, 48, 43, 36]),
    standard(&[64, 59, 55, 50, 45, 40, 35]),
    named("Drop A", &[64, 59, 55, 50, 45, 40, 33]),
    strings("Standard A", "Padrão em A", &[62, 57, 53, 48, 43, 38, 33]),
];

const BASS: &[Tuning] = &[
    standard(&[43, 38, 33, 28]),
    named("Tenor", &[48, 43, 38, 33]),
    named("Drop D", &[43, 38, 33, 26]),
    strings("Standard D", "Padrão em D", &[41, 36, 31, 26]),
    named("Drop C#", &[42, 37, 32, 25]),
    named("Drop C", &[41, 36, 31, 24]),
    standard(&[43, 38, 33, 28, 23]),
    named("Tenor", &[48, 43, 38, 33, 28]),
    named("Drop A", &[43, 38, 33, 28, 21]),
];

const CIGAR_BOX: &[Tuning] = &[
    named("Open G", &[55, 50, 43]),
    named("Open D", &[66, 57, 50]),
    named("Open A", &[69, 64, 57]),
    named("Open G", &[62, 59, 55, 50]),
];

const FORKS: &[Tone] = &[
    Tone { name: Both { english: "Common", portuguese: "Comum" }, pitch: Pitch(44_000) },
    tone("Sarti", 43_600),
    tone("1858", 43_500),
    tone("1750-1820", 42_350),
    tone("Verdi (C4)", 25_600),
];

const SCIENTIFIC: &[Tone] = &[
    tone("C0", 1_600),
    tone("C1", 3_200),
    tone("C2", 6_400),
    tone("C3", 12_800),
    tone("C4", 25_600),
    tone("C5", 51_200),
    tone("C6", 102_400),
    tone("C7", 204_800),
    tone("C8", 409_600),
    tone("C9", 819_200),
    tone("C10", 1_638_400),
    tone("C11", 3_276_800),
];

pub const INSTRUMENTS: &[Instrument] = &[
    Instrument { name: Both { english: "Guitar", portuguese: "Guitarra" }, tunings: GUITAR },
    Instrument { name: Both { english: "Bass", portuguese: "Baixo" }, tunings: BASS },
    Instrument { name: same("Ukulele"), tunings: &[standard(&[69, 64, 60, 67])] },
    Instrument { name: same("Banjo"), tunings: &[standard(&[62, 59, 55, 50, 67])] },
    Instrument { name: same("Cigar box"), tunings: CIGAR_BOX },
    Instrument {
        name: Both { english: "Tuning forks", portuguese: "Diapasões" },
        tunings: &[Tuning { name: same("A4"), notes: Notes::Tones(FORKS) }],
    },
    Instrument {
        name: Both { english: "Scientific pitch", portuguese: "Dó científico" },
        tunings: &[Tuning { name: same("C4"), notes: Notes::Tones(SCIENTIFIC) }],
    },
];

impl Notes {
    pub const fn count(&self) -> usize {
        match self {
            Self::Strings(keys) => keys.len(),
            Self::Tones(tones) => tones.len(),
        }
    }

    pub fn pitch(&self, at: usize) -> Option<Pitch> {
        match self {
            Self::Strings(keys) => keys.get(at).map(|key| Pitch::key(*key)),
            Self::Tones(tones) => tones.get(at).map(|tone| tone.pitch),
        }
    }
}
