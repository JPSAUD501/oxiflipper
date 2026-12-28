// SPDX-License-Identifier: GPL-3.0-only

//! A .tar archive, block by block, as POSIX.1-2017 describes it under "pax", with the long names of GNU tar.

use oxiflipper_archive::header;
use oxiflipper_design::{Line, Text};
use oxiflipper_storage::Error;

use crate::archive::{Archive, Reads};

const BLOCK: u64 = 512;

pub(crate) type Block = [u8; BLOCK as usize];

/// How many bytes of a name [`header`] writes in the block of its file. After them comes a zero.
const SHORT: usize = 99;

/// How many bytes there are for it. A name of an archive that others wrote can take all of them, with no zero after it.
const NAME: usize = 100;

/// One thing in the archive.
pub(crate) struct Member {
    /// As it is in the archive, and not checked: see [`Member::is_safe`].
    pub name: Line,
    pub is_folder: bool,
    /// Where its bytes are in the archive.
    pub at: u64,
    pub size: u64,
}

impl Member {
    /// Whether its name leads to nowhere but the folder that it is unpacked to.
    pub fn is_safe(&self) -> bool {
        // The archives of Momentum begin with the folder itself, by this name.
        let name = self.name.as_str();
        name == "/" || !name.starts_with('/') && name.split('/').all(|part| part != "..")
    }
}

/// The next file or folder from this place on, and where the one after it begins. Links and devices are left out, because
/// the card has none.
pub(crate) async fn next(
    by: &mut impl Reads,
    archive: &mut Archive<'_>,
    from: u64,
) -> Result<Option<(Member, u64)>, Error> {
    let mut at = from;
    let mut long = None;
    loop {
        let mut block = [0; BLOCK as usize];
        let count = archive.read(by, at, &mut block).await?;
        // Zeros end an archive. One without them may have been cut between two files, and only the sum of a packed one,
        // which is looked at in the end, tells that it was not.
        if count < block.len() && (count > 0 || !archive.has_sum()) {
            return Err(Error::Corrupt);
        }
        if block.iter().all(|byte| *byte == 0) {
            return Ok(None);
        }
        if number(&block[148..156]) != Some(sum(&block)) {
            return Err(Error::Corrupt);
        }
        let size = number(&block[124..136]).ok_or(Error::Corrupt)?;
        let start = at + BLOCK;
        at = size.checked_next_multiple_of(BLOCK).and_then(|size| start.checked_add(size)).ok_or(Error::Corrupt)?;
        match block[156] {
            // The whole name of the next one, when it is longer than there is room for in its own block.
            b'L' | b'x' => {
                let mut bytes = [0; 300];
                let count = archive.read(by, start, &mut bytes[..size.min(300) as usize]).await?;
                let name = if block[156] == b'L' { text(&bytes[..count]) } else { path_in(&bytes[..count]) };
                long = name.or(long);
            }
            kind @ (0 | b'0' | b'5' | b'7') => {
                let name = match long.take() {
                    Some(name) => name,
                    None => short_name(&block).ok_or(Error::BadName)?,
                };
                let is_folder = kind == b'5' || name.as_str().ends_with('/');
                let size = if is_folder { 0 } else { size };
                return Ok(Some((Member { name, is_folder, at: start, size }, at)));
            }
            _ => long = None,
        }
    }
}

/// What comes before a file with this size, or before a folder, which has none. A name that is too long for that has two
/// blocks of its own first.
pub(crate) fn heads(name: &str, size: Option<u64>) -> Result<(Option<[Block; 2]>, Block), Error> {
    let head = |name| header(name, size).ok_or(Error::TooLarge);
    if name.len() <= SHORT {
        return Ok((None, head(name)?));
    }
    let mut first = header("././@LongLink", Some(name.len() as u64 + 1)).ok_or(Error::BadName)?;
    first[156] = b'L';
    let mut left = sum(&first);
    for digit in first[148..154].iter_mut().rev() {
        *digit = b'0' + (left % 8) as u8;
        left /= 8;
    }
    let mut whole = [0; BLOCK as usize];
    whole.get_mut(..name.len()).ok_or(Error::BadName)?.copy_from_slice(name.as_bytes());
    Ok((Some([first, whole]), head(&name[..name.floor_char_boundary(SHORT)])?))
}

/// Of all bytes, with spaces where the sum itself is.
fn sum(block: &Block) -> u64 {
    block.iter().zip(0..).map(|(byte, at)| u64::from(if (148..156).contains(&at) { b' ' } else { *byte })).sum()
}

/// In octal, with spaces or zeros around it. GNU tar writes the size of a file over 8 GB in another way, and no such file
/// fits on a card of FAT.
fn number(field: &[u8]) -> Option<u64> {
    let text = str::from_utf8(field).ok()?.trim_matches(['\0', ' ']);
    if text.is_empty() { Some(0) } else { u64::from_str_radix(text, 8).ok() }
}

fn text(bytes: &[u8]) -> Option<Line> {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    Line::whole(str::from_utf8(&bytes[..end]).ok()?)
}

fn short_name(block: &Block) -> Option<Line> {
    let name = text(&block[..NAME])?;
    let has_folder = &block[257..262] == b"ustar" && block[345] != 0 && block[263] != b' ';
    if !has_folder {
        return Some(name);
    }
    let folder = text(&block[345..500])?;
    let whole = Text::<300>::from_format(format_args!("{}/{}", folder.as_str(), name.as_str()));
    Line::whole(whole.as_str())
}

/// The record "path" among those of pax, each of which is "19 path=some/name\n".
fn path_in(records: &[u8]) -> Option<Line> {
    let text = match str::from_utf8(records) {
        Ok(text) => text,
        Err(error) => str::from_utf8(&records[..error.valid_up_to()]).ok()?,
    };
    text.lines().find_map(|line| Line::whole(line.split_once(' ')?.1.strip_prefix("path=")?))
}
