// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_storage::Error;

const PATH: usize = 255;

/// A folder of the card that belongs to an area, such as `infrared`. It is part of the program, and never a text that
/// came from a person, a file or an agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Folder(&'static str);

/// Where something is inside of a [`Folder`]. There is no path to anything outside of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Path<'a> {
    folder: Folder,
    /// Empty for the folder itself.
    rest: &'a str,
}

impl Folder {
    /// The whole card, for whoever shows all files.
    pub const CARD: Self = Self("");

    /// Made in a `const`, so that one that makes no sense does not compile.
    pub const fn new(path: &'static str) -> Self {
        assert!(!path.is_empty() && is_inside(path.as_bytes()), "not a path of folders inside of the card");
        assert!(path.len() < Path::LONGEST, "too long");
        Self(path)
    }

    /// The folder itself.
    pub const fn itself(self) -> Path<'static> {
        Path { folder: self, rest: "" }
    }

    /// A place in this folder, by a text from anywhere. Folders are separated by `/`. One that leads out of here, such
    /// as `../`, is a [`Error::BadName`].
    #[inline(never)]
    pub const fn path(self, rest: &str) -> Result<Path<'_>, Error> {
        let path = Path { folder: self, rest };
        if is_inside(rest.as_bytes()) && path.length() <= Path::LONGEST { Ok(path) } else { Err(Error::BadName) }
    }

    /// This folder and those that it is in, from the outermost on.
    pub(crate) fn way(self) -> impl Iterator<Item = Self> {
        let ends = self.0.match_indices('/').map(|(at, _)| at).chain([self.0.len()]);
        ends.filter_map(move |end| self.0.get(..end)).filter(|folder| !folder.is_empty()).map(Self)
    }
}

impl<'a> Path<'a> {
    /// In bytes, with the folder. The programs that talk to the device cannot name a longer one.
    pub const LONGEST: usize = PATH;

    /// A path as a person and a program write it: "/ext/nfc/card.nfc", or "/ext" for the whole card. "/any" is an old
    /// name of the same.
    pub fn named(path: &'a str) -> Result<Self, Error> {
        let rest = ["/ext", "/any"].iter().find_map(|card| path.strip_prefix(card)).ok_or(Error::NotFound)?;
        match rest.strip_prefix('/') {
            Some(rest) => Folder::CARD.path(rest),
            None if rest.is_empty() => Ok(Folder::CARD.itself()),
            None => Err(Error::NotFound),
        }
    }

    pub const fn folder(self) -> Folder {
        self.folder
    }

    /// Without the folder.
    pub const fn rest(self) -> &'a str {
        self.rest
    }

    /// All of it, for who keeps it.
    pub fn text(self) -> Text<PATH> {
        let between = if self.folder.0.is_empty() || self.rest.is_empty() { "" } else { "/" };
        Text::from_format(format_args!("{}{between}{}", self.folder.0, self.rest))
    }

    const fn length(self) -> usize {
        let between = !self.folder.0.is_empty() && !self.rest.is_empty();
        self.folder.0.len() + between as usize + self.rest.len()
    }

    /// Writes it at the start of a buffer, and gives its length. All of them fit in [`Path::LONGEST`] bytes.
    pub(crate) fn write(self, into: &mut [u8]) -> usize {
        let between = if self.folder.0.is_empty() || self.rest.is_empty() { "" } else { "/" };
        let mut length = 0;
        for part in [self.folder.0, between, self.rest] {
            let end = length + part.len();
            if let Some(room) = into.get_mut(length..end) {
                room.copy_from_slice(part.as_bytes());
                length = end;
            }
        }
        length
    }
}

/// Whether a path has only names in it. An empty one is where it starts from.
const fn is_inside(path: &[u8]) -> bool {
    let mut at = 0;
    let mut start = 0;
    while at <= path.len() {
        if at == path.len() || path[at] == b'/' {
            let length = at - start;
            // What the names may have in them is for the card to say. These two are not names at all.
            let is_dots = matches!(length, 1 | 2) && path[start] == b'.' && path[at - 1] == b'.';
            if is_dots || length == 0 && !path.is_empty() {
                return false;
            }
            start = at + 1;
        } else if path[at] == 0 {
            return false;
        }
        at += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFRARED: Folder = Folder::new("infrared/assets");

    #[test]
    fn nothing_leads_out_of_a_folder() {
        for path in
            ["..", "../nfc/card.nfc", "tv/../../nfc", "tv/..", ".", "/nfc", "//", "/", "tv//lg.ir", "tv/", "a\0"]
        {
            assert_eq!(INFRARED.path(path), Err(Error::BadName), "{path:?}");
        }
        for path in ["tv.ir", "tv/lg.ir", "...", "..tv", "tv..", ".hidden", "a..b/c"] {
            assert!(INFRARED.path(path).is_ok(), "{path:?}");
        }
    }

    #[test]
    fn a_path_is_as_long_as_a_program_can_name() {
        let name = [b'a'; Path::LONGEST];
        let name = core::str::from_utf8(&name).expect("letters");
        let most = Path::LONGEST - "infrared/assets/".len();
        let mut room = [0; Path::LONGEST];
        assert_eq!(INFRARED.path(&name[..most]).expect("it fits").write(&mut room), Path::LONGEST);
        assert!(room.starts_with(b"infrared/assets/aaa"));
        assert_eq!(INFRARED.path(&name[..most + 1]), Err(Error::BadName));
    }
}
