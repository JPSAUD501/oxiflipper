// SPDX-License-Identifier: GPL-3.0-only

//! Puts `memory.x` where the linker looks for it, with the start that `cargo bundle` asks for, and what `cargo modules`
//! and `cargo apps` made where a program can include it. Beside them goes which commit this is.

use std::{
    env,
    error::Error,
    fmt::Write as _,
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=memory.x");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_MODULES");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_BEHIND_RESIDENT");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_BORDER");
    let folder = env::var("OUT_DIR")?;
    fs::write(Path::new(&folder).join("memory.x"), memory()?)?;
    println!("cargo::rustc-link-search={folder}");

    fs::write(Path::new(&folder).join("built.rs"), built()?)?;

    let modules = match env::var("OXIFLIPPER_MODULES") {
        Ok(folder) => modules(Path::new(&folder))?,
        // One that `cargo modules` did not build knows no module, so it refuses all of them.
        Err(_) => describe(&[0; 16], "", ""),
    };
    fs::write(Path::new(&folder).join("modules.rs"), modules)?;

    tell_where_it_comes_from();

    println!("cargo::rerun-if-env-changed=OXIFLIPPER_APPS");
    let packages = env::var("OXIFLIPPER_APPS").map_or(Ok(String::new()), |folder| packages(Path::new(&folder)))?;
    fs::write(Path::new(&folder).join("packages.rs"), format!("pub static FILES: &[(&str, &[u8])] = &[{packages}];"))?;
    Ok(())
}

/// A copy without its history says that it does not know.
fn tell_where_it_comes_from() {
    let ask = |words: &[&str]| {
        let answer = Command::new("git").args(words).output().ok().filter(|answer| answer.status.success())?;
        Some(String::from_utf8(answer.stdout).ok()?.trim().to_owned())
    };
    // With these it runs again after a commit and after a change, and not each time.
    for file in ["HEAD", "logs/HEAD", "index"] {
        if let Some(path) = ask(&["rev-parse", "--git-path", file]).filter(|path| Path::new(path).exists()) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    for folder in ["src", "../crates", "../areas", "../protocols", "../Cargo.lock"] {
        println!("cargo::rerun-if-changed={folder}");
    }
    let is_dirty = ask(&["status", "--porcelain", "--untracked-files=no"]).is_none_or(|changes| !changes.is_empty());
    println!("cargo::rustc-env=OXIFLIPPER_DIRTY={}", if is_dirty { "yes" } else { "no" });
    for (name, words) in [
        ("COMMIT", &["rev-parse", "--short=8", "HEAD"][..]),
        ("BRANCH", &["rev-parse", "--abbrev-ref", "HEAD"]),
        ("COUNT", &["rev-list", "--count", "HEAD"]),
        // Of the commit and not of today, so that the same source always makes the same firmware.
        ("DATE", &["log", "-1", "--format=%cd", "--date=format:%d-%m-%Y"]),
    ] {
        println!("cargo::rustc-env=OXIFLIPPER_{name}={}", ask(words).as_deref().unwrap_or("unknown"));
    }
}

/// The commit that the person sees, and when it was made, so that two builds of one commit are the same. Who builds without
/// git says both from outside.
fn built() -> Result<String, Box<dyn Error>> {
    const COMMIT: &str = "OXIFLIPPER_COMMIT";
    /// The name that tools which build the same thing twice agreed on, in seconds since 1970.
    const DATE: &str = "SOURCE_DATE_EPOCH";
    const UNTIL_2000: u64 = 946_684_800;
    println!("cargo::rerun-if-env-changed={COMMIT}");
    println!("cargo::rerun-if-env-changed={DATE}");
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={log}");
    }
    let commit = env::var(COMMIT).ok().or_else(|| {
        let branch = git(&["branch", "--show-current"]).unwrap_or_default();
        git(&["rev-parse", "--short", "HEAD"]).map(|number| format!("{number} {branch}").trim_end().to_owned())
    });
    let seconds = match env::var(DATE).ok().or_else(|| git(&["log", "-1", "--format=%ct"])) {
        Some(seconds) => seconds.parse()?,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };
    let since_2000 = u32::try_from(seconds.saturating_sub(UNTIL_2000))?;
    let commit = commit.unwrap_or_default();
    Ok(format!("pub const COMMIT: &str = {commit:?};\npub const SECONDS: u32 = {since_2000};\n"))
}

fn git(words: &[&str]) -> Option<String> {
    let said = Command::new("git").args(words).output().ok().filter(|said| said.status.success())?;
    Some(String::from_utf8(said.stdout).ok()?.trim().to_owned())
}

/// On its own, a firmware starts where the chip does. That is what the emulator and a probe need.
///
/// `OXIFLIPPER_BORDER` is how many KB of RAM are the firmware's instead of the arena's, for a trial that opens an area which
/// is still copied over the stack.
fn memory() -> Result<String, Box<dyn Error>> {
    const FIRST: &str = "FLASH : ORIGIN = 0x08000000,";
    const BEHIND_RESIDENT: &str = "FLASH : ORIGIN = 0x08008000,";
    const RAM: &str = "RAM   : ORIGIN = 0x20000000, LENGTH = 80K";
    const ARENA: &str = "ARENA : ORIGIN = 0x20014000, LENGTH = 112K";
    let mut memory = fs::read_to_string("memory.x")?;
    if ![FIRST, RAM, ARENA].iter().all(|line| memory.contains(line)) {
        return Err("memory.x does not start the flash, the RAM and the arena where this expects them".into());
    }
    if env::var_os("OXIFLIPPER_BEHIND_RESIDENT").is_some() {
        memory = memory.replace(FIRST, BEHIND_RESIDENT);
    }
    if let Ok(border) = env::var("OXIFLIPPER_BORDER") {
        let border = border.parse::<u32>()?;
        let arena = 192_u32.checked_sub(border).ok_or("the RAM has 192 KB")?;
        let start = 0x2000_0000 + border * 1024;
        memory = memory
            .replace(RAM, &format!("RAM   : ORIGIN = 0x20000000, LENGTH = {border}K"))
            .replace(ARENA, &format!("ARENA : ORIGIN = {start:#010x}, LENGTH = {arena}K"));
    }
    Ok(memory)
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
