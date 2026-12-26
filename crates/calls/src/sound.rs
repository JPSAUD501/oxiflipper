// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{NOTES, Note, Pitch, SAMPLES};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_whole};

/// The most bytes that notes take: one has its pitch, how long it is, its volume, and whether it fades.
pub(crate) const LONGEST_TUNE: usize = NOTES * (4 + 3 + 1 + 1);

/// The notes of a [`Request`](crate::Request), as they cross.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tune<'a>(&'a [u8]);

impl<'a> Tune<'a> {
    /// The first [`NOTES`] of them. Nobody takes more at once.
    pub fn new(notes: &[Note], room: &'a mut [u8; LONGEST_TUNE]) -> Self {
        let mut to = Writer::new(room);
        notes.iter().take(NOTES).for_each(|note| to.put(*note));
        let length = to.length();
        Self(&room[..length])
    }

    /// None is louder than a note can be.
    pub fn notes(self) -> impl Iterator<Item = Note> {
        let mut from = Reader::new(self.0);
        core::iter::from_fn(move || from.take::<Note>().ok()).map(|note| note.at(note.volume.min(100)))
    }
}

impl<'a> Crosses<'a> for Tune<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let bytes = from.take()?;
        let mut notes = Reader::new(bytes);
        let mut count = 0;
        while !notes.rest().is_empty() {
            notes.take::<Note>()?;
            count += 1;
        }
        if count <= NOTES { Ok(Self(bytes)) } else { Err(Bad) }
    }
}

crosses_whole!(Note { pitch, milliseconds, volume, fades });

impl Crosses<'_> for Pitch {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

/// How many bytes the answer to [`Event::Samples`](crate::Event::Samples) has at most.
pub const LONGEST_SAMPLES: usize = SAMPLES * size_of::<i16>();

/// Takes the samples out of an answer, and says how many there are.
pub fn read_samples(bytes: &[u8], into: &mut [i16; SAMPLES]) -> Result<usize, Bad> {
    let mut from = Reader::new(bytes);
    let count = bytes.len() / size_of::<i16>();
    for place in into.get_mut(..count).ok_or(Bad)? {
        *place = from.take()?;
    }
    from.finish().map(|()| count)
}
