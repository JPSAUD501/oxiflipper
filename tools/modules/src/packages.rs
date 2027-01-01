// SPDX-License-Identifier: GPL-3.0-only

//! The packages of the apps, for the folder `apps` of the SD card.
//!
//! The one list of the apps is that of `crates/apps`. An app goes wherever its license does, so the notice of one that
//! follows somebody's source is beside it.
//!
//! Nobody says how much stack an app gets, because it is counted in the instructions. What a function calls through a
//! pointer is not to be seen there, so [`SCREEN`] and [`SPARE`] are for that.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
};

use object::{Object, ObjectSection, read::elf::ElfFile32};
use oxiflipper_calls::{Card, DESK, VERSION};
use oxiflipper_hash::sha256;
use oxiflipper_sandbox::{Head, List, Listed, Sizes};

use crate::{
    Program, SMALL, TARGET, Workspace, built,
    linker::{Linker, names},
    run,
    stack::Stack,
    write,
};

const PACKAGE: &str = "oxiflipper-firmware-apps";
/// How an app is linked. It goes with this program, so an app outside of this repository needs no copy.
const SCRIPT: &str = include_str!("../../../firmware/program/app.x");
/// How the name of the first instruction of an app ends, and that of nothing else in a library.
const END: &str = ".app";
/// Where the code and the data are linked. The two are far apart, because how far they are in memory depends on how large
/// they are, and only the second time says whether every address was found.
const LINKED: [[u32; 2]; 2] = [[0, 0x1000_0000], [0x2001_E008, 0x3004_7018]];
/// Where the app goes to see that the loader can move it.
const ELSEWHERE: u32 = 0x2001_E000;

/// The app that is up to no good.
const HOSTILE: &str = "hostile";
/// What an example of the firmware opens in the emulator.
struct Trial {
    example: &'static str,
    /// These are only for it, and never for the card of a person.
    own: &'static [&'static str],
    /// These are among the ones that a person has.
    others: &'static [&'static str],
}
/// Each gets no more than it opens, because all of it goes into the flash with the example.
const TRIALS: [Trial; 7] = [
    Trial { example: "air_test", own: &["radios"], others: &[] },
    Trial { example: "app_cards_test", own: &["cards", "contacts", "hostile_cards"], others: &[] },
    Trial {
        example: "app_nfc_test",
        own: &["nfc_desfire", "nfc_felica", "nfc_hostile", "nfc_own_reader", "nfc_slix", "nfc_type4", "nfc_ultralight"],
        others: &[],
    },
    Trial { example: "app_secrets_test", own: &["locker"], others: &[] },
    // Of each kind of app one.
    Trial { example: "app_test", own: &[HOSTILE], others: &["barcode_app", "counter", "qrcode", "tetris"] },
    Trial { example: "mods_test", own: &[HOSTILE], others: &[] },
    Trial { example: "wires_test", own: &["greedy", "rows", "wires"], others: &[] },
];
/// How many functions that are only called through a pointer can be on the stack at a time. A screen goes through two: the
/// one that it is given to, and the drawing or the row that is in it. Whichever is the deepest one counts this often.
const SCREEN: u64 = 2;
/// Over what is counted: the 108 bytes that the core leaves there when an interrupt comes, and small things that are called
/// through a third pointer, such as a number that is put into a text. When all scenes of all apps ran on an emulated core,
/// even the one that came closest stayed 752 bytes under the count without this.
const SPARE: u64 = 1_024;

/// What an app takes, in bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Package {
    pub id: String,
    pub code: u32,
    /// What never changes: tables, words and pictures.
    pub constants: u32,
    /// What it keeps, with what starts with a value.
    pub state: u32,
    /// What `App::ROOM` asks for.
    pub room: u32,
    /// What it gets, with what the protection of the memory cannot take away from it.
    pub stack: u32,
    /// All that is in memory while it is open, with the desk and the gaps.
    pub memory: u32,
    /// Of the file on the card.
    pub file: u32,
    /// There is a text beside it, which has to go wherever the app goes.
    pub has_notice: bool,
}

/// What cargo makes a static library of.
struct Library<'a> {
    package: &'a str,
    profile: &'a str,
    /// It is this example of the package, and not its library.
    example: Option<&'a str>,
    part: &'a [&'a str],
    /// Only these of its apps, when there is one.
    only: &'a [String],
}

