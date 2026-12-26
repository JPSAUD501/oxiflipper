// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{ControlFlow, Range};

use oxiflipper_calls::{Reader, Writer};
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_kit::{Entry, Trouble};
use oxiflipper_ports::{Files as Card, Folder};

use crate::files::trouble;

/// The start of the list of the files that come with an app. After it comes a [`Listed`] for each, by name, and right after
/// the list all that they have in them, in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct List {
    /// How long all files are together.
    pub bytes: u32,
    /// By SHA-256, of the same.
    pub hash: [u8; 32],
}

impl List {
    pub const LENGTH: usize = 36;

    pub fn write(&self) -> [u8; Self::LENGTH] {
        let mut list = [0; Self::LENGTH];
        list[..4].copy_from_slice(&self.bytes.to_le_bytes());
        list[4..].copy_from_slice(&self.hash);
        list
    }

    pub(crate) fn read(list: &[u8; Self::LENGTH]) -> Self {
        let [a, b, c, d, hash @ ..] = *list;
        Self { bytes: u32::from_le_bytes([a, b, c, d]), hash }
    }
}

/// One of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed<'a> {
    /// With the folders that it is in.
    pub name: &'a str,
    pub bytes: u32,
}

/// How much of a list is on the stack at once. One name with its size has to fit.
const ROOM: usize = 384;

impl Listed<'_> {
    /// The longest name, in bytes.
    pub const LONGEST: usize = 255;

    /// How much it wrote. None is that the name is too long.
    pub fn write(&self, into: &mut [u8]) -> Option<usize> {
        let mut to = Writer::new(into);
        to.put(self.name);
        to.put(self.bytes);
        to.finish().filter(|_| self.name.len() <= Self::LONGEST)
    }
}

/// Where the list is in a package. [`Package::shelf`](crate::Package::shelf) knows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shelf(pub(crate) Range<u64>);

/// The files that come with an app, in the package that it was opened from.
///
/// Whatever the list says, nothing but that one file is read, and nobody but the app gets what is in it.
pub(crate) struct Shipped {
    /// From the root of the card.
    pub package: Line,
    pub shelf: Shelf,
}

impl Shipped {
    /// Gives each file, with where it begins in the package.
    async fn each(
        &self,
        card: &mut Card<'_>,
        mut hear: impl FnMut(Listed<'_>, u64) -> ControlFlow<()>,
    ) -> Result<(), Trouble> {
        let mut package =
            card.open(Folder::CARD.path(self.package.as_str()).map_err(trouble)?).await.map_err(trouble)?;
        let Range { start, end } = self.shelf.0;
        let (mut at, mut place) = (start + List::LENGTH as u64, end);
        while at < end {
            let mut room = [0; ROOM];
            let most = usize::try_from(end - at).unwrap_or(ROOM).min(ROOM);
            let count = card.read(&mut package, at, &mut room[..most]).await.map_err(trouble)?;
            let mut from = Reader::new(&room[..count]);
            let mut left = count;
            while let (Ok(name), Ok(bytes)) = (from.take(), from.take()) {
                if hear(Listed { name, bytes }, place).is_break() {
                    return Ok(());
                }
                at += (left - from.rest().len()) as u64;
                left = from.rest().len();
                place += u64::from(bytes);
            }
            // Not even one of them was there whole.
            if left == count {
                return Err(Trouble::Damaged);
            }
        }
        Ok(())
    }

    /// Where a file is in the package, and how long it is.
    async fn find(&self, card: &mut Card<'_>, name: &str) -> Result<(u64, u32), Trouble> {
        let mut found = Err(Trouble::Gone);
        let hear = |listed: Listed<'_>, place| {
            if !is_same_name(listed.name, name) {
                return ControlFlow::Continue(());
            }
            found = Ok((place, listed.bytes));
            ControlFlow::Break(())
        };
        self.each(card, hear).await?;
        found
    }

    pub async fn size(&self, card: &mut Card<'_>, name: &str) -> Result<u32, Trouble> {
        self.find(card, name).await.map(|(_, bytes)| bytes)
    }

    pub async fn read(&self, card: &mut Card<'_>, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let (place, bytes) = self.find(card, name).await?;
        let count = usize::try_from(bytes.saturating_sub(from)).unwrap_or(usize::MAX).min(into.len());
        let mut package =
            card.open(Folder::CARD.path(self.package.as_str()).map_err(trouble)?).await.map_err(trouble)?;
        card.read(&mut package, place + u64::from(from), &mut into[..count]).await.map_err(trouble)
    }

    pub async fn list(
        &self,
        card: &mut Card<'_>,
        folder: &str,
        each: &mut dyn FnMut(Entry<'_>) -> bool,
    ) -> Result<(), Trouble> {
        // What is in one folder comes one after the other.
        let mut last = Line::default();
        let mut is_there = folder.is_empty();
        let hear = |Listed { name, bytes }: Listed<'_>, _| {
            let Some(name) = inside(name, folder) else { return ControlFlow::Continue(()) };
            is_there = true;
            let entry = match name.split_once('/') {
                Some((inner, _)) if is_same_name(inner, last.as_str()) => return ControlFlow::Continue(()),
                Some((inner, _)) => {
                    last = Line::of(inner);
                    Entry { name: inner, is_folder: true, size: 0 }
                }
                None => Entry { name, is_folder: false, size: bytes },
            };
            if each(entry) { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
        };
        self.each(card, hear).await?;
        if is_there { Ok(()) } else { Err(Trouble::Gone) }
    }
}

/// The rest of the name, when it is of something in this folder.
fn inside<'n>(name: &'n str, folder: &str) -> Option<&'n str> {
    if folder.is_empty() {
        return Some(name);
    }
    let (start, rest) = name.split_at_checked(folder.len())?;
    rest.strip_prefix('/').filter(|_| is_same_name(start, folder))
}
