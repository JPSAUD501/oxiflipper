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

/// Asks for a program that only says how large it is, which `cargo budget --oversized` does.
const OVERSIZED: &str = "OXIFLIPPER_OVERSIZED";

/// What the firmware counts for, as `STACK` in tools/budget. An example with less runs over the end of it where the
/// firmware does not, and then it says nothing about the firmware. The 32 bytes are the guard of crash.rs. One that has
/// its stack elsewhere says 0 itself.
const EXAMPLES: &str = "PROVIDE(_least_stack = 14K);
ASSERT(_stack_start - ALIGN(_stack_end, 32) - 32 >= _least_stack, \"
This example leaves less than 14 KB for the stack, which is what the firmware counts for. Keep what is large in beside! or \
beyond!, as firmware/src/start.rs does. With `cargo firmware-any-size --example NAME` it links all the same.\");
";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=memory.x");
    // They are the linker, of which cargo knows nothing.
    println!("cargo::rerun-if-changed=../tools/cut/src");
    println!("cargo::rerun-if-changed=../tools/modules/src");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_MODULES");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_BEHIND_RESIDENT");
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_NO_STORE");
    let folder = env::var("OUT_DIR")?;
    fs::write(Path::new(&folder).join("memory.x"), memory()?)?;
    println!("cargo::rustc-link-search={folder}");
    fs::write(Path::new(&folder).join("examples.x"), EXAMPLES)?;
    println!("cargo::rustc-link-arg-examples=-Texamples.x");
    println!("cargo::rustc-link-arg=--build-id=fast");
    // Functions of the same bytes are there once, and so are constants. Then two of them can have one address, which nobody
    // here counts on: wakers and rows of a table are compared, and two that are the same do the same.
    println!("cargo::rustc-link-arg=--icf=all");
    println!("cargo::rustc-link-arg=--ignore-data-address-equality");
    silence();

    fs::write(Path::new(&folder).join("built.rs"), built()?)?;

    let modules = match env::var("OXIFLIPPER_MODULES") {
        Ok(folder) => modules(Path::new(&folder))?,
        // One that `cargo modules` did not build knows no module, so it refuses all of them.
        Err(_) => describe(&[0; 16], &[], &[], "", ""),
    };
    fs::write(Path::new(&folder).join("modules.rs"), modules)?;

    println!("cargo::rerun-if-env-changed=OXIFLIPPER_APPS");
    let packages = env::var("OXIFLIPPER_APPS").map_or(Ok(String::new()), |folder| packages(Path::new(&folder)))?;
    fs::write(Path::new(&folder).join("packages.rs"), format!("pub static FILES: &[(&str, &[u8])] = &[{packages}];"))?;
    Ok(())
}

/// The firmware has nobody to tell anything without a probe, so it has no words for one. The examples say what went wrong.
fn silence() {
    const LEVELS: &str = "DEFMT_LOG";
    println!("cargo::rerun-if-env-changed={LEVELS}");
    if env::var_os("CARGO_FEATURE_PROBE").is_none() {
        let levels = env::var(LEVELS).unwrap_or_else(|_| "error".into());
        println!("cargo::rustc-env={LEVELS}={levels},oxiflipper=off,whole=off");
    }
}

