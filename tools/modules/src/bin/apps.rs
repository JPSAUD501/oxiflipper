// SPDX-License-Identifier: GPL-3.0-only

//! Makes the package of each app, for the folder `apps` of the SD card.
//!
//!     cargo apps                             only the packages, with what each takes
//!     cargo apps counter tetris              only these
//!     cargo apps --example app_test          also this, with the packages in it for a trial. What comes here is for
//!                                            `cargo build`
//!
//! They are in `target/apps`. An app goes wherever its license does, so the notice of one that follows somebody's source is
//! beside it.

use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use object::read::elf::ElfFile32;
use object::{Object, ObjectSection};
use oxiflipper_calls::{Card, DESK, VERSION};
use oxiflipper_hash::sha256;
use oxiflipper_pack::{Program, Workspace, run};
use oxiflipper_sandbox::{Head, Sizes};

/// Where the code and the data are linked. The two are far apart, because how far they are in memory depends on how large
/// they are, and only the second time says whether every address was found.
const LINKED: [[u32; 2]; 2] = [[0, 0x1000_0000], [0x2001_E008, 0x3004_7018]];
/// Where the app goes to see that the loader can move it.
const ELSEWHERE: u32 = 0x2001_E000;

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let mut only: Vec<String> = env::args().skip(1).collect();
    let more = only.split_off(only.iter().position(|word| word.starts_with('-')).unwrap_or(only.len()));
    let folder = workspace.root.join("target/apps");
    let link = |[code, data]: [u32; 2]| {
        let starts = [("_code", code), ("_data", data)];
        // The apps, and those that are only for a trial.
        let these: Vec<&str> = match &only[..] {
            [] => vec!["--bins", "--examples"],
            only => only.iter().flat_map(|name| ["--bin", name]).collect(),
        };
        workspace.link("oxiflipper-firmware-apps", "firmware/apps/app.x", &folder, &starts, &these)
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
        names.retain(|name| only.is_empty() || only.contains(name));
        names.sort();
        for name in names {
            let files = programs.each_ref().map(|folder| folder.join(among).join(&name));
            pack(&name, files.each_ref().map(|file| &**file), &folder).map_err(|why| format!("{name}: {why}"))?;
        }
    }

    if !more.is_empty() {
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_APPS", &folder).args(more))?;
    }
    Ok(())
}

fn pack(name: &str, [file, other]: [&Path; 2], folder: &Path) -> Result<(), Box<dyn Error>> {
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
    if said.id != name {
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
    let package = [&head.write()[..], &body].concat();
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
