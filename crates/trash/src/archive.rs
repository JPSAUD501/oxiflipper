// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of a .tar archive, also when it is packed. A packed one can only be read forward, and that is how a tar is
//! read.

use core::ops::Range;

use oxiflipper_archive::{Unpacker, WINDOW};
use oxiflipper_ports::{Files, Path, ROOM, Saving, Stop};
use oxiflipper_storage::{Error, File};

use crate::copy::{End, PIECE};

const PACKED: [&str; 3] = [".tar.gz", ".tgz", ".ths"];

/// Nothing gets smaller than this with gzip, so a file that says more of itself is damaged.
const MOST_PACKED: u64 = 1032;

/// The end of the name of an archive that [`unpack`](crate::unpack) opens, with all of its dots.
pub fn archive_end(name: &str) -> Option<&'static str> {
    PACKED.into_iter().chain([".tar"]).find(|end| has_end(name, end))
}

/// Whether an archive is packed, by its name, so that [`unpack`](crate::unpack) needs a window for it.
pub fn is_packed(name: &str) -> bool {
    PACKED.into_iter().any(|end| has_end(name, end))
}

fn has_end(name: &str, end: &str) -> bool {
    let (name, end) = (name.as_bytes(), end.as_bytes());
    name.len().checked_sub(end.len()).is_some_and(|at| name[at..].eq_ignore_ascii_case(end))
}

/// How much comes out of an archive, as far as it says so, and never less than it has itself.
pub async fn unpacked_size(files: &mut Files<'_>, path: &str) -> Result<u64, Error> {
    let mut file = files.open(Path::named(path)?).await?;
    let size = file.size();
    if !has_end(path, ".gz") && !has_end(path, ".tgz") || size < 4 {
        return Ok(size);
    }
    // The last thing in a gzip is how long it was, in 32 bits (RFC 1952).
    let mut last = [0; 4];
    files.read(&mut file, size - 4, &mut last).await?;
    let all = u64::from(u32::from_le_bytes(last));
    Ok(if all / MOST_PACKED > size { size } else { all.max(size) })
}

/// Whoever reads a file, also while another one is being saved.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub(crate) trait Reads {
    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
}

impl Reads for Files<'_> {
    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        Files::read(self, file, at, into).await
    }
}

impl Reads for Saving<'_> {
    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        Saving::read(self, file, at, into).await
    }
}

/// An archive that is open.
pub(crate) struct Archive<'w> {
    file: File,
    packed: Option<Packed<'w>>,
}

struct Packed<'w> {
    window: &'w mut [u8; WINDOW],
    unpacker: Unpacker,
    /// What was read of the file, and which part of that is not unpacked yet.
    input: [u8; ROOM],
    left: Range<usize>,
    /// How much of the file was read.
    read: u64,
    /// The part of the window that nobody took yet, and its place in the archive.
    ready: Range<usize>,
    at: u64,
    /// Where in the window the next bytes come out. They go around in it.
    next: usize,
}

impl<'w> Archive<'w> {
    /// In a call of its own, which makes it in its place: it is large, and each way there would be on the stack once more.
    /// [`Error::InUse`] is for one that [is packed](is_packed) when there is no window.
    #[inline(never)]
    pub fn of(file: File, path: &str, window: Option<&'w mut [u8; WINDOW]>) -> Result<Self, Error> {
        let Some(end) = PACKED.into_iter().find(|end| has_end(path, end)) else {
            return Ok(Self { file, packed: None });
        };
        let packed = Packed {
            window: window.ok_or(Error::InUse)?,
            unpacker: Unpacker::new(end),
            input: [0; ROOM],
            left: 0..0,
            read: 0,
            ready: 0..0,
            at: 0,
            next: 0,
        };
        Ok(Self { file, packed: Some(packed) })
    }

    /// Whether [`Archive::finish`] finds out that a part of it is missing.
    pub fn has_sum(&self) -> bool {
        self.packed.is_some()
    }

    /// How much of the file is done when the archive is done up to here.
    pub fn done(&self, at: u64) -> u64 {
        self.packed.as_ref().map_or(at, |packed| packed.read)
    }

    /// Reads from a place that is not before the last one. It is less than there is room for only at the end.
    pub async fn read(&mut self, by: &mut impl Reads, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let Some(packed) = &mut self.packed else { return by.read(&mut self.file, at, into).await };
        let mut count = 0;
        while count < into.len() {
            let part = packed.take(by, &mut self.file, at + count as u64, into.len() - count).await?;
            if part.is_empty() {
                break;
            }
            let length = part.len();
            into[count..count + length].copy_from_slice(&packed.window[part]);
            count += length;
        }
        Ok(count)
    }

    /// Copies the first part of this range into a new file, and gives where the rest of it begins.
    pub async fn copy(&mut self, saving: &mut Saving<'_>, range: Range<u64>) -> Result<u64, Error> {
        let Some(packed) = &mut self.packed else {
            if range.end > self.file.size() {
                return Err(Error::Corrupt);
            }
            let end = range.end.min(range.start + PIECE);
            saving.copy(&mut self.file, range.start..end).await?;
            return Ok(end);
        };
        let most = usize::try_from(range.end - range.start).unwrap_or(usize::MAX);
        let part = packed.take(saving, &mut self.file, range.start, most).await?;
        if part.is_empty() {
            return Err(Error::Corrupt);
        }
        let end = range.start + part.len() as u64;
        saving.write(&packed.window[part]).await?;
        Ok(end)
    }

    /// Reads what is left, because what says whether a packed archive is whole comes last.
    pub async fn finish(&mut self, files: &mut Files<'_>, stop: &Stop) -> Result<End, Error> {
        let Some(packed) = &mut self.packed else { return Ok(End::Whole) };
        while packed.fill(files, &mut self.file).await? {
            if stop.is_stopped() {
                return Ok(End::Stopped);
            }
            packed.pass(packed.ready.len());
        }
        packed.unpacker.finish().map(|()| End::Whole).map_err(|_| Error::Corrupt)
    }
}

impl Packed<'_> {
    /// The next bytes from this place on, as a part of the window. None are left when it is empty.
    async fn take(
        &mut self,
        by: &mut impl Reads,
        file: &mut File,
        at: u64,
        most: usize,
    ) -> Result<Range<usize>, Error> {
        loop {
            if !self.fill(by, file).await? {
                return Ok(0..0);
            }
            let before = at.checked_sub(self.at).ok_or(Error::Corrupt)?;
            self.pass(usize::try_from(before).unwrap_or(usize::MAX).min(self.ready.len()));
            if !self.ready.is_empty() {
                let part = self.ready.start..self.ready.end.min(self.ready.start.saturating_add(most));
                self.pass(part.len());
                return Ok(part);
            }
        }
    }

    fn pass(&mut self, count: usize) {
        self.ready.start += count;
        self.at += count as u64;
    }

    /// Sees to it that something is ready. It says no at the end of the file.
    async fn fill(&mut self, by: &mut impl Reads, file: &mut File) -> Result<bool, Error> {
        while self.ready.is_empty() {
            let mut input = &self.input[self.left.clone()];
            let count = self.unpacker.next(&mut input, self.window).map_err(|_| Error::Corrupt)?.len();
            self.ready = self.next..self.next + count;
            self.next = self.ready.end % WINDOW;
            self.left.start = self.left.end - input.len();
            if self.ready.is_empty() {
                let count = by.read(file, self.read, &mut self.input).await?;
                if count == 0 {
                    return Ok(false);
                }
                (self.left, self.read) = (0..count, self.read + count as u64);
            }
        }
        Ok(true)
    }
}
