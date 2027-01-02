// SPDX-License-Identifier: GPL-3.0-only

use core::ptr;

use oxiflipper_hash::Sha256;
use oxiflipper_packed::{Names, Pack, Rows};

/// Where the modules and the pieces are on the card. Each is there by its name, which ends with [`END`] or `.piece`.
pub const FOLDER: &str = "oxiflipper/parts";
/// How the name of a file with a module ends. The [`Manifest`] has all names without it.
pub const END: &str = ".mod";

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
    /// What each of these is called, in the same order.
    pub names: Names,
    /// The modules of each [`Group`], as [`Group::write`] has them.
    pub groups: Rows,
}

/// Modules that are known by their number: the parts of an area, or those with the commands of the cable.
pub struct Group {
    pub name: &'static str,
    /// The file of each, by its number.
    pub files: &'static [&'static str],
}

impl Group {
    /// The name, how many there are, and the place of each in the [`Manifest`], counted from the one before it. All are
    /// counted from 1, and one that was not made has 0.
    pub const fn write<const ROOM: usize>(&self, names: Names, to: &mut Pack<ROOM>) {
        to.text(self.name);
        to.count(self.files.len() as u32);
        let (mut before, mut at) = (0, 0);
        while at < self.files.len() {
            let place = place_of(names, self.files[at]);
            to.number(place - before);
            (before, at) = (place, at + 1);
        }
    }
}

const fn place_of(mut names: Names, file: &str) -> i32 {
    const fn is_start(name: &[u8], file: &[u8]) -> bool {
        let mut at = 0;
        while at < name.len() && at < file.len() && name[at] == file[at] {
            at += 1;
        }
        at == name.len() && file.len() == at + END.len()
    }
    let mut place = 1;
    while let Some(name) = names.pop() {
        if is_start(name.as_bytes(), file.as_bytes()) {
            return place;
        }
        place += 1;
    }
    0
}

/// One module. The file is a header, the image and the [moves](crate::Moves). What else the module needs in memory is not
/// in the file, because it starts as zeros.
///
/// The flash has one for each of some two hundred files, so it is as short as it can be, and the names are
/// [beside them](Manifest::names).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Listed {
    sum: Sum,
    lengths: Lengths,
}

/// The first half of a SHA-256. Nobody makes another file with the same one by chance, nor with all the computers there
/// are.
pub type Sum = [u8; 16];

/// What a [`Listed`] says of a file, in the bytes that it has for that. All in its file begins at a multiple of four bytes,
/// so what can be long counts those.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Lengths {
    image: u16,
    cold: u16,
    zeros: u16,
    moves: u16,
}

impl Lengths {
    const NONE: Self = Self { image: 0, cold: 0, zeros: 0, moves: 0 };

    /// From bytes. There is none for a file that this has no room for.
    ///
    /// `cold` is how much of the image, from its start, is only there for when something is wrong: its head, and the
    /// functions that are marked as cold. A panic is where one of them was called from.
    pub const fn new(image: usize, cold: u32, zeros: u32, moves: usize) -> Option<Self> {
        const fn short(length: usize) -> Option<u16> {
            if length <= u16::MAX as usize { Some(length as u16) } else { None }
        }
        if !(image.is_multiple_of(4) && zeros.is_multiple_of(4)) {
            return None;
        }
        match (short(image / 4), short(cold as usize), short(zeros as usize / 4), short(moves)) {
            (Some(image), Some(cold), Some(zeros), Some(moves)) => Some(Self { image, cold, zeros, moves }),
            _ => None,
        }
    }
}

impl Manifest {
    /// Of a firmware that was built without any.
    pub const NONE: Self =
        Self { build: Build([0; 16]), lent: &[], modules: &[], names: Names::NONE, groups: Rows::NONE };

    pub fn find(&self, name: &str) -> Option<&'static Listed> {
        self.modules.get(self.names.place(name)?)
    }

    /// The one with this number in a group.
    pub fn in_group(&self, group: &str, number: u8) -> Option<&'static Listed> {
        let mut groups = self.groups;
        while !groups.is_over() {
            let (is_it, count) = (groups.text() == group, groups.count());
            let mut place = 0;
            for at in 0..count {
                place += groups.number();
                if is_it && at == u32::from(number) {
                    return self.modules.get(usize::try_from(place - 1).ok()?);
                }
            }
        }
        None
    }

    /// What one of these is called. It is empty for any other.
    pub fn name(&self, listed: &'static Listed) -> &'static str {
        let place = self.modules.iter().position(|one| ptr::eq(one, listed));
        place.and_then(|place| self.names.get(place)).unwrap_or_default()
    }
}

