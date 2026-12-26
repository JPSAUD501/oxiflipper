// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Files, Trouble};

/// How much of the file is in memory.
const WINDOW: usize = 1536;
/// What [`Document::look`] promises on both sides. After the place there is more than a page of the thinnest letters.
const BEHIND: u32 = 384;
const AHEAD: u32 = 640;
/// Read beside that, so that the next rows need no other call.
const SLACK: u32 = (WINDOW as u32 - BEHIND - AHEAD) / 2;

/// A file that is open, and the part of it that is in memory.
pub struct Document {
    name: Line,
    size: u32,
    from: u32,
    count: usize,
    window: [u8; WINDOW],
}

impl Document {
    pub fn open(name: &Line, files: &mut dyn Files) -> Result<Self, Trouble> {
        let size = files.size(name.as_str())?;
        let mut document = Self { name: name.clone(), size, from: 0, count: 0, window: [0; WINDOW] };
        document.look(0, files)?;
        Ok(document)
    }

    /// With its folders.
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Brings what is around this place, for the rows before it and a page after it.
    pub fn look(&mut self, at: u32, files: &mut dyn Files) -> Result<(), Trouble> {
        let from = at.saturating_sub(BEHIND);
        self.bring(from, at.saturating_add(AHEAD), from.saturating_sub(SLACK), files)
    }

    /// Brings `count` bytes from this place on, or as many as the file has. It reads as far on as there is room for, so
    /// it is for who goes through the file once.
    pub fn read_on(&mut self, from: u32, count: u32, files: &mut dyn Files) -> Result<(), Trouble> {
        self.bring(from, from.saturating_add(count), from, files)
    }

    fn bring(&mut self, from: u32, to: u32, start: u32, files: &mut dyn Files) -> Result<(), Trouble> {
        let has = self.from..=self.from.saturating_add(self.count as u32);
        if self.count > 0 && has.contains(&from) && has.contains(&to.min(self.size)) {
            return Ok(());
        }
        // Until it is there nothing is, so a card that is gone never shows another place.
        (self.from, self.count) = (start, 0);
        self.count = files.read(self.name.as_str(), start, &mut self.window)?;
        Ok(())
    }

    /// Whether the card gave what was asked of it the last time.
    pub(crate) const fn is_there(&self) -> bool {
        self.count > 0
    }

    /// Those from here to there that are in memory. When the first is not, none is.
    pub fn bytes(&self, from: u32, to: u32) -> &[u8] {
        let Some(start) = from.checked_sub(self.from) else { return &[] };
        let end = (to.saturating_sub(self.from) as usize).min(self.count);
        self.window.get(start as usize..end).unwrap_or(&[])
    }

    /// All that is in memory before this place, and where that starts.
    pub fn before(&self, at: u32) -> (u32, &[u8]) {
        (self.from.min(at), self.bytes(self.from, at))
    }

    pub fn byte(&self, at: u32) -> Option<u8> {
        self.bytes(at, at.saturating_add(1)).first().copied()
    }

    /// The letter that starts here, and how many bytes it has. What is no UTF-8 is one that no alphabet has.
    pub fn letter(&self, at: u32) -> Option<(char, u32)> {
        let bytes = self.bytes(at, at.saturating_add(4));
        let count = match bytes.first()? {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xff => 4,
            _ => 1,
        };
        let text = bytes.get(..count).and_then(|bytes| str::from_utf8(bytes).ok());
        let letter = text.and_then(|text| text.chars().next());
        Some(letter.map_or((char::REPLACEMENT_CHARACTER, 1), |letter| (letter, count as u32)))
    }

    /// Writes over what the file has from this place on, and says how much of `bytes` that was.
    pub fn write(&mut self, at: u32, bytes: &[u8], files: &mut dyn Files) -> Result<usize, Trouble> {
        let written = files.write(self.name.as_str(), at, bytes);
        // Whether that was all, a part or nothing, the card knows.
        self.count = 0;
        let looked = self.look(at, files);
        let count = written?;
        looked.map(|()| count)
    }
}
