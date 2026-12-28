// SPDX-License-Identifier: GPL-3.0-only

//! Whose work is in a release, under which terms, and the texts that have to go with it. It asks cargo what the programs
//! for the chip are made of, so nobody has to keep a list.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::Path,
    process::Command,
};

use serde_json::Value;

use crate::{
    Result,
    build::{Place, Source, said},
};

const TARGET: &str = "thumbv7em-none-eabihf";
/// Everything of ours that runs on the chip is in one of them.
const PROGRAMS: [&str; 4] =
    ["oxiflipper-firmware", "oxiflipper-firmware-apps", "oxiflipper-firmware-modules", "oxiflipper-firmware-rescue"];
/// What the parts of Rust itself come under that end up on a chip: `core`, `alloc` and the helpers of the compiler.
const OF_RUST: [&str; 4] = ["MIT", "Apache-2.0", "LLVM-exception", "Unicode-3.0"];

/// Terms that ask for nothing to go along.
const FREE: &str = "0BSD";

struct Crate<'a> {
    name: &'a str,
    version: &'a str,
    terms: &'a str,
    home: &'a str,
    authors: Vec<&'a str>,
    folder: &'a Path,
    is_ours: bool,
}

/// The texts, each once, with a number for whoever needs it.
#[derive(Default)]
struct Texts {
    numbers: BTreeMap<String, usize>,
    texts: Vec<String>,
}

impl Texts {
    fn number(&mut self, text: &str) -> usize {
        // The same words in lines of another length are the same text.
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        *self.numbers.entry(words).or_insert_with(|| {
            self.texts
                .push(text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim_matches('\n').to_owned());
            self.texts.len()
        })
    }
}

pub fn write(source: &Source, place: &Place) -> Result<String> {
    let rust = |argument: &[&str]| {
        said(Command::new("rustc").current_dir(&place.root).env_remove("RUSTUP_TOOLCHAIN").args(argument))
    };
    let of_rust = Path::new(&rust(&["--print", "sysroot"])?).join("share/doc/rust/licenses");
    let standard = |name: &str| fs::read_to_string(of_rust.join(format!("{name}.txt")));

    let metadata = place.run(source, ["metadata", "--locked", "--format-version", "1"])?;
    let metadata: Value = serde_json::from_str(&metadata)?;
    let used = used(source, place)?;
    let packages = metadata["packages"].as_array().ok_or("cargo knows no crates")?;
    let mut crates: Vec<_> = packages.iter().filter_map(Crate::read).filter(|one| used.contains(&one.key())).collect();
    crates.sort_by_key(|one| (one.name, one.version));

    let mut texts = Texts::default();
    let own = texts.number(&fs::read_to_string(place.root.join("LICENSE"))?);
    let mut all = format!(
        "Oxiflipper {}, commit {}\n\n\
         Oxiflipper is free software under the GNU General Public License, version 3: text {own} below. It comes without \
         any warranty. Its source is at https://github.com/JPSAUD501/oxiflipper/tree/{}\n\n\
         WHAT FOLLOWS THE WORK OF OTHERS\n",
        source.version, source.commit, source.commit
    );
    for one in crates.iter().filter(|one| one.is_ours) {
        for notice in notices(one.folder)? {
            let place = notice.strip_prefix(&place.root)?.parent().ok_or("a notice is nowhere")?;
            write!(all, "\n{}\n\n{}\n", place.display(), indented(&fs::read_to_string(&notice)?))?;
        }
    }
    all += "\nCRATES OF OTHERS\n\nThey are in the firmware, in its parts, in the updater or in an app.\n\n";
    for one in crates.iter().filter(|one| !one.is_ours) {
        let mut own = one.texts()?;
        let mut by = String::new();
        if own.is_empty() {
            // Its authors gave the name of the license alone.
            let names = one.terms.split([' ', '/', '(', ')']);
            let names = names.filter(|name| !["", "OR", "AND", "WITH", FREE].contains(name));
            for name in names {
                own.push(standard(name).map_err(|why| format!("{}, the terms of {}: {why}", name, one.name))?);
            }
            if !one.authors.is_empty() {
                by = format!(", by {}", one.authors.join(", "));
            }
        }
        write!(all, "{} {}{by}, {}, {}", one.name, one.version, one.terms, one.home)?;
        if !own.is_empty() {
            let numbers = own.iter().map(|text| texts.number(text).to_string()).collect::<Vec<_>>().join(", ");
            write!(all, ": text {numbers}")?;
        }
        all.push('\n');
    }
    let mut numbers = Vec::new();
    for name in OF_RUST {
        numbers.push(texts.number(&standard(name)?).to_string());
    }
    write!(
        all,
        "\nRUST ITSELF\n\nPieces of its own library, from {}, by the Rust Project Developers and those named at \
         https://thanks.rust-lang.org, MIT OR Apache-2.0. Its tables of letters are of Unicode, Inc., Unicode-3.0, and some \
         helpers of the compiler come from LLVM, Apache-2.0 WITH LLVM-exception: text {}\n",
        rust(&["--version"])?,
        numbers.join(", ")
    )?;
    for (number, text) in (1..).zip(&texts.texts) {
        write!(all, "\n{}\nTEXT {number}\n\n{text}\n", "=".repeat(80))?;
    }
    Ok(all)
}