/// Which commit this is and when it was made, so that two builds of one commit are the same. Who builds without git says
/// both from outside, and what nobody knows is empty.
fn built() -> Result<String, Box<dyn Error>> {
    const COMMIT: &str = "OXIFLIPPER_COMMIT";
    /// The name that tools which build the same thing twice agreed on, in seconds since 1970.
    const DATE: &str = "SOURCE_DATE_EPOCH";
    const UNTIL_2000: u64 = 946_684_800;
    println!("cargo::rerun-if-env-changed={COMMIT}");
    println!("cargo::rerun-if-env-changed={DATE}");
    // With these it runs again after a commit and after a change, and not each time. A program that only says how large it is
    // knows nothing of either, so a change that is only in a test does not link it again.
    if env::var_os(OVERSIZED).is_none() {
        let history = ["HEAD", "logs/HEAD", "index"];
        let history = history.into_iter().filter_map(|file| git(&["rev-parse", "--git-path", file]));
        let source = ["src", "../crates", "../areas", "../protocols", "../Cargo.lock"].map(str::to_owned);
        for path in history.chain(source).filter(|path| Path::new(path).exists()) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    let said = env::var(COMMIT).ok();
    let is_dirty = said.is_none()
        && git(&["status", "--porcelain", "--untracked-files=no"]).is_none_or(|changes| !changes.is_empty());
    let commit = said.or_else(|| git(&["rev-parse", "--short=8", "HEAD"])).unwrap_or_default();
    let branch = git(&["branch", "--show-current"]).unwrap_or_default();
    let count = git(&["rev-list", "--count", "HEAD"]).unwrap_or_default();
    let seconds = match env::var(DATE).ok().or_else(|| git(&["log", "-1", "--format=%ct"])) {
        Some(seconds) => seconds.parse()?,
        None => SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
    };
    let since_2000 = u32::try_from(seconds.saturating_sub(UNTIL_2000))?;
    Ok(format!(
        "pub const COMMIT: &str = {commit:?};
         pub const BRANCH: &str = {branch:?};
         /// How many commits came up to this one.
         pub const COUNT: &str = {count:?};
         /// Something was changed since that commit.
         pub const IS_DIRTY: bool = {is_dirty};
         /// Since 2000.
         pub const SECONDS: u32 = {since_2000};
         "
    ))
}

/// A program that only says how large it is knows nothing of this, because a branch with a longer name would make it larger.
fn git(words: &[&str]) -> Option<String> {
    if env::var_os(OVERSIZED).is_some() {
        return None;
    }
    let said = Command::new("git").args(words).output().ok().filter(|said| said.status.success())?;
    Some(String::from_utf8(said.stdout).ok()?.trim().to_owned())
}

/// What the chip has in one piece, by its name in `memory.x`.
#[derive(Clone, Copy)]
struct Region {
    origin: u32,
    length: u32,
}

impl Region {
    /// The text before its numbers, those, and what comes after them.
    fn split<'m>(memory: &'m str, name: &str) -> Result<(&'m str, Self, &'m str), Box<dyn Error>> {
        const ORIGIN: &str = "ORIGIN = ";
        let missing = || format!("memory.x does not say where {name} is");
        let is_it = |line: &&str| line.split_whitespace().next() == Some(name) && line.contains(ORIGIN);
        let line = memory.lines().find(is_it).ok_or_else(missing)?;
        let (_, numbers) = line.split_once(ORIGIN).ok_or_else(missing)?;
        let (origin, length) = numbers.split_once(", LENGTH = ").ok_or_else(missing)?;
        let (before, after) = memory.split_once(numbers).ok_or_else(missing)?;
        let origin = u32::from_str_radix(origin.strip_prefix("0x").ok_or_else(missing)?, 16)?;
        let length = length.strip_suffix('K').ok_or_else(missing)?.parse::<u32>()? * 1024;
        Ok((before, Self { origin, length }, after))
    }

    fn of(memory: &str, name: &str) -> Result<Self, Box<dyn Error>> {
        Ok(Self::split(memory, name)?.1)
    }

    /// The same text with this in the place of the one that had the name.
    fn put(self, memory: &str, name: &str) -> Result<String, Box<dyn Error>> {
        let (before, _, after) = Self::split(memory, name)?;
        Ok(format!("{before}{:#010x}, LENGTH = {}K{after}", self.origin, self.length / 1024))
    }

    const fn end(self) -> u32 {
        self.origin + self.length
    }
}

