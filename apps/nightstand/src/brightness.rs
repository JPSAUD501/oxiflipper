// SPDX-License-Identifier: GPL-3.0-only

//! How bright the display is through the night, in a file of our own. Momentum's app keeps nothing, so there is no format
//! to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "brightness.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Nightstand Brightness", versions: 1..=1, kind: () }];
const KEY: &str = "Percent";

/// In percent of what the person chose for the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Brightness(u8);

impl Brightness {
    const FULL: u8 = 100;
    const STEP: u8 = 5;

    pub const fn percent(self) -> u8 {
        self.0
    }

    pub const fn is_dark(self) -> bool {
        self.0 == 0
    }

    pub const fn step(self, is_more: bool) -> Self {
        let next = if is_more { self.0 + Self::STEP } else { self.0.saturating_sub(Self::STEP) };
        Self(if next > Self::FULL { Self::FULL } else { next })
    }

    /// As it was the last time, but never dark: a display that shows nothing as the app opens looks broken.
    pub fn read(files: &mut dyn Files) -> Self {
        let (mut start, mut percent) = (Header::new(KINDS), Self::FULL);
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            if let Some(field) = part.field.filter(|field| field.key == KEY) {
                percent = field.value.beginning().trim().parse().unwrap_or(Self::FULL);
            }
            Ok(())
        });
        let is_ours = result.is_ok() && start.missing().is_none();
        Self(if is_ours { percent.clamp(Self::STEP, Self::FULL) } else { Self::FULL })
    }

    pub fn save(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let percent = Line::Field(KEY, Data::Number(self.0.into()));
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([percent]))
    }
}