/// The names and the versions of all crates that are linked into one of the programs.
fn used(source: &Source, place: &Place) -> Result<BTreeSet<String>> {
    let mut used = BTreeSet::new();
    for program in PROGRAMS {
        let edges = ["--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}"];
        let tree = ["tree", "--locked", "--target", TARGET, "--package", program];
        for line in place.run(source, tree.into_iter().chain(edges))?.lines() {
            used.insert(line.split(' ').take(2).collect::<Vec<_>>().join(" "));
        }
    }
    Ok(used)
}

impl<'a> Crate<'a> {
    fn read(package: &'a Value) -> Option<Self> {
        let text = |name: &str| package[name].as_str();
        Some(Self {
            name: text("name")?,
            version: text("version")?,
            terms: text("license").unwrap_or("with terms of its own"),
            home: text("repository").or(text("homepage")).unwrap_or("https://crates.io"),
            authors: package["authors"].as_array()?.iter().filter_map(Value::as_str).collect(),
            folder: Path::new(text("manifest_path")?).parent()?,
            is_ours: text("source").is_none(),
        })
    }

    /// As `cargo tree` writes it.
    fn key(&self) -> String {
        format!("{} v{}", self.name, self.version)
    }

    /// What it has beside its source. When it lets us choose, the terms of MIT alone, which are short.
    fn texts(&self) -> Result<Vec<String>> {
        let is_checkout = |folder: &Path| folder.ancestors().nth(2).is_some_and(|all| all.ends_with("checkouts"));
        let mut found = Vec::new();
        for folder in self.folder.ancestors() {
            for file in fs::read_dir(folder)? {
                let file = file?;
                let name = file.file_name().to_string_lossy().to_uppercase();
                if file.file_type()?.is_file()
                    && ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"]
                        .iter()
                        .any(|start| name.starts_with(start))
                {
                    found.push((name, file.path()));
                }
            }
            // A repository with several crates often has them only once.
            if !found.is_empty()
                || is_checkout(folder)
                || !folder.components().any(|part| part.as_os_str() == "checkouts")
            {
                break;
            }
        }
        found.sort();
        let may_be_mit = self.terms.split(" OR ").flat_map(|terms| terms.split('/')).any(|terms| terms.trim() == "MIT");
        if may_be_mit && found.iter().any(|(name, _)| name.contains("MIT")) {
            found.retain(|(name, _)| name.contains("MIT") || name.starts_with("NOTICE"));
        }
        found.iter().map(|(_, path)| Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())).collect()
    }
}

/// Those of a crate of ours, also when only a folder of it needs one.
fn notices(folder: &Path) -> Result<Vec<std::path::PathBuf>> {
    let (mut found, mut folders) = (Vec::new(), vec![folder.to_owned()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else if entry.file_name() == "NOTICE" {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn indented(text: &str) -> String {
    text.trim_end().lines().map(|line| format!("    {line}").trim_end().to_owned()).collect::<Vec<_>>().join("\n")
}