impl Workspace {
    /// Where [`Workspace::packages`] puts the files.
    pub fn packages_folder(&self) -> PathBuf {
        self.root.join("target/apps")
    }

    /// The program that a package was made of.
    pub fn program_of_package(&self, name: &str) -> PathBuf {
        self.packages_folder().join("at-0").join(name)
    }

    /// Makes the packages of these apps, or of all when none is named.
    pub fn packages(&self, only: &[String]) -> Result<Vec<Package>, Box<dyn Error>> {
        let (part, folder) = (["--features", "every"], self.packages_folder());
        self.packages_of(&Library { package: PACKAGE, profile: "apps", example: None, part: &part, only }, &folder)
    }

    /// Makes the package of an app of somebody else, which is the library of this package.
    pub fn package_of(&self, package: &str, folder: &Path) -> Result<Package, Box<dyn Error>> {
        let library = Library { package, profile: "release", example: None, part: &[], only: &[] };
        let made: [Package; 1] =
            self.packages_of(&library, folder)?.try_into().map_err(|_| "its library has to have one `app!`")?;
        let [made] = made;
        if made.id != package {
            return Err(format!("it says that it is {}", made.id).into());
        }
        Ok(made)
    }

    /// Makes a folder with only the packages that this example of the firmware opens. Each example has a folder of its own, so
    /// that nothing of another one is in it.
    pub fn trial(&self, example: &str) -> Result<PathBuf, Box<dyn Error>> {
        let trial = TRIALS.iter().find(|trial| trial.example == example);
        let trial = trial.ok_or_else(|| format!("no packages are listed for the example {example}"))?;
        let (all, folder) = (self.packages_folder(), self.packages_folder().join("trial").join(example));
        for name in trial.own {
            let own = Library { package: PACKAGE, profile: "apps", example: Some(name), part: &[], only: &[] };
            self.packages_of(&own, &folder)?;
        }
        for file in trial.others.iter().map(|id| format!("{id}.oxi")) {
            write(&folder.join(&file), &fs::read(all.join(&file))?)?;
        }
        Ok(folder)
    }

