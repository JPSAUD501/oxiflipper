// SPDX-License-Identifier: GPL-3.0-only

//! A .tar archive, block by block, as POSIX.1-2017 describes it under "pax", with the long names of GNU tar.

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::Files;
use oxiflipper_storage::{Error, File};

const BLOCK: u64 = 512;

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
        !self.name.as_str().starts_with('/') && self.name.as_str().split('/').all(|part| part != "..")
    }
}

/// The next file or folder from this place on, and where the one after it begins. Links and devices are left out, because
/// the card has none.
pub(crate) async fn next(files: &mut Files<'_>, archive: &mut File, from: u64) -> Result<Option<(Member, u64)>, Error> {
    let mut at = from;
    let mut long = None;
    loop {
        let mut block = [0; BLOCK as usize];
        if files.read(archive, at, &mut block).await? < block.len() || block.iter().all(|byte| *byte == 0) {
            return Ok(None);
        }
        if !is_sum_right(&block) {
            return Err(Error::Corrupt);
        }
        let size = number(&block[124..136]).ok_or(Error::Corrupt)?;
        let start = at + BLOCK;
        at = size.checked_next_multiple_of(BLOCK).and_then(|size| start.checked_add(size)).ok_or(Error::Corrupt)?;
        match block[156] {
            // The whole name of the next one, when it is longer than there is room for in its own block.
            b'L' | b'x' => {
                let mut bytes = [0; 300];
                let count = files.read(archive, start, &mut bytes[..size.min(300) as usize]).await?;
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

fn is_sum_right(block: &[u8; BLOCK as usize]) -> bool {
    let sum: u64 =
        block.iter().zip(0..).map(|(byte, at)| u64::from(if (148..156).contains(&at) { b' ' } else { *byte })).sum();
    number(&block[148..156]) == Some(sum)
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

fn short_name(block: &[u8; BLOCK as usize]) -> Option<Line> {
    let name = text(&block[..100])?;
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
