// SPDX-License-Identifier: GPL-3.0-only

//! How it goes on, in a file of ours. Momentum's app has nothing to choose.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Game of Life Settings", versions: 1..=1, kind: () }];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub speed: Speed,
    pub seed: Seed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    Slow,
    Normal,
    Fast,
}

/// When new cells come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seed {
    /// Once nothing new happens.
    AtRest,
    /// A few in each generation, as in Momentum.
    Always,
}

impl Speed {
    pub const ALL: [Self; 3] = [Self::Slow, Self::Normal, Self::Fast];

    /// From one generation to the next, in milliseconds. The fast one is that of Momentum.
    pub const fn pause(self) -> u32 {
        match self {
            Self::Slow => 500,
            Self::Normal => 100,
            Self::Fast => 25,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Slow => "Slow",
            Self::Normal => "Normal",
            Self::Fast => "Fast",
        }
    }
}

impl Seed {
    const ALL: [Self; 2] = [Self::AtRest, Self::Always];

    const fn name(self) -> &'static str {
        match self {
            Self::AtRest => "At Rest",
            Self::Always => "Always",
        }
    }
}

const FIRST: Settings = Settings { speed: Speed::Normal, seed: Seed::AtRest };

/// Those of the first time when there are none, or none that make sense.
pub fn read(files: &mut dyn Files) -> Settings {
    let mut start = Header::new(KINDS);
    let (mut speed, mut seed) = (None, None);
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field {
            // Of two lines for the same, the first one counts.
            let text = field.value.beginning().trim();
            match field.key {
                "Speed" => _ = speed.get_or_insert_with(|| Speed::ALL.into_iter().find(|it| it.name() == text)),
                "Seed" => _ = seed.get_or_insert_with(|| Seed::ALL.into_iter().find(|it| it.name() == text)),
                _ => {}
            }
        }
        Ok(())
    });
    if result.is_err() || start.missing().is_some() {
        return FIRST;
    }
    Settings { speed: speed.flatten().unwrap_or(FIRST.speed), seed: seed.flatten().unwrap_or(FIRST.seed) }
}

pub fn write(files: &mut dyn Files, settings: Settings) -> Result<(), Trouble> {
    let lines = [
        Line::Field("Speed", Data::Text(settings.speed.name())),
        Line::Field("Seed", Data::Text(settings.seed.name())),
    ];
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
}
