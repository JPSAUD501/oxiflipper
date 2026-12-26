// SPDX-License-Identifier: GPL-3.0-only

//! How many points end a game, in a file of its own. Momentum's Pong keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Pong Settings", versions: 1..=1, kind: () }];

/// What there is to choose from. The last one is a game that goes on until the person ends it, as in Momentum.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum End {
    Five,
    #[default]
    Ten,
    Twenty,
    Never,
}

impl End {
    const ALL: [Self; 4] = [Self::Five, Self::Ten, Self::Twenty, Self::Never];

    pub const fn points(self) -> Option<u16> {
        match self {
            Self::Five => Some(5),
            Self::Ten => Some(10),
            Self::Twenty => Some(20),
            Self::Never => None,
        }
    }

    pub const fn next(self, is_back: bool) -> Self {
        let step = if is_back { Self::ALL.len() - 1 } else { 1 };
        Self::ALL[(self as usize + step) % Self::ALL.len()]
    }
}

/// None when the file does not say one that is there to choose. Zero in it is never.
pub fn read(files: &mut dyn Files) -> Option<End> {
    let mut start = Header::new(KINDS);
    let mut end = None;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Points") {
            let points = field.value.beginning().trim().parse().ok();
            end = End::ALL.into_iter().find(|end| Some(end.points().unwrap_or(0)) == points);
        }
        Ok(())
    });
    end.filter(|_| result.is_ok() && start.missing().is_none())
}

pub fn save(files: &mut dyn Files, end: End) -> Result<(), Trouble> {
    let points = Line::Field("Points", Data::Number(end.points().unwrap_or(0).into()));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([points]))
}
