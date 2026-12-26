// SPDX-License-Identifier: GPL-3.0-only

//! A song on the card, or the one that comes with the app.

use oxiflipper_design::Line;
use oxiflipper_kit::{Fault, Files, Trouble};
use oxiflipper_tunes::{Format, Note, Place, Trouble as Wrong, Tune};

/// "Ode to Joy", set for one voice.
pub const EXAMPLE: &str = "Filetype: Flipper Music Format\nVersion: 0\nBPM: 132\nDuration: 4\nOctave: 5\nNotes: \
    E, E, F, G, G, F, E, D, C, C, D, E, E., 8D, 2D, E, E, F, G, G, F, E, D, C, C, D, E, D., 8C, 2C, \
    D, D, E, C, D, 8E, 8F, E, C, D, 8E, 8F, E, D, C, D, 2G4, E, E, F, G, G, F, E, D, C, C, D, E, D., 8C, 2C, 2P\n";

pub struct Song {
    /// None is the example.
    file: Option<Line>,
    /// What was read last, so that the card is not asked for every note.
    window: Window,
    pub tune: Tune,
}

struct Window {
    bytes: [u8; 256],
    length: usize,
    from: u32,
}

impl Window {
    const EMPTY: Self = Self { bytes: [0; 256], length: 0, from: 0 };

    fn read(
        &mut self,
        file: Option<&Line>,
        files: &mut dyn Files,
        from: u32,
        into: &mut [u8],
    ) -> Result<usize, Trouble> {
        let place =
            |window: &Self| from.checked_sub(window.from).map(|at| at as usize).filter(|at| *at < window.length);
        let at = match place(self) {
            Some(at) => at,
            None => {
                self.length = 0;
                self.length = match file {
                    Some(file) => files.read(file.as_str(), from, &mut self.bytes)?,
                    None => {
                        let rest = EXAMPLE.as_bytes().get(from as usize..).unwrap_or_default();
                        let count = rest.len().min(self.bytes.len());
                        self.bytes[..count].copy_from_slice(&rest[..count]);
                        count
                    }
                };
                self.from = from;
                0
            }
        };
        let some = &self.bytes[at..self.length];
        let count = some.len().min(into.len());
        into[..count].copy_from_slice(&some[..count]);
        Ok(count)
    }
}

fn fault(wrong: Wrong<Trouble>) -> Fault {
    match wrong {
        Wrong::Source(trouble) => Fault::Card(trouble),
        Wrong::Content(error) => Fault::Content(error),
    }
}

impl Song {
    pub fn open(file: Option<Line>, files: &mut dyn Files) -> Result<Self, Fault> {
        let format = file.as_ref().map_or(Format::Fmf, |file| Format::of(file.as_str()));
        let mut window = Window::EMPTY;
        let mut read = |from, into: &mut [u8]| window.read(file.as_ref(), files, from, into);
        let tune = Tune::open(format, &mut read).map_err(fault)?;
        Ok(Self { file, window, tune })
    }

    /// None is the end of the song.
    pub fn next(&mut self, place: &mut Place, files: &mut dyn Files) -> Result<Option<Note>, Fault> {
        let Self { file, window, tune } = self;
        let mut note = [Note::default()];
        let mut read = |from, into: &mut [u8]| window.read(file.as_ref(), files, from, into);
        let count = tune.notes(place, &mut note, &mut read).map_err(fault)?;
        Ok((count > 0).then_some(note[0]))
    }

    /// Without its folder and its ending. None is the example.
    pub fn name(&self) -> Option<&str> {
        let name = self.file.as_ref()?.as_str().rsplit('/').next()?;
        Some(name.rsplit_once('.').map_or(name, |(name, _)| name)).filter(|name| !name.is_empty()).or(Some(name))
    }
}