/// On its own, a firmware starts where the chip does. That is what the emulator and a probe need.
///
/// A trial of a whole area with its jobs, which come from the SD card on a device, can be too large. One that keeps nothing
/// may have the pages of what is kept too, which makes it one for the emulator only.
fn memory() -> Result<String, Box<dyn Error>> {
    println!("cargo::rerun-if-env-changed={OVERSIZED}");
    const ENDS_BEFORE: &str = "LENGTH(FLASH) <= _theme_start";
    const ENDS_WITH_IT: &str = "LENGTH(FLASH) <= _store_end";
    let memory = fs::read_to_string("memory.x")?;
    let is_given = |name| env::var_os(name).is_some();
    let is_behind = is_given("OXIFLIPPER_BEHIND_RESIDENT");
    if is_given(OVERSIZED) {
        if is_behind {
            return Err(format!("{OVERSIZED} is for a program that nobody runs, and never for a bundle").into());
        }
        return oversized(&memory);
    }
    // It can be as long as it is on a device, and no longer.
    let origin = Region::of(&memory, "RESIDENT")?.origin;
    let alone = Region { origin, ..Region::of(&memory, "FLASH")? };
    let memory = match (is_behind, is_given("OXIFLIPPER_NO_STORE")) {
        (true, _) => memory,
        (false, true) => {
            if !memory.contains(ENDS_BEFORE) {
                return Err("memory.x does not say that the firmware ends before the theme".into());
            }
            let length = Region::of(&memory, "STORE")?.end() - origin;
            Region { origin, length }.put(&memory, "FLASH")?.replace(ENDS_BEFORE, ENDS_WITH_IT)
        }
        (false, false) => alone.put(&memory, "FLASH")?,
    };
    // An example that has the whole platform in it is larger than the flash, has more that is always there, and its work with
    // files takes more of the stack than the chip has. So it only runs in the emulator, which has more of all: see its patch
    // 118. The tasks are first in the memory that it adds, but for the two of the programs, and the stack is after them. The
    // arena is that of the chip. The emulator only adds it for a program that has something in MORE, so that is never empty.
    //
    // Nobody sets those tasks to zero after a restart. One of `cargo firmware --quick` only needs more for its code and its
    // stack, so its tasks are where they always are, and it can restart.
    const THEME: &str = "THEME : ORIGIN";
    const SECTIONS: &str = "SECTIONS\n{\n";
    const MORE: &str = "MORE : ORIGIN = 0x08100000, LENGTH = 2M\n  ";
    const IN_MORE: &str = "  .more : ALIGN(4) { LONG(0) *(.text*oxiflipper_*) } > MORE\n";
    const TASKS: &str = "TASKS : ORIGIN = 0x20040000, LENGTH = 36K\n  ";
    const IN_TASKS: &str = "  .programs (NOLOAD) : ALIGN(8) { _programs_start = .; *(.bss.*run_sessions4POOL*); \
*(.bss.*run_console4POOL*); . = ALIGN(4); _programs_end = .; } > RAM
  .tasks (NOLOAD) : ALIGN(8) { _tasks_start = .; *(.bss.*4POOL*); . = ALIGN(4); _tasks_end = .; } > TASKS\n";
    println!("cargo::rerun-if-env-changed=OXIFLIPPER_LARGE_EXAMPLE");
    let (more, in_more, stack_end) = match env::var("OXIFLIPPER_LARGE_EXAMPLE").as_deref() {
        Err(_) => return Ok(memory),
        Ok("quick") => (MORE.to_owned(), IN_MORE.to_owned(), 0x2004_0000),
        Ok(_) => ([MORE, TASKS].concat(), [IN_MORE, IN_TASKS].concat(), 0x2004_9000),
    };
    Ok(memory.replace(THEME, &format!("{more}{THEME}")).replacen(SECTIONS, &format!("{SECTIONS}{in_more}"), 1)
        + &format!("_stack_end = {stack_end:#x};\n_stack_start = 0x20050000;\n"))
}

/// Room for anything, where the chip has nothing: a probe refuses to write it, and it could not run. The stack still ends
/// where the arena starts. From 0, where `tools/cut` links a piece first, the flash is as out of reach as it is from memory.
fn oversized(memory: &str) -> Result<String, Box<dyn Error>> {
    const PLACES: [(&str, Region); 4] = [
        ("FLASH", Region { origin: 0x0400_0000, length: 48 << 20 }),
        ("RAM", Region { origin: 0x1F00_E000, length: 16 << 20 }),
        ("SHARED", Region { origin: 0x2100_0000, length: 16 << 20 }),
        ("BEYOND", Region { origin: 0x2200_0000, length: 16 << 20 }),
    ];
    PLACES.iter().try_fold(memory.to_owned(), |memory, (name, region)| region.put(&memory, name))
}

