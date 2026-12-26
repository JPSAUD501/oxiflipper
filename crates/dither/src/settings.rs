// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Value, header, parts};

use crate::{Orientation, Way};

pub const TYPE: &str = "Camera Suite Config File";
pub const VERSION: u32 = 1;

/// Upstream goes on with whatever is newer, and with what it knew when the file is older.
const KINDS: &[Kind<()>] = &[Kind { name: TYPE, versions: VERSION..=u32::MAX, kind: () }];

const ORIENTATION: &str = "Orientation";
const DITHER: &str = "Dither";
const FLASH: &str = "Flash";
const JPEG: &str = "SaveJPEG";
const HAPTIC: &str = "Haptic";
const SPEAKER: &str = "Speaker";
const LED: &str = "Led";

/// What a person chose in Camera Suite, which it keeps in `/ext/apps_data/camera_suite/camera_suite.conf`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub orientation: Orientation,
    pub way: Way,
    pub flash: bool,
    /// Whether the board keeps a photo in colors on its own card.
    pub jpeg: bool,
    pub haptic: bool,
    pub speaker: bool,
    pub led: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            orientation: Orientation::Upright,
            way: Way::FloydSteinberg,
            flash: true,
            jpeg: false,
            haptic: true,
            speaker: true,
            led: true,
        }
    }
}

impl Settings {
    /// Reads the whole file, which is short. A field that is not there keeps its default.
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut settings = Self::default();
        let mut kind = Header::new(KINDS);
        let mut last = 0;
        parts(text, |part| {
            last = part.place.line;
            kind.read(&part)?;
            let Some(field) = part.field.filter(|_| kind.missing().is_none()) else { return Ok(()) };
            match field.key {
                ORIENTATION => settings.orientation = choice(field.value, &Orientation::ALL)?,
                DITHER => settings.way = choice(field.value, &Way::ALL)?,
                FLASH => settings.flash = switch(field.value)?,
                JPEG => settings.jpeg = switch(field.value)?,
                HAPTIC => settings.haptic = switch(field.value)?,
                SPEAKER => settings.speaker = switch(field.value)?,
                LED => settings.led = switch(field.value)?,
                _ => {}
            }
            Ok(())
        })?;
        kind.missing().map_or(Ok(settings), |fault| Err(Error { line: last, fault }))
    }

    pub const fn lines(&self) -> [Line<'static>; 9] {
        let [kind, version] = header(TYPE, VERSION);
        [
            kind,
            version,
            Line::Field(ORIENTATION, Data::Number(self.orientation as u32)),
            Line::Field(DITHER, Data::Number(self.way as u32)),
            Line::Field(FLASH, Data::Number(self.flash as u32)),
            Line::Field(JPEG, Data::Number(self.jpeg as u32)),
            Line::Field(HAPTIC, Data::Number(self.haptic as u32)),
            Line::Field(SPEAKER, Data::Number(self.speaker as u32)),
            Line::Field(LED, Data::Number(self.led as u32)),
        ]
    }
}

fn choice<T: Copy>(value: Value<'_>, all: &[T]) -> Result<T, Error> {
    let at: u32 = value.numbers().one()?;
    all.get(at as usize).copied().ok_or(value.error(Fault::OutOfRange))
}

/// It is a number in this file.
fn switch(value: Value<'_>) -> Result<bool, Error> {
    value.numbers::<u32>().one().map(|number| number != 0)
}
