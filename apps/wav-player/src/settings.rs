// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Kind;
use oxiflipper_kit::{Files, Trouble};
use oxiflipper_player::Kept;

use crate::volume::Volume;

/// The first ones are what Momentum's player always does, as it keeps nothing.
static KEPT: Kept<2> = Kept {
    kind: Kind { name: "Oxiflipper WAV Player Settings", versions: 1..=1, kind: () },
    names: ["Volume", "Repeat"],
    first: [Volume::MOST, 1],
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub volume: Volume,
    pub repeats: bool,
}

impl Settings {
    pub fn read(files: &mut dyn Files) -> Self {
        let [volume, repeats] = KEPT.read(files);
        Self { volume: Volume::new(volume), repeats: repeats != 0 }
    }

    pub fn save(self, files: &mut dyn Files) -> Result<(), Trouble> {
        KEPT.save(files, [self.volume.steps(), self.repeats.into()])
    }
}