/// What the flash has of a piece, which `cargo firmware` cut out of it.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Record {
    /// All of it, with its end.
    pub name: &'static str,
    /// All of its numbers are 0 until `cargo firmware` wrote them, and then nothing is loaded.
    pub listed: Listed,
    /// How many bytes the errand takes while it goes on.
    pub work: u32,
}

impl Record {
    pub const fn empty(name: &'static str) -> Self {
        Self { name, listed: Listed { sum: [0; 16], lengths: Lengths::NONE }, work: 0 }
    }

    /// What `cargo firmware` writes into the finished firmware behind the name, in the order of the fields.
    pub fn filled(hash: &[u8; 32], lengths: Lengths, work: u32) -> [u8; 28] {
        let Lengths { image, cold, zeros, moves } = lengths;
        let mut bytes = [0; 28];
        let (sum, numbers) = bytes.split_at_mut(size_of::<Sum>());
        sum.copy_from_slice(&Listed::sum(hash));
        let places = numbers.as_chunks_mut().0;
        places.iter_mut().zip([image, cold, zeros, moves]).for_each(|(place, number)| *place = number.to_le_bytes());
        numbers[size_of::<Lengths>()..].copy_from_slice(&work.to_le_bytes());
        bytes
    }

    /// The other way, for whoever counts what a finished firmware takes: how much memory the code needs, and how much the
    /// errand.
    pub fn sizes(filled: &[u8; 28]) -> (usize, usize) {
        let [.., image, _, zeros, _, low, high] = filled.as_chunks().0 else { return (0, 0) };
        let [image, zeros, low, high] =
            [image, zeros, low, high].map(|number| usize::from(u16::from_le_bytes(*number)));
        ((image + zeros) * 4, high << 16 | low)
    }
}

/// All that a firmware loads from the card. It is whole when each of these is there, exactly as it is listed.
#[derive(Clone, Copy, Debug)]
pub struct Needed {
    pub modules: &'static Manifest,
    pub pieces: &'static [Record],
}

impl Needed {
    /// Of a firmware that has everything in its flash.
    pub const NOTHING: Self = Self { modules: &Manifest::NONE, pieces: &[] };

    /// Each file, and the two halves of its name.
    pub fn files(&self) -> impl Iterator<Item = ([&'static str; 2], &'static Listed)> {
        let modules = self.modules.names.iter().map(|name| [name, END]).zip(self.modules.modules);
        modules.chain(self.pieces.iter().map(|piece| ([piece.name, ""], &piece.listed)))
    }
}

impl Listed {
    /// The hash is the SHA-256 of the whole file.
    pub const fn new(hash: &[u8; 32], lengths: Lengths) -> Self {
        Self { sum: Self::sum(hash), lengths }
    }

    /// What is kept of the hash of a file.
    pub const fn sum(hash: &[u8; 32]) -> Sum {
        let Some(sum) = hash.first_chunk() else { panic!("half of a sum is there") };
        *sum
    }

    /// Whether a file with this SHA-256 is the one that this firmware was made with.
    pub fn is(&self, hash: &[u8; 32]) -> bool {
        hash.starts_with(&self.sum)
    }

    /// How much of it there is in the file, before the [moves](Listed::moves). All of these are in bytes.
    pub const fn image(&self) -> usize {
        self.lengths.image as usize * 4
    }

    /// As [`Lengths::new`] has it.
    pub const fn cold(&self) -> u32 {
        self.lengths.cold as u32
    }

    pub const fn zeros(&self) -> usize {
        self.lengths.zeros as usize * 4
    }

    pub const fn moves(&self) -> usize {
        self.lengths.moves as usize
    }

    /// How long its file is.
    pub const fn size(&self) -> u64 {
        (HEADER + self.image() + self.moves()) as u64
    }

    /// How much memory it takes to load it.
    pub const fn room(&self) -> usize {
        self.image() + self.zeros()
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
