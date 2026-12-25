// SPDX-License-Identifier: GPL-3.0-only

use core::str;

use oxiflipper_files::hex_byte;
use oxiflipper_storage::{Blocks, File, Storage};

use crate::{Damaged, Reason};

/// Where the list of the files that came with a firmware is, on the card and in the archive.
pub const LIST: &str = "Manifest";

/// A line of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line<'a> {
    /// Of the list itself, not of the firmware.
    Version(&'a str),
    /// In seconds since 1970.
    Time(&'a str),
    Folder(&'a str),
    File {
        sum: [u8; 16],
        size: u64,
        name: &'a str,
    },
}

impl<'a> Line<'a> {
    /// None is for a line that says nothing here. One that should be a file and makes no sense is an error, and not
    /// skipped, because then nobody would know that a file is missing.
    pub fn read(line: &'a str) -> Result<Option<Self>, Damaged> {
        let Some((kind, value)) = line.trim().split_once(':') else { return Ok(None) };
        Ok(Some(match kind {
            "V" => Self::Version(value),
            "T" => Self::Time(value),
            "D" if is_inside(value) => Self::Folder(value),
            "F" => {
                let mut parts = value.splitn(3, ':');
                let (Some(sum), Some(size), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
                    return Err(Damaged);
                };
                let size = size.parse().map_err(|_| Damaged)?;
                if !is_inside(name) {
                    return Err(Damaged);
                }
                Self::File { sum: bytes(sum)?, size, name }
            }
            "D" => return Err(Damaged),
            _ => return Ok(None),
        }))
    }
}

fn is_inside(name: &str) -> bool {
    !name.contains('\\') && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn bytes(text: &str) -> Result<[u8; 16], Damaged> {
    let mut bytes = [0; 16];
    if text.len() != 32 || !text.is_ascii() {
        return Err(Damaged);
    }
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = hex_byte(&text[at * 2..at * 2 + 2]).map_err(|_| Damaged)?;
    }
    Ok(bytes)
}

/// Goes through a list that is on the card, a line at a time, so that something can be done to other files in between.
pub struct Lines {
    file: File,
    at: u64,
    text: [u8; 512],
}

impl Lines {
    pub async fn open<B: Blocks>(files: &mut Storage<B>, path: &str) -> Result<Self, Reason> {
        Ok(Self { file: files.open(path).await.map_err(Reason::reading)?, at: 0, text: [0; 512] })
    }

    pub async fn next<B: Blocks>(&mut self, files: &mut Storage<B>) -> Result<Option<Line<'_>>, Reason> {
        // A line is copied out before the next one is read, and the borrow of it ends the loop.
        let length = loop {
            let count = files.read(&mut self.file, self.at, &mut self.text).await.map_err(Reason::reading)?;
            if count == 0 {
                return Ok(None);
            }
            let end = self.text[..count].iter().position(|byte| *byte == b'\n');
            let length = match end {
                Some(end) => end + 1,
                None if self.at + count as u64 == self.file.size() => count,
                None => return Err(Reason::Damaged),
            };
            self.at += length as u64;
            if matches!(self.text[0], b'V' | b'T' | b'D' | b'F') {
                break length;
            }
        };
        let text = str::from_utf8(&self.text[..length]).map_err(|_| Reason::Damaged)?;
        Line::read(text).map_err(|_| Reason::Damaged)
    }
}
