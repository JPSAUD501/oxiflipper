// SPDX-License-Identifier: GPL-3.0-only

//! The package of an app, from the program that cargo made of it.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use object::read::elf::ElfFile32;
use object::{Object, ObjectSection};
use oxiflipper_calls::{Card, DESK, VERSION};
use oxiflipper_hash::sha256;
use oxiflipper_sandbox::{Head, List, Listed, Sizes};

use crate::{Program, Workspace};

/// How an app is linked. It goes with this program, so an app outside of this repository needs no copy.
const SCRIPT: &str = include_str!("../../../firmware/program/app.x");
/// Where the code and the data are linked. The two are far apart, because how far they are in memory depends on how large
/// they are, and only the second time says whether every address was found.
const LINKED: [[u32; 2]; 2] = [[0, 0x1000_0000], [0x2001_E008, 0x3004_7018]];
/// Where the app goes to see that the loader can move it.
const ELSEWHERE: u32 = 0x2001_E000;

/// A package, and what it takes, in bytes.
pub struct Packed {
    pub package: Vec<u8>,
    /// What has to go wherever the app goes, when it follows somebody's source.
    pub notice: Vec<u8>,
    /// What runs, and what never changes.
    pub code: [u64; 2],
    /// What starts with a value, and what starts as zeros.
    pub data: [u64; 2],
    pub stack: usize,
    /// All that it has while it is open.
    pub memory: usize,
}

/// Links these programs of a package at the two places that [`pack`] compares. Gives the folder of each.
pub fn link_apps(
    workspace: &Workspace,
    package: &str,
    into: &Path,
    these: &[&str],
) -> Result<[PathBuf; 2], Box<dyn Error>> {
    fs::create_dir_all(into)?;
    let script = into.join("app.x");
    fs::write(&script, SCRIPT)?;
    let link =
        |[code, data]: [u32; 2]| workspace.link(package, &script, into, &[("_code", code), ("_data", data)], these);
    Ok([link(LINKED[0])?, link(LINKED[1])?])
}

/// The list of the files that come with an app, as the firmware reads it, and all that is in them. Both are empty when there
/// are none.
fn shipped(section: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Box<dyn Error>> {
    const CUT: &str = "its files are cut";
    let mut rest = section;
    let mut take = |count: usize| {
        let (taken, left) = rest.split_at_checked(count).ok_or(CUT)?;
        rest = left;
        Ok::<_, &str>(taken)
    };
    // By their names, so that all of one folder come one after the other.
    let mut files = BTreeMap::new();
    let mut at = 0;
    while at < section.len() {
        let mut size = || Ok::<_, Box<dyn Error>>(u32::from_le_bytes(take(4)?.try_into()?) as usize);
        let (name, bytes) = (size()?, size()?);
        at += 8 + name + bytes;
        let (name, bytes) = (str::from_utf8(take(name)?)?, take(bytes)?);
        if !name.split('/').all(is_plain) {
            return Err(format!("{name} is not the name of a file").into());
        }
        if files.insert(name.to_lowercase(), (name, bytes)).is_some() {
            return Err(format!("{name} is there twice").into());
        }
    }
    if files.is_empty() {
        return Ok(Default::default());
    }
    let all: Vec<u8> = files.values().flat_map(|(_, bytes)| *bytes).copied().collect();
    let mut list = List { bytes: u32::try_from(all.len())?, hash: sha256(&[&all]) }.write().to_vec();
    for (name, bytes) in files.values() {
        let mut entry = [0; 512];
        let length = Listed { name, bytes: bytes.len() as u32 }.write(&mut entry);
        list.extend(&entry[..length.ok_or_else(|| format!("{name} is too long"))?]);
    }
    Ok((list, all))
}

/// Whether any card and any computer can have a file or a folder with this name.
fn is_plain(name: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "_- .".contains(letter);
    !name.is_empty() && name.chars().all(is_letter) && !name.starts_with('.') && !name.ends_with(['.', ' '])
}

/// `files` is the same program from each folder of [`link_apps`], and `id` is what the app has to say that it is.
pub fn pack(id: &str, [file, other]: [&Path; 2]) -> Result<Packed, Box<dyn Error>> {
    let file = fs::read(file)?;
    let program = Program::read(&file, &LINKED[0])?;
    if program != Program::read(&fs::read(other)?, &LINKED[1])? {
        return Err("it is not the same when it is linked elsewhere".into());
    }
    let elf = ElfFile32::<object::Endianness>::parse(&*file)?;
    // These three are for here, and no part of the program.
    let section =
        |name| elf.section_by_name(name).ok_or("it was not made with `app!`")?.data().map_err(|why| why.to_string());
    let (length, card) = section(".card")?.split_first_chunk().ok_or("its card is empty")?;
    let card = card.get(..u16::from_le_bytes(*length).into()).ok_or("its card is cut")?;
    let said = Card::read(card).map_err(|_| "its card makes no sense")?;
    if said.id != id {
        return Err(format!("it says that it is {}", said.id).into());
    }
    let notice = section(".notice")?;
    let (list, files) = shipped(section(".files")?)?;

    let [code, data] = &program.pieces[..] else { return Err("it has other pieces".into()) };
    let sizes = Sizes {
        code: code.bytes.len() as u32,
        stack: data.room - DESK as u32,
        data: data.bytes.len() as u32,
        zeros: data.zeros,
        moves: 0,
    };
    let (places, memory) = sizes.place().ok_or("it does not fit in any memory")?;
    // What the protection cannot leave out is the stack's, so its lowest part has no address in the program.
    let starts = [0, places.desk.end - data.room];
    let placed = program.place(&starts, 0)?;
    if placed.moved(ELSEWHERE)? != program.place(&starts, ELSEWHERE)?.image {
        return Err("it is not what the linker makes of it when it is moved".into());
    }

    let sizes = Sizes { moves: placed.moves.len() as u32, ..sizes };
    let mut head = Head { calls: VERSION, card: card.len() as u16, sizes, list: list.len() as u32, hash: [0; 32] };
    let body =
        [card, &placed.image[..code.bytes.len()], &placed.image[places.desk.end as usize..], &placed.moves, &list]
            .concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    let ([runs, fixed, _], [.., starts_with]) = (code.sizes, data.sizes);
    Ok(Packed {
        package: [&head.write()[..], &body, &files].concat(),
        notice: notice.to_vec(),
        code: [runs, fixed],
        data: [starts_with, data.zeros.into()],
        stack: places.stack.len(),
        memory: memory.size(),
    })
}
