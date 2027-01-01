// SPDX-License-Identifier: GPL-3.0-only

//! Makes a whole update: the part that stays, the updater, the firmware behind it, and the files for the card. Among
//! those are the parts and the pieces of the firmware, which are not in its flash, with a list of them.
//!
//!     cargo bundle                    the firmware, with its parts and pieces, what is in `assets/card`, and the themes of ours
//!     cargo bundle --files FOLDER     also these, for the root of the card
//!                  --pictures FILE    a slideshow of Momentum's slideshow.py, for after the update
//!                  --example NAME     one of firmware/examples in the place of the firmware, for a trial of updates
//!
//! What is new in the version comes from `assets/news`. The package ends up in `target/bundle/oxiflipper-VERSION`, or that
//! of an example in `target/bundle/NAME`. Its folder goes to `update` on the card, and its `firmware.dfu` is also what a
//! computer writes to a device that has no way on by itself.
//!
//! Beside it, in the same name with `-programs`, is what `cargo crash` needs to say where in the source a crash of exactly
//! this package was. The two belong together, and nobody can make the second one again.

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
use oxiflipper_modules::FOLDER;
use oxiflipper_pack::{Pieces, TARGET, Workspace, list, run};
use oxiflipper_rescue::{PAGE, Page};

/// The list of the parts and the pieces, beside them. The firmware has its own, so this is for whoever looks at a package.
const LIST: &str = "list.txt";
/// Where the updater is loaded.
const MEMORY: u32 = 0x2000_0000;
/// The device has room for so many bytes of what is new.
const LONGEST_NEWS: usize = 1024;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let workspace = Workspace::find()?;
    let root = &workspace.root;
    let mut resources = read_folder(&root.join("assets/card"))?;
    for theme in oxiflipper_themes::find(&root.join("themes"))? {
        let packed = theme.pack_together()?.files.into_iter();
        resources.extend(packed.map(|(path, file)| (format!("asset_packs/{}/{path}", theme.name), file.bytes)));
    }
    let (mut pictures, mut example) = (None, None);
    for option in env::args().skip(1).collect::<Vec<_>>().chunks(2) {
        match option {
            [flag, folder] if flag == "--files" => resources.extend(read_folder(Path::new(folder))?),
            [flag, file] if flag == "--pictures" => pictures = Some(fs::read(file)?),
            [flag, name] if flag == "--example" => example = Some(name.clone()),
            _ => return Err("cargo bundle [--files FOLDER] [--pictures FILE] [--example NAME]".into()),
        }
    }

    if let Some(name) = resources.keys().find(|name| Path::new(name).starts_with(FOLDER)) {
        return Err(format!("{name} is where the parts of the firmware go").into());
    }

    // They come first, as the firmware only takes the parts that it was built with. Its pieces are made with it.
    let modules = workspace.parts()?;
    // Not where `cargo firmware` puts its own, which starts at the start of the flash.
    let target = root.join("target/bundle/build");
    let build = |mut cargo: Command, arguments: &[&str]| -> Result<()> {
        cargo.env("OXIFLIPPER_BEHIND_RESIDENT", "1").env("OXIFLIPPER_MODULES", workspace.parts_folder());
        // What is built on the way is the same as for `cargo firmware`, so it is there already.
        cargo.env("CARGO_BUILD_BUILD_DIR", root.join("target")).arg("--target-dir").arg(&target);
        run(cargo.args(arguments))
    };
    let mut rescue = workspace.cargo();
    rescue.args(["build", "--locked", "--target", TARGET, "--profile", "rescue"]);
    build(rescue, &["--package", "oxiflipper-firmware-rescue"])?;
    let (mut arguments, mut built) = (Vec::new(), "release/oxiflipper".to_owned());
    if let Some(name) = &example {
        arguments.extend(["--example", name]);
        built = format!("release/examples/{name}");
    }
    build(workspace.firmware(), &arguments)?;
    let program = |path: &str, base| Program::read(&target.join(TARGET).join(path), base);

    let resident = program("rescue/resident", Page::START)?;
    let loader = program("rescue/updater", MEMORY)?;
    let firmware = program(&built, Page::START + u32::from(Page::FIRMWARE) * PAGE as u32)?;
    for (name, program) in [("resident", &resident), ("updater", &loader), ("firmware", &firmware)] {
        println!("{name:10} {:7}", program.bytes.len());
    }

    let version = env!("CARGO_PKG_VERSION");
    let name = example.unwrap_or_else(|| format!("oxiflipper-{version}"));
    let folder = root.join("target/bundle").join(&name);
    let programs = empty(root.join("target/bundle").join(format!("{name}-programs")))?;
    for (name, path) in [("firmware", &*built), ("resident", "rescue/resident"), ("updater", "rescue/updater")] {
        fs::copy(target.join(TARGET).join(path), programs.join(name))?;
    }
    workspace.last_parts()?.keep(&modules, &programs)?;
    let pieces = Pieces::of(&target.join(TARGET).join(&built));
    let mut loaded = pieces.files(&fs::read(programs.join("firmware"))?)?;
    if !loaded.is_empty() {
        pieces.bring_to(&Pieces::of(&programs.join("firmware")))?;
    }

    loaded.extend(modules.all.into_iter().map(|part| (part.name, part.file)));
    let list = list(&loaded);
    print!("{list}");
    resources.insert(format!("{FOLDER}/{LIST}"), list.into_bytes());
    resources.extend(loaded.into_iter().map(|(name, file)| (format!("{FOLDER}/{name}"), file)));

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
        news: [Some(read_news(root, "en")?), Some(read_news(root, "pt")?)],
        pictures,
        // `cargo release` gives the date of the commit, so that the same one always makes the same package.
        time: match env::var("SOURCE_DATE_EPOCH") {
            Ok(time) => time.parse()?,
            Err(_) => SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        },
    };
    let folder = empty(folder)?;
    for (name, bytes) in parts.files() {
        println!("{name:20} {:7}", bytes.len());
        fs::write(folder.join(name), bytes)?;
    }
    println!("{}\n{}", folder.display(), programs.display());
    Ok(())
}

/// A new folder in the place of the one that was there.
fn empty(folder: PathBuf) -> Result<PathBuf> {
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn read_news(root: &Path, language: &str) -> Result<String> {
    let path = root.join(format!("assets/news/{language}.txt"));
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if text.trim().is_empty() || text.len() > LONGEST_NEWS {
        return Err(format!("{}: from 1 to {LONGEST_NEWS} bytes", path.display()).into());
    }
    Ok(text)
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
