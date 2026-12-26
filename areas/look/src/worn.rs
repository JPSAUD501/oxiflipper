// SPDX-License-Identifier: GPL-3.0-only

//! The theme in use, as the drawing goes by it. Its [prepared file](crate::Header) is read once, at the start and when the
//! theme or the card is another one, and all of it is checked before anything is drawn with it.

use core::ops::Range;

use oxiflipper_design::{Drawing, Icon, Text};
use oxiflipper_packs::{Font, Letters, icon_names};
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::Error;

use crate::{
    ThemeName,
    prepare::{Kept, THEMES},
    theme::{Block, Header, Kind, PREPARED},
};

/// In bytes. A longer name is of no icon that has a place here.
const LONGEST_NAME: usize = 32;

/// The letters and the icons of a theme, in a place that is always as large. `ROOM` is for the files of the letters and
/// the dots of the icons together, in bytes.
///
/// What it does not have stays as ours is, and so does all of it while a theme is being read: that empties it first.
pub struct Worn<const ROOM: usize> {
    bytes: [u8; ROOM],
    used: usize,
    letters: [Option<Span>; Letters::ALL.len()],
    icons: [Option<Shape>; Icon::ALL.len()],
}

#[derive(Clone, Copy)]
struct Span {
    start: u16,
    bytes: u16,
}

#[derive(Clone, Copy)]
struct Shape {
    dots: Span,
    width: u8,
    height: u8,
    /// Its place in [`icon_names`]: the first that a theme has is the one.
    rank: u8,
}

/// What came of [`Worn::load`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loaded {
    /// The person has no theme.
    Original,
    /// The theme has no file that can be used, so [`Work::Use`](crate::Work::Use) has to write it again.
    NotPrepared,
    /// There was no room for so many of its letters and icons, and ours stand in for them.
    Worn { left_out: u8 },
}

impl Span {
    fn range(self) -> Range<usize> {
        self.start.into()..usize::from(self.start) + usize::from(self.bytes)
    }
}

impl<const ROOM: usize> Default for Worn<ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROOM: usize> Worn<ROOM> {
    const FITS: () = assert!(ROOM <= u16::MAX as usize, "a place in it has two bytes");

    pub const fn new() -> Self {
        let () = Self::FITS;
        Self { bytes: [0; ROOM], used: 0, letters: [None; Letters::ALL.len()], icons: [None; Icon::ALL.len()] }
    }

    /// Everything is ours again.
    pub const fn clear(&mut self) {
        self.used = 0;
        self.letters = [None; Letters::ALL.len()];
        self.icons = [None; Icon::ALL.len()];
    }

    /// None where ours stay.
    pub fn letters(&self, letters: Letters) -> Option<Font<'_>> {
        let at = Letters::ALL.into_iter().position(|other| other == letters)?;
        Font::again(self.bytes.get(self.letters[at]?.range())?)
    }

    /// None where ours stays. It has at most 16 by 16 dots.
    pub fn icon(&self, icon: Icon) -> Option<Drawing<'_>> {
        let at = Icon::ALL.iter().position(|other| *other == icon)?;
        let Shape { dots, width, height, .. } = self.icons[at]?;
        Drawing::of(width.into(), height.into(), self.bytes.get(dots.range())?)
    }

    /// Reads the prepared file of a theme. When the card fails halfway there is nothing of it.
    pub async fn load(&mut self, files: &mut Files<'_>, theme: &ThemeName) -> Result<Loaded, Error> {
        self.clear();
        if theme.as_str().is_empty() {
            return Ok(Loaded::Original);
        }
        let loaded = self.read(files, theme).await;
        if !matches!(loaded, Ok(Loaded::Worn { .. })) {
            self.clear();
        }
        loaded
    }

    async fn read(&mut self, files: &mut Files<'_>, theme: &ThemeName) -> Result<Loaded, Error> {
        let path = Text::<{ Path::LONGEST }>::from_format(format_args!("{}/{PREPARED}", theme.as_str()));
        let mut file = match files.open(THEMES.path(path.as_str())?).await {
            Ok(file) => file,
            Err(Error::NotFound) => return Ok(Loaded::NotPrepared),
            Err(error) => return Err(error),
        };
        let mut start = [0; Header::BYTES];
        let count = files.read(&mut file, 0, &mut start).await?;
        if Header::read(&start[..count]).is_none() {
            return Ok(Loaded::NotPrepared);
        }
        let (mut at, mut left_out) = (Header::BYTES as u64, 0_u8);
        loop {
            let mut start = [0; Block::BYTES];
            let count = files.read(&mut file, at, &mut start).await?;
            if count == 0 {
                return Ok(Loaded::Worn { left_out });
            }
            let Some(block) = Block::read(&start[..count]) else { return Ok(Loaded::NotPrepared) };
            let mut name = [0; LONGEST_NAME];
            let name = &mut name[..usize::from(block.name).min(LONGEST_NAME)];
            files.read(&mut file, at + Block::BYTES as u64, name).await?;
            let from = at + Block::BYTES as u64 + u64::from(block.name);
            at = from + u64::from(block.bytes);
            let Some(place) = Place::of(block.kind, str::from_utf8(name).unwrap_or_default()) else { continue };
            let end = self.used + usize::from(block.bytes);
            let Some(room) = self.bytes.get_mut(self.used..end) else {
                left_out = left_out.saturating_add(1);
                continue;
            };
            if files.read(&mut file, from, room).await? < room.len() || !self.take(place, end) {
                return Ok(Loaded::NotPrepared);
            }
        }
    }

    /// Checks what was read up to this end, and keeps it. Says whether it is what it should be.
    fn take(&mut self, place: Place, end: usize) -> bool {
        let start = self.used;
        let read = &mut self.bytes[start..end];
        match place {
            Place::Letters(at) => {
                if Font::new(read).is_err() {
                    return false;
                }
                self.letters[at] = Some(Span { start: start as u16, bytes: read.len() as u16 });
            }
            Place::Icon { at, rank } => {
                let [width, height, rows @ ..] = read else { return false };
                let (width, height) = (*width, *height);
                let is_right = (1..=Kept::SIDE).contains(&width)
                    && (1..=Kept::SIDE).contains(&height)
                    && rows.len() == usize::from(width.div_ceil(8)) * usize::from(height);
                if !is_right {
                    return false;
                }
                if self.icons[at].is_some_and(|other| other.rank < rank) {
                    return true;
                }
                // The first dot is the highest bit in the file, and the lowest where it is drawn.
                rows.iter_mut().for_each(|dots| *dots = dots.reverse_bits());
                let dots = Span { start: start as u16 + 2, bytes: rows.len() as u16 };
                self.icons[at] = Some(Shape { dots, width, height, rank });
            }
        }
        self.used = end;
        true
    }
}

/// What something in the file takes the place of, by where that is in [`Letters::ALL`] or [`Icon::ALL`].
#[derive(Clone, Copy)]
enum Place {
    Letters(usize),
    Icon { at: usize, rank: u8 },
}

impl Place {
    /// There is none for an icon that only another version has.
    fn of(kind: Kind, name: &str) -> Option<Self> {
        match kind {
            Kind::Letters => Letters::ALL.into_iter().position(|letters| letters.file() == name).map(Self::Letters),
            Kind::Icon => Icon::ALL.iter().enumerate().find_map(|(at, icon)| {
                let rank = icon_names(*icon).iter().position(|known| *known == name)?;
                Some(Self::Icon { at, rank: rank as u8 })
            }),
        }
    }
}
