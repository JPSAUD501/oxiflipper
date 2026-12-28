// SPDX-License-Identifier: GPL-3.0-only

//! Makes the files of a release of the firmware out of what is committed. It publishes nothing.
//!
//!     cargo release v0.1.0            into `target/releases/oxiflipper-0.1.0`
//!     cargo release v0.1.0 --twice    builds it again elsewhere, and fails when one byte is not the same
//!     cargo release HEAD --twice      a trial: any other revision has its commit in the names
//!
//! It builds in a copy of its own below `TMPDIR`, so what is not committed, and what was built before, is in none of it.

mod build;
mod notes;
mod origins;
mod sizes;

use std::{collections::BTreeMap, env, error::Error, fs, path::Path, process::ExitCode};

use build::{Place, Source};
use oxiflipper_hash::sha256;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
/// By their names.
type Files = BTreeMap<String, Vec<u8>>;

const SUMS: &str = "SHA256SUMS";

fn main() -> Result<ExitCode> {
    // The builds of a release call this program where they would call the compiler.
    if let Some(forgets) = env::var_os(build::FORGETS) {
        return build::compile(&forgets);
    }
    let arguments: Vec<_> = env::args().skip(1).collect();
    let (revision, is_twice) = match &arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [revision] if !revision.starts_with('-') => (*revision, false),
        [revision, "--twice"] if !revision.starts_with('-') => (*revision, true),
        _ => return Err("usage: cargo release TAG [--twice]".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/release")?;
    let source = Source::of(root, revision)?;
    let releases = root.join("target/releases");
    let name = source.name();

    let mut files = build::release(&source, &Place::here(&source)?)?;
    if is_twice {
        let others = build::release(&source, &Place::elsewhere(&source)?)?;
        let differences = differences(&files, &others);
        if !differences.is_empty() {
            // For whoever looks for the reason.
            write(&releases.join(format!("{name}.one")), &files)?;
            write(&releases.join(format!("{name}.other")), &others)?;
            eprintln!("Two builds of {} are not the same. Both are in {}.", source.commit, releases.display());
            differences.iter().for_each(|difference| eprintln!("  {difference}"));
            return Ok(ExitCode::FAILURE);
        }
        println!("Two builds are the same, byte for byte.");
    }

    // What is in the package is only compared by its own name. It goes out in the package.
    files.retain(|name, _| !name.contains('/'));
    let sums = files.iter().map(|(name, bytes)| format!("{}  {name}\n", hex(&sha256(&[bytes])))).collect::<String>();
    files.insert(SUMS.to_owned(), sums.into_bytes());
    let folder = releases.join(name);
    write(&folder, &files)?;
    for (name, bytes) in &files {
        println!("{name:36} {:9}", bytes.len());
    }
    println!("{}", folder.display());
    Ok(ExitCode::SUCCESS)
}

fn differences(one: &Files, other: &Files) -> Vec<String> {
    let names: std::collections::BTreeSet<_> = one.keys().chain(other.keys()).collect();
    let described = names.into_iter().filter_map(|name| match (one.get(name), other.get(name)) {
        (Some(one), Some(other)) if one == other => None,
        (Some(one), Some(other)) => {
            let equal = one.iter().zip(other).take_while(|(one, other)| one == other).count();
            Some(format!("{name}: {} and {} bytes, and they differ from byte {equal} on", one.len(), other.len()))
        }
        _ => Some(format!("{name}: only one of them has it")),
    });
    described.collect()
}

/// Whatever was in that folder goes.
fn write(folder: &Path, files: &Files) -> Result<()> {
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    for (name, bytes) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap_or(folder))?;
        fs::write(path, bytes)?;
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
