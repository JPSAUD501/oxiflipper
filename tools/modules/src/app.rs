// SPDX-License-Identifier: GPL-3.0-only

//! The package of an app, from the program that cargo made of it.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use object::read::elf::ElfFile32;
use object::{Object, ObjectSection};
use oxiflipper_calls::{Card, DESK, VERSION};
use oxiflipper_hash::sha256;
use oxiflipper_sandbox::{Head, Sizes};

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

/// `files` is the same program from each folder of [`link_apps`], and `id` is what the app has to say that it is.
pub fn pack(id: &str, [file, other]: [&Path; 2]) -> Result<Packed, Box<dyn Error>> {
    let file = fs::read(file)?;
    let program = Program::read(&file, &LINKED[0])?;
    if program != Program::read(&fs::read(other)?, &LINKED[1])? {
        return Err("it is not the same when it is linked elsewhere".into());
    }
    let elf = ElfFile32::<object::Endianness>::parse(&*file)?;
    // These two are for here, and no part of the program.
    let section =
        |name| elf.section_by_name(name).ok_or("it was not made with `app!`")?.data().map_err(|why| why.to_string());
    let (length, card) = section(".card")?.split_first_chunk().ok_or("its card is empty")?;
    let card = card.get(..u16::from_le_bytes(*length).into()).ok_or("its card is cut")?;
    let said = Card::read(card).map_err(|_| "its card makes no sense")?;
    if said.id != id {
        return Err(format!("it says that it is {}", said.id).into());
    }
    let notice = section(".notice")?;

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
    let mut head = Head { calls: VERSION, card: card.len() as u16, sizes, hash: [0; 32] };
    let body =
        [card, &placed.image[..code.bytes.len()], &placed.image[places.desk.end as usize..], &placed.moves].concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    let ([runs, fixed, _], [.., starts_with]) = (code.sizes, data.sizes);
    Ok(Packed {
        package: [&head.write()[..], &body].concat(),
        notice: notice.to_vec(),
        code: [runs, fixed],
        data: [starts_with, data.zeros.into()],
        stack: places.stack.len(),
        memory: memory.size(),
    })
}
