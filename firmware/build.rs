// SPDX-License-Identifier: GPL-3.0-only

//! Puts the map of the memory where the linker looks for it, and what `cargo modules` made where a program can include it.

use std::{env, error::Error, fmt::Write as _, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    // `cargo budget` says by how much a program is too big, and with the real map the linker would not make it.
    let is_measured = env::var_os("CARGO_FEATURE_EVERYTHING").is_some();
    let map = if is_measured { "measure.x" } else { "memory.x" };
    println!("cargo::rerun-if-changed={map}");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_MODULES");
    let folder = env::var("OUT_DIR")?;
    fs::copy(map, Path::new(&folder).join("memory.x"))?;
    println!("cargo::rustc-link-search={folder}");

    let modules = match env::var("OXIFLIPPER_MODULES") {
        Ok(folder) => modules(Path::new(&folder))?,
        // One that `cargo modules` did not build knows no module, so it refuses all of them.
        Err(_) => describe(&[0; 16], "", ""),
    };
    fs::write(Path::new(&folder).join("modules.rs"), modules)?;
    Ok(())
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
