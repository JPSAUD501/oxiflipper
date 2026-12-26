// SPDX-License-Identifier: GPL-3.0-only

//! Puts `memory.x` where the linker looks for it, with the start that `cargo bundle` asks for, and what `cargo modules`
//! and `cargo apps` made where a program can include it.

use std::{env, error::Error, fmt::Write as _, fs, path::Path};

use oxiflipper_rescue::{PAGE, Page};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=memory.x");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_MODULES");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_BEHIND_RESIDENT");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_NO_STORE");
    let folder = env::var("OUT_DIR")?;
    fs::write(Path::new(&folder).join("memory.x"), memory()?)?;
    println!("cargo::rustc-link-search={folder}");

    let modules = match env::var("OXIFLIPPER_MODULES") {
        Ok(folder) => modules(Path::new(&folder))?,
        // One that `cargo modules` did not build knows no module, so it refuses all of them.
        Err(_) => describe(&[0; 16], "", ""),
    };
    fs::write(Path::new(&folder).join("modules.rs"), modules)?;

    println!("cargo::rerun-if-env-changed=OXIFLIPPER_APPS");
    let packages = env::var("OXIFLIPPER_APPS").map_or(Ok(String::new()), |folder| packages(Path::new(&folder)))?;
    fs::write(Path::new(&folder).join("packages.rs"), format!("pub static FILES: &[(&str, &[u8])] = &[{packages}];"))?;
    Ok(())
}

/// On its own, a firmware starts where the chip does. That is what the emulator and a probe need.
///
/// A trial of a whole area with its jobs, which come from the SD card on a device, can be too large. One that keeps nothing
/// may have the pages of what is kept too, which makes it one for the emulator only.
fn memory() -> Result<String, Box<dyn Error>> {
    const FIRST: &str = "FLASH : ORIGIN = 0x08000000,";
    const BEHIND_RESIDENT: &str = "FLASH : ORIGIN = 0x08008000,";
    const WITH_STORE: &str = "0x08000000, LENGTH = 784K";
    const WITHOUT_STORE: &str = "0x08000000, LENGTH = 860K";
    const ENDS_BEFORE: &str = "LENGTH(FLASH) <= _theme_start";
    const ENDS_WITH_IT: &str = "LENGTH(FLASH) <= _store_end";
    let memory = fs::read_to_string("memory.x")?;
    if ![FIRST, WITH_STORE, ENDS_BEFORE].iter().all(|words| memory.contains(words)) {
        return Err("memory.x has the flash in other places than build.rs".into());
    }
    // An update leaves these pages alone, and the next firmware looks for them in the same place.
    for (name, pages) in [("THEME", Page::THEME), ("STORE", Page::STORE)] {
        let start = Page::START as usize + usize::from(pages.start) * PAGE;
        let border = format!("{name} : ORIGIN = {start:#010X}, LENGTH = {}K", pages.len() * PAGE / 1024);
        if !memory.contains(&border) {
            return Err(format!("memory.x and crates/rescue do not agree: there is no {border}").into());
        }
    }
    let is_given = |name| env::var_os(name).is_some();
    Ok(match (is_given("OXIFLIPPER_BEHIND_RESIDENT"), is_given("OXIFLIPPER_NO_STORE")) {
        (true, _) => memory.replace(FIRST, BEHIND_RESIDENT),
        (false, true) => memory.replace(WITH_STORE, WITHOUT_STORE).replace(ENDS_BEFORE, ENDS_WITH_IT),
        (false, false) => memory,
    })
}

fn modules(folder: &Path) -> Result<String, Box<dyn Error>> {
    let manifest = folder.join("manifest");
    println!("cargo::rerun-if-changed={}", manifest.display());
    let (mut build, mut listed, mut files) = (Vec::new(), String::new(), String::new());
    for line in fs::read_to_string(&manifest)?.lines() {
        match line.split(' ').collect::<Vec<_>>()[..] {
            ["build", id] => build = bytes(id)?,
            ["module", name, hash, image, zeros, moves] => {
                let hash = bytes(hash)?;
                write!(
                    listed,
                    "oxiflipper_modules::Listed {{ name: {name:?}, hash: {hash:?}, image: {image}, zeros: {zeros}, moves: {moves} }},"
                )?;
                write!(files, "({name:?}, include_bytes!({:?})),", folder.join(format!("{name}.mod")))?;
            }
            _ => return Err(format!("{} has a line that is not known: {line}", manifest.display()).into()),
        }
    }
    Ok(describe(&build, &listed, &files))
}

/// Of each app, for a test that has no card.
fn packages(folder: &Path) -> Result<String, Box<dyn Error>> {
    let mut files = String::new();
    for file in fs::read_dir(folder)? {
        let path = file?.path();
        if let (Some("oxi"), Some(name)) = (path.extension().and_then(|end| end.to_str()), path.file_stem()) {
            println!("cargo::rerun-if-changed={}", path.display());
            write!(files, "({name:?}, include_bytes!({path:?})),")?;
        }
    }
    Ok(files)
}

fn describe(build: &[u8], listed: &str, files: &str) -> String {
    format!(
        "use oxiflipper_modules::{{Build, Manifest}};
         pub static MANIFEST: Manifest = Manifest {{ build: Build({build:?}), modules: &[{listed}] }};
         /// The files themselves, for a test that has no card.
         pub static FILES: &[(&str, &[u8])] = &[{files}];"
    )
}

fn bytes(hex: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let pairs = (0..hex.len()).step_by(2);
    pairs.map(|at| Ok(u8::from_str_radix(hex.get(at..at + 2).ok_or("half a byte")?, 16)?)).collect()
}
