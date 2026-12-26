// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_console::Page;
use oxiflipper_storage::{Blocks, Entry, Error, Info, Place, Stamp, Storage};

use crate::Failure;

/// In bytes, with the folders and without `/ext`.
pub const LONGEST_PATH: usize = 512;

/// Where the internal memory was when it had files. They are on the card now, at the same place as in the other
/// firmwares.
const INTERNAL: &str = "/.int";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    Card,
    /// The same, by the name that it had when there were two places.
    Any,
    Internal,
}

/// A file or a folder by the name that programs give it: `/ext/infrared/tv.ir`.
#[derive(Clone)]
pub struct Path {
    /// From the root of the card on: `/infrared/tv.ir`. The root itself has nothing.
    bytes: [u8; LONGEST_PATH],
    length: usize,
    root: Root,
}

impl Path {
    pub(crate) const EMPTY: Self = Self { bytes: [0; LONGEST_PATH], length: 0, root: Root::Card };

    /// Any number of `/` in a row is one, and at the end there is none.
    pub fn read(text: &str) -> Result<Self, Failure> {
        let mut path = Self::EMPTY;
        path.set(text)?;
        Ok(path)
    }

    pub(crate) fn set(&mut self, text: &str) -> Result<(), Failure> {
        let (root, rest) = text.split_at_checked(4).ok_or(Failure::BadName)?;
        self.root = match root {
            "/ext" => Root::Card,
            "/any" => Root::Any,
            "/int" => Root::Internal,
            // Where upstream puts a disk image that is open.
            "/mnt" => return Err(Failure::NotReady),
            _ => return Err(Failure::BadName),
        };
        self.length = 0;
        if self.root == Root::Internal {
            self.add(INTERNAL)?;
        }
        if !rest.is_empty() && !rest.starts_with('/') {
            return Err(Failure::BadName);
        }
        for name in rest.split('/').filter(|name| !name.is_empty()) {
            self.push(name)?;
        }
        Ok(())
    }

    /// The room of a path that leads nowhere now, for something else. It is the root of the card after this.
    pub(crate) fn lend(&mut self) -> &mut [u8; LONGEST_PATH] {
        (self.length, self.root) = (0, Root::Card);
        &mut self.bytes
    }

    /// As the card has it.
    pub fn on_card(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }

    /// As the program calls it, in two parts.
    pub(crate) fn shown(&self) -> [&str; 2] {
        let path = self.on_card();
        match self.root {
            Root::Card => ["/ext", path],
            Root::Any => ["/any", path],
            Root::Internal => ["/int", path.strip_prefix(INTERNAL).unwrap_or(path)],
        }
    }

    /// Whether it is a whole place, such as `/ext`, and nothing in it.
    pub(crate) fn is_root(&self) -> bool {
        self.shown()[1].is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.length
    }

    fn add(&mut self, text: &str) -> Result<(), Failure> {
        let end = self.length + text.len();
        self.bytes.get_mut(self.length..end).ok_or(Failure::BadName)?.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }

    /// Goes into a folder, or to a file in it.
    pub(crate) fn push(&mut self, name: &str) -> Result<(), Failure> {
        let before = self.length;
        let result = self.add("/").and_then(|()| self.add(name));
        if result.is_err() {
            self.length = before;
        }
        result
    }

    /// Goes back to the folder that this is in.
    pub(crate) fn pop(&mut self) {
        self.length = self.bytes[..self.length].iter().rposition(|byte| *byte == b'/').unwrap_or(0);
    }

    /// Goes back to what it was when it was so long.
    pub(crate) fn cut(&mut self, length: usize) {
        self.length = self.length.min(length);
    }

    /// Becomes what `from` is after so many bytes, inside of what this was when it was so long.
    pub(crate) fn follow(&mut self, length: usize, from: &Self, after: usize) -> Result<(), Failure> {
        self.cut(length);
        self.add(from.on_card().get(after..).unwrap_or_default())
    }

    /// Puts a number after the name, before what says which kind of file it is, and in the place of the number that was
    /// put there before, if that is not 0.
    pub(crate) fn number(&mut self, before: u32, number: u32) -> Result<(), Failure> {
        let path = self.on_card();
        let name = path.rfind('/').map_or(0, |at| at + 1);
        let kind = path[name..].rfind('.').map_or(path.len(), |at| name + at);
        let end = if before == 0 { kind } else { kind - before.ilog10() as usize - 1 };
        let mut digits = [0; 10];
        let mut page = Page::new(&mut digits);
        page.number(number.into());
        let count = page.len();
        let length = self.length - kind + end + count;
        if length > LONGEST_PATH {
            return Err(Failure::BadName);
        }
        self.bytes.copy_within(kind..self.length, end + count);
        self.bytes[end..end + count].copy_from_slice(&digits[..count]);
        self.length = length;
        Ok(())
    }

    /// Whether `other` is in this folder. Large and small letters are the same.
    pub(crate) fn has_inside(&self, other: &Self) -> bool {
        let (own, other) = (self.on_card(), other.on_card());
        other.len() > own.len()
            && other.as_bytes()[own.len()] == b'/'
            && other.is_char_boundary(own.len())
            && own.chars().flat_map(char::to_uppercase).eq(other[..own.len()].chars().flat_map(char::to_uppercase))
    }

    /// Before something is put there. The folder of the old internal memory is made with the first that goes into it, and
    /// until then it only looks as if it was there.
    pub(crate) async fn prepare<B: Blocks>(&self, storage: &mut Storage<B>) -> Result<(), Failure> {
        if self.root == Root::Internal && storage.stat(INTERNAL).await == Err(Error::NotFound) {
            storage.make_folder(INTERNAL).await?;
        }
        Ok(())
    }

    fn is_internal_root(&self) -> bool {
        self.root == Root::Internal && self.is_root()
    }

    pub(crate) async fn stat<B: Blocks>(&self, storage: &mut Storage<B>) -> Result<Info, Error> {
        match storage.stat(self.on_card()).await {
            Err(Error::NotFound) if self.is_internal_root() => {
                Ok(Info { is_folder: true, is_read_only: false, is_hidden: false, size: 0, modified: Stamp::EARLIEST })
            }
            info => info,
        }
    }

    pub(crate) async fn list<B: Blocks>(
        &self,
        storage: &mut Storage<B>,
        from: Place,
        each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        match storage.list(self.on_card(), from, each).await {
            Err(Error::NotFound) if self.is_internal_root() => Ok(None),
            next => next,
        }
    }

    /// Goes to a file or folder of this folder, and says what it is and where the next one is. None at the end.
    pub(crate) async fn enter<B: Blocks>(
        &mut self,
        storage: &mut Storage<B>,
        from: Place,
    ) -> Result<Option<(Info, Option<Place>)>, Failure> {
        let is_internal_root = self.is_internal_root();
        let (own, spare) = self.bytes.split_at_mut(self.length);
        let own = str::from_utf8(own).unwrap_or_default();
        let mut found: Option<(Info, Option<usize>)> = None;
        let next = storage
            .list(own, from, &mut |entry| {
                if found.is_some() {
                    return ControlFlow::Break(());
                }
                let name = spare.split_first_mut().and_then(|(slash, rest)| {
                    *slash = b'/';
                    entry.name.text(rest).map(str::len)
                });
                found = Some((entry.info, name));
                ControlFlow::Continue(())
            })
            .await;
        let next = match next {
            Err(Error::NotFound) if is_internal_root => None,
            next => next?,
        };
        let Some((info, name)) = found else { return Ok(None) };
        self.length += 1 + name.ok_or(Failure::BadName)?;
        Ok(Some((info, next)))
    }
}
