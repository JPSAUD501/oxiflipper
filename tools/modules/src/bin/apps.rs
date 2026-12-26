// SPDX-License-Identifier: GPL-3.0-only

//! Makes the package of each app, for the folder `apps` of the SD card.
//!
//!     cargo apps                             only the packages, with what each takes
//!     cargo apps --example app_test          also this, with the packages in it for a trial. What comes here is for
//!                                            `cargo build`
//!
//! They are in `target/apps`. An app goes wherever its license does, so the notice of one that follows somebody's source is
//! beside it.

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use object::read::elf::ElfFile32;
use object::{Object, ObjectSection};
use oxiflipper_calls::{Card, DESK, VERSION};
use oxiflipper_hash::sha256;
use oxiflipper_pack::{Program, Workspace, run};
use oxiflipper_sandbox::{Head, List, Listed, Sizes};

/// Where the code and the data are linked. The two are far apart, because how far they are in memory depends on how large
/// they are, and only the second time says whether every address was found.
const LINKED: [[u32; 2]; 2] = [[0, 0x1000_0000], [0x2001_E008, 0x3004_7018]];
/// Where the app goes to see that the loader can move it.
const ELSEWHERE: u32 = 0x2001_E000;

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let folder = workspace.root.join("target/apps");
    let link = |[code, data]: [u32; 2]| {
        let starts = [("_code", code), ("_data", data)];
        // The apps, and those that are only for a trial.
        let all = ["--bins", "--examples"];
        workspace.link("oxiflipper-firmware-apps", "firmware/apps/app.x", &folder, &starts, &all)
    };
    let programs = [link(LINKED[0])?, link(LINKED[1])?];

    println!(
        "{:12} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}",
        "", "code", "fixed", "data", "zeros", "stack", "file", "memory"
    );
    for (sources, among) in [("src/bin", ""), ("examples", "examples")] {
        let mut names = Vec::new();
        for file in fs::read_dir(workspace.root.join("firmware/apps").join(sources))? {
            let path = file?.path();
            names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("an app has no name")?.to_owned());
        }
        names.sort();
        for name in names {
            let files = programs.each_ref().map(|folder| folder.join(among).join(&name));
            pack(&name, files.each_ref().map(|file| &**file), &folder).map_err(|why| format!("{name}: {why}"))?;
        }
    }

    let more: Vec<_> = env::args_os().skip(1).collect();
    if !more.is_empty() {
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_APPS", &folder).args(more))?;
    }
    Ok(())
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

fn pack(name: &str, [file, other]: [&Path; 2], folder: &Path) -> Result<(), Box<dyn Error>> {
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
    if said.id != name {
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
    let package = [&head.write()[..], &body, &files].concat();
    fs::write(folder.join(format!("{name}.oxi")), &package)?;
    if !notice.is_empty() {
        fs::write(folder.join(format!("{name}.txt")), notice)?;
    }
    let ([runs, fixed, _], [.., starts_with]) = (code.sizes, data.sizes);
    println!(
        "{name:12} {runs:7} {fixed:7} {starts_with:7} {:7} {:7} {:7} {:7}",
        data.zeros,
        places.stack.len(),
        package.len(),
        memory.size()
    );
    Ok(())
}