    /// Makes those that this part of the package has. What is the same as the last time is not written again, so whoever
    /// needs it is not built again.
    fn packages_of(&self, library: &Library<'_>, folder: &Path) -> Result<Vec<Package>, Box<dyn Error>> {
        let Library { package, profile, example, part, only } = library;
        let build = if self.is_ours { self.packages_folder() } else { folder.to_owned() }.join("build");
        let mut cargo = self.cargo();
        cargo.args(["rustc", "--profile", profile, "--target", TARGET, "--package", package]);
        if self.is_ours {
            cargo.arg("--locked");
        }
        match example {
            Some(name) => cargo.args(["--example", name]),
            None => cargo.args(["--lib", "--crate-type", "staticlib"]),
        };
        cargo.arg("--target-dir").arg(&build).args(*part);
        // These take the place of the ones in .cargo/config.toml, which are for the firmware.
        let flags = SMALL.map(|name| format!("--cfg={name}")).join("\x1f");
        run(cargo.env("CARGO_ENCODED_RUSTFLAGS", flags))?;

        let build = build.join(TARGET).join(profile);
        let library = match example {
            Some(name) => build.join(format!("examples/lib{name}.a")),
            None => build.join(format!("lib{}.a", package.replace('-', "_"))),
        };
        let linker = Linker::find(self, SCRIPT)?;
        let mut packages = Vec::new();
        let pack = |name: &String| {
            let files = LINKED.map(|at| (at, folder.join(format!("at-{:x}", at[0])).join(name)));
            let link = |([code, data], into): &([u32; 2], PathBuf)| {
                linker.link(name, &library, &[("_code", *code), ("_data", *data)], into, &[])
            };
            let made = files.iter().try_for_each(link).and_then(|()| {
                let files = files.each_ref().map(|(_, file)| &**file);
                pack(&self.root, files, folder)
            });
            made.map_err(|why| format!("{name}: {why}"))
        };
        let mut names = names(&fs::read(&library)?, END)?;
        let is_one = |name: &str, id: &str| name.trim_start_matches("oxiflipper_") == id;
        if let Some(id) = only.iter().find(|id| !names.iter().any(|name| is_one(name, id))) {
            return Err(format!("there is no app {id}").into());
        }
        names.retain(|name| only.is_empty() || only.iter().any(|id| is_one(name, id)));
        // As many at a time as this computer can work on.
        let many = thread::available_parallelism()?.get();
        for some in names.chunks(many) {
            let made: Result<Vec<_>, String> = thread::scope(|scope| {
                let threads: Vec<_> = some.iter().map(|name| scope.spawn(|| pack(name))).collect();
                let ends = threads.into_iter().map(|thread| thread.join().map_err(|_| "it was not made to its end")?);
                ends.collect()
            });
            packages.extend(made?);
        }
        packages.sort_by(|one, other| one.id.cmp(&other.id));
        Ok(packages)
    }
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

fn pack(root: &Path, [file, other]: [&Path; 2], folder: &Path) -> Result<Package, Box<dyn Error>> {
    let file = fs::read(file)?;
    let program = Program::read(&file, &LINKED[0])?;
    if program != Program::read(&fs::read(other)?, &LINKED[1])? {
        return Err("it is not the same when it is linked elsewhere".into());
    }
    let elf = ElfFile32::<object::Endianness>::parse(&*file)?;
    // These are for here, and no part of the program.
    let section =
        |name| elf.section_by_name(name).ok_or("it was not made with `app!`")?.data().map_err(|why| why.to_string());
    let (length, card) = section(".card")?.split_first_chunk().ok_or("its card is empty")?;
    let card = card.get(..u16::from_le_bytes(*length).into()).ok_or("its card is cut")?;
    let id = Card::read(card).map_err(|_| "its card makes no sense")?.id.to_owned();
    let notice = section(".notice")?;
    let (list, files) = shipped(section(".files")?)?;

    let [code, data] = &program.pieces[..] else { return Err("it has other pieces".into()) };
    let stack = stack_of(&id, &built::Program::read(&file, root)?)?;
    if data.room != DESK as u32 {
        return Err("its desk is not where the stack ends".into());
    }
    let sizes =
        Sizes { code: code.bytes.len() as u32, stack, data: data.bytes.len() as u32, zeros: data.zeros, moves: 0 };
    let (places, memory) = sizes.place().ok_or("it does not fit in any memory")?;
    // What the protection cannot leave out is the stack's, and the stack has no address in the program.
    let starts = [0, places.desk.start];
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
    write(&folder.join(format!("{id}.oxi")), &package)?;
    if !notice.is_empty() {
        write(&folder.join(format!("{id}.txt")), notice)?;
    }
    let ([code, constants, _], [.., starts_with]) = (code.sizes, data.sizes);
    let room = elf.section_by_name(".room").map_or(0, |section| section.size());
    Ok(Package {
        id,
        code: code as u32,
        constants: constants as u32,
        state: (starts_with + u64::from(data.zeros) - room) as u32,
        room: room as u32,
        stack: places.stack.len() as u32,
        memory: memory.size() as u32,
        file: package.len() as u32,
        has_notice: !notice.is_empty(),
    })
}

/// How much stack the app gets.
fn stack_of(id: &str, program: &built::Program) -> Result<u32, Box<dyn Error>> {
    if id == HOSTILE {
        // It fills its stack on purpose, so there is nothing to count.
        return Ok(8_192);
    }
    let is_panic = |function: &built::Function| function.name.ends_with("core::panicking::panic_fmt");
    let is_start = |function: &built::Function| function.name.ends_with(END);
    let stack = Stack::of(program, is_panic);
    let deepest = |is_one: &dyn Fn(&built::Function) -> bool| {
        let depths =
            program.functions.iter().filter(|function| is_one(function)).map(|one| stack.from(one.address).bytes);
        depths.max()
    };
    let start = deepest(&is_start).ok_or("it has no start")?;
    let pointed = deepest(&|function| !stack.is_called(function.address) && !is_start(function)).unwrap_or(0);
    // A panic is at the deepest place.
    let panic = deepest(&is_panic).unwrap_or(0);
    Ok(u32::try_from(start + SCREEN * pointed + panic + SPARE)?.next_multiple_of(8))
}
