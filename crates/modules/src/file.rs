// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::Sha256;

/// Where the modules are on the card. Each is there by its name, which ends with `.mod`.
pub const FOLDER: &str = "oxiflipper/parts";

/// How a module starts, whatever build it is of.
const MARK: [u8; 8] = *b"OXIFLIP\0";
/// The mark, the build, the version and two bytes that say nothing.
pub const HEADER: usize = MARK.len() + 16 + 8;
/// Where an image may start: at any multiple of this.
pub const ALIGN: usize = 8;

/// One run of the tool that makes the modules, in short. Two have the same when all their modules are the same, byte by
/// byte, and then it does not matter which one a file is from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Build(pub [u8; 16]);

impl Build {
    /// `hashes` are of what comes after the header, in the order of the [`Manifest`], and `lent` are the names of the
    /// functions that the firmware lends. A module only has their numbers, so with another list it is of another build.
    pub fn of<'a>(hashes: impl IntoIterator<Item = &'a [u8; 32]>, lent: impl IntoIterator<Item = &'a str>) -> Self {
        let mut all = Sha256::new();
        for name in lent {
            all.update(name.as_bytes());
            all.update(b"\n");
        }
        for hash in hashes {
            all.update(hash);
        }
        let mut short = [0; 16];
        short.copy_from_slice(&all.finish()[..16]);
        Self(short)
    }
}

/// The number of a version of the firmware: 1.2.3. Two builds can have the same.
pub type Version = [u16; 3];

/// What the firmware knows of the modules that were made with it. It is in flash, so the files on a card are compared
/// with it, and never the other way round.
#[derive(Clone, Copy, Debug)]
pub struct Manifest {
    pub build: Build,
    /// The addresses of the functions that the firmware lends, by the number that the modules have for them.
    pub lent: &'static [u32],
    pub modules: &'static [Listed],
}

/// One module. All lengths are in bytes. The file is a header, the image and the [moves](crate::Moves). What else the
/// module needs in memory is not in the file, because it starts as zeros.
///
/// `cargo cut` writes the numbers of a piece into the finished firmware, so they are in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Listed {
    pub name: &'static str,
    /// Of the whole file, by SHA-256.
    pub hash: [u8; 32],
    pub image: u32,
    /// How much of the image, from its start, is only there for when something is wrong: its head, and the functions that
    /// are marked as cold. A panic is where one of them was called from.
    pub cold: u32,
    pub zeros: u32,
    pub moves: u32,
}

impl Manifest {
    pub fn find(&self, name: &str) -> Option<&'static Listed> {
        self.modules.iter().find(|listed| listed.name == name)
    }
}

impl Listed {
    /// How much memory it takes to load it.
    pub const fn room(&self) -> usize {
        self.image as usize + self.zeros as usize
    }
}

pub fn header(build: Build, version: Version) -> [u8; HEADER] {
    let mut header = [0; HEADER];
    let (mark, rest) = header.split_at_mut(MARK.len());
    mark.copy_from_slice(&MARK);
    let (id, numbers) = rest.split_at_mut(build.0.len());
    id.copy_from_slice(&build.0);
    let places = numbers.as_chunks_mut().0;
    places.iter_mut().zip(version).for_each(|(place, number)| *place = number.to_le_bytes());
    header
}

/// The build and the version that a header names, when it is one.
pub fn origin(header: &[u8; HEADER]) -> Option<(Build, Version)> {
    let (id, numbers) = header.strip_prefix(&MARK)?.split_first_chunk()?;
    let [first, second, third, _] = numbers.as_chunks().0 else { return None };
    Some((Build(*id), [first, second, third].map(|number| u16::from_le_bytes(*number))))
}