fn modules(folder: &Path) -> Result<String, Box<dyn Error>> {
    let manifest = folder.join("manifest");
    println!("cargo::rerun-if-changed={}", manifest.display());
    let (mut build, mut lent, mut names) = (Vec::new(), Vec::new(), Vec::new());
    let (mut listed, mut files) = (String::new(), String::new());
    for line in fs::read_to_string(&manifest)?.lines() {
        match line.split(' ').collect::<Vec<_>>()[..] {
            ["build", id] => build = bytes(id)?,
            ["lent", name] => lent.push(name.to_owned()),
            ["module", name, hash, image, cold, zeros, moves, _] => {
                let (hash, path) = (bytes(hash)?, folder.join(name));
                let name = name.strip_suffix(".mod").ok_or("a part has another name than all others")?;
                write!(listed, "listed(&{hash:?}, Lengths::new({image}, {cold}, {zeros}, {moves})),")?;
                write!(files, "({name:?}, include_bytes!({path:?})),")?;
                names.push(name.to_owned());
            }
            _ => return Err(format!("{} has a line that is not known: {line}", manifest.display()).into()),
        }
    }
    Ok(describe(&build, &lent, &names, &listed, &files))
}

/// Of each app, for a test that has no card.
fn packages(folder: &Path) -> Result<String, Box<dyn Error>> {
    let mut files = String::new();
    // The order of a folder is not the same on every computer.
    let mut paths = fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect::<Result<Vec<_>, std::io::Error>>()?;
    paths.sort();
    for path in paths {
        if let (Some("oxi"), Some(name)) = (path.extension().and_then(|end| end.to_str()), path.file_stem()) {
            println!("cargo::rerun-if-changed={}", path.display());
            write!(files, "({name:?}, include_bytes!({path:?})),")?;
        }
    }
    Ok(files)
}

fn describe(build: &[u8], lent: &[String], names: &[String], listed: &str, files: &str) -> String {
    // The compiler knows what these functions take, and there is no type for all of them. So only the linker sees them.
    let (table, lent) = if lent.is_empty() {
        (String::new(), "&[]")
    } else {
        let words: String = lent.iter().map(|name| format!("\".word {name}\",")).collect();
        let table = format!(
            "core::arch::global_asm!(\".section .rodata.lent\", \".balign 4\", \"_lent:\", {words} \".text\");
             unsafe extern \"C\" {{ static _lent: [u32; {}]; }}",
            lent.len()
        );
        (table, "// SAFETY: it is right above, and nobody writes there.\nunsafe { &_lent }")
    };
    format!(
        "use oxiflipper_modules::{{Build, Group, Lengths, Listed, Manifest, packed::{{Names, Pack, packed}}}};
         {table}
         #[allow(dead_code, reason = \"there are no parts before `cargo modules`\")]
         const fn listed(hash: &[u8; 32], lengths: Option<Lengths>) -> Listed {{
             let Some(lengths) = lengths else {{ panic!(\"`cargo modules` made a part that is too long\") }};
             Listed::new(hash, lengths)
         }}
         pub static MANIFEST: Manifest = {{
             const LIST: &[&str] = &{names:?};
             const NAMES: Names = Names::of(packed!(Names::write, LIST));
             const fn write<const ROOM: usize>(group: &Group, to: &mut Pack<ROOM>) {{
                 group.write(NAMES, to);
             }}
             Manifest {{
                 build: Build({build:?}),
                 lent: {lent},
                 modules: &[{listed}],
                 names: NAMES,
                 groups: packed!(write, oxiflipper_firmware_modules::LIST),
             }}
         }};
         /// The files themselves, for a test that has no card. Only those that it names go into its flash.
         pub const FILES: &[(&str, &[u8])] = &[{files}];"
    )
}

fn bytes(hex: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let pairs = (0..hex.len()).step_by(2);
    pairs.map(|at| Ok(u8::from_str_radix(hex.get(at..at + 2).ok_or("half a byte")?, 16)?)).collect()
}
