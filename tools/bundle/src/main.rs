// SPDX-License-Identifier: GPL-3.0-only

//! Makes a whole update: the part that stays, the updater, the firmware behind it, and the files for the card.
//!
//!     cargo bundle                    what is in the flash, and what is in `assets/card`
//!     cargo bundle --files FOLDER     also these, for the root of the card
//!                  --news FOLDER      what is new, from the texts news.en.txt and news.pt.txt that are there
//!                  --pictures FILE    a slideshow of Momentum's slideshow.py, for after the update
//!
//! The package ends up in `target/bundle/oxiflipper-VERSION`. Its folder goes to `update` on the card, and its
//! `firmware.dfu` is also what a computer writes to a device that has no way on by itself.

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use object::{Object, ObjectSymbol, elf::PT_LOAD, read::elf::ElfFile32, read::elf::ProgramHeader};
use oxiflipper_bundle::{Parts, image, updater};
use oxiflipper_rescue::{PAGE, Page};

const TARGET: &str = "thumbv7em-none-eabihf";
/// Where the updater is loaded.
const MEMORY: u32 = 0x2000_0000;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/bundle")?;
    let mut resources = read_folder(&root.join("assets/card"))?;
    let (mut news, mut pictures) = ([None, None], None);
    for option in env::args().skip(1).collect::<Vec<_>>().chunks(2) {
        match option {
            [flag, folder] if flag == "--files" => resources.extend(read_folder(Path::new(folder))?),
            [flag, folder] if flag == "--news" => {
                let folder = Path::new(folder);
                news = [read_news(&folder.join("news.en.txt"))?, read_news(&folder.join("news.pt.txt"))?];
                if news == [None, None] {
                    return Err(format!("{} has no news.en.txt and no news.pt.txt", folder.display()).into());
                }
            }
            [flag, file] if flag == "--pictures" => pictures = Some(fs::read(file)?),
            _ => return Err("cargo bundle [--files FOLDER] [--news FOLDER] [--pictures FILE]".into()),
        }
    }

    // Not where `cargo firmware` puts its own, which starts at the start of the flash.
    let target = root.join("target/bundle/build");
    let build = |arguments: &[&str]| -> Result<()> {
        let status = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
            .current_dir(root)
            .env("OXIFLIPPER_BEHIND_RESIDENT", "1")
            .args(["build", "--locked", "--target", TARGET, "--target-dir"])
            .arg(&target)
            .args(arguments)
            .status()?;
        if status.success() { Ok(()) } else { Err(format!("cargo: {status}").into()) }
    };
    build(&["--profile", "rescue", "--package", "oxiflipper-firmware-rescue"])?;
    build(&["--release", "--package", "oxiflipper-firmware"])?;
    let program = |path: &str, base| Program::read(&target.join(TARGET).join(path), base);

    let resident = program("rescue/resident", Page::START)?;
    let loader = program("rescue/updater", MEMORY)?;
    let firmware = program("release/oxiflipper", Page::START + u32::from(Page::FIRMWARE) * PAGE as u32)?;
    for (name, program) in [("resident", &resident), ("updater", &loader), ("firmware", &firmware)] {
        println!("{name:10} {:7}", program.bytes.len());
    }

    let mut folders = BTreeMap::<&str, (usize, usize)>::new();
    for (path, bytes) in &resources {
        let (count, size) = folders.entry(path.rsplit_once('/').map_or("", |(folder, _)| folder)).or_default();
        *count += 1;
        *size += bytes.len();
    }
    for (folder, (count, size)) in &folders {
        println!("{folder:24} {count:4} files {size:8}");
    }
    let size: usize = resources.values().map(Vec::len).sum();
    println!("{:24} {:4} files {size:8}", "on the card", resources.len());

    let version = env!("CARGO_PKG_VERSION");
    let parts = Parts {
        info: format!("Oxiflipper {version}"),
        image: Some(image(&resident.bytes, &firmware.bytes)),
        updater: updater(&loader.bytes),
        resources: Some(resources),
        news,
        pictures,
        // `cargo release` gives the date of the commit, so that the same one always makes the same package.
        time: match env::var("SOURCE_DATE_EPOCH") {
            Ok(time) => time.parse()?,
            Err(_) => SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        },
    };
    let folder = root.join(format!("target/bundle/oxiflipper-{version}"));
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    for (name, bytes) in parts.files() {
        println!("{name:20} {:7}", bytes.len());
        fs::write(folder.join(name), bytes)?;
    }
    println!("{}", folder.display());
    Ok(())
}

/// A program as it lies in the flash or in the memory that it is loaded to.
struct Program {
    bytes: Vec<u8>,
}

impl Program {
    fn read(path: &Path, base: u32) -> Result<Self> {
        let data = fs::read(path)?;
        let file = ElfFile32::<object::Endianness>::parse(&*data)?;
        let endian = file.endian();
        let mut bytes = Vec::new();
        for header in file.elf_program_headers() {
            let part = header.data(endian, &*data).map_err(|()| "a part of the program is not in its file")?;
            // The linker also counts the first bytes of the file, which only say what is in it.
            if header.p_type(endian) != PT_LOAD || header.p_offset(endian) == 0 || part.is_empty() {
                continue;
            }
            let from =
                header.p_paddr(endian).checked_sub(base).ok_or("a part of the program is before its start")? as usize;
            bytes.resize(bytes.len().max(from + part.len()), 0xff);
            bytes[from..from + part.len()].copy_from_slice(part);
        }
        // The updater looks for its mark at this place, so all of them end there.
        let end = file.symbols().find(|symbol| symbol.name() == Ok("__veneer_limit")).ok_or("it has no end")?;
        let length = (end.address() as usize).checked_sub(base as usize).ok_or("it ends before its start")?;
        if length < bytes.len() {
            return Err(format!("{} goes on after its end", path.display()).into());
        }
        bytes.resize(length, 0xff);
        Ok(Self { bytes })
    }
}

/// The device shows the first so many bytes.
const NEWS: usize = 1024;

fn read_news(path: &Path) -> Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)?;
    if text.len() > NEWS {
        return Err(format!("{} has {} bytes, and the device shows {NEWS}", path.display(), text.len()).into());
    }
    Ok(Some(text))
}

/// All the files under a folder, by their paths from there.
fn read_folder(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let (mut files, mut folders) = (BTreeMap::new(), vec![PathBuf::new()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else {
                let name = path.iter().map(|part| part.to_str()).collect::<Option<Vec<_>>>();
                files.insert(name.ok_or("a name is not a text")?.join("/"), fs::read(entry.path())?);
            }
        }
    }
    Ok(files)
}
