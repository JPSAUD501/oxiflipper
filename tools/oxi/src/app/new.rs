// SPDX-License-Identifier: GPL-3.0-only

//! Begins an app in a folder of its own, out of `tools/starter`. That one is built and tested with the rest, so what comes
//! out of here works too.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command as Process,
};

use clap::{Arg, ArgMatches, Command, value_parser};
use oxiflipper_client::Error;
use oxiflipper_pack::Workspace;
use serde_json::json;

use crate::{
    ask::here,
    cli::{given, say},
};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const LIBRARY: &str = include_str!("../../../starter/src/lib.rs");
const PROGRAM: &str = include_str!("../../../starter/src/main.rs");
const TESTS: &str = include_str!("../../../starter/tests/keys.rs");
const TOOLCHAIN: &str = include_str!("../../../../rust-toolchain.toml");

/// An id has to fit where the messages have it.
const LONGEST: usize = 32;
/// Names that cargo or Rust has a use for.
const TAKEN: [&str; 52] = [
    "alloc",
    "as",
    "async",
    "await",
    "box",
    "break",
    "build",
    "const",
    "continue",
    "core",
    "crate",
    "deps",
    "do",
    "dyn",
    "else",
    "enum",
    "examples",
    "extern",
    "false",
    "final",
    "fn",
    "for",
    "gen",
    "if",
    "impl",
    "in",
    "incremental",
    "let",
    "loop",
    "macro",
    "match",
    "mod",
    "move",
    "mut",
    "priv",
    "proc_macro",
    "pub",
    "ref",
    "return",
    "self",
    "static",
    "std",
    "struct",
    "super",
    "test",
    "trait",
    "true",
    "try",
    "type",
    "unsafe",
    "use",
    "while",
];

pub fn command() -> Command {
    Command::new("new")
        .about("Begins an app in a new folder: a screen, its test and its pictures")
        .long_about(
            "Begins an app in a new folder: a screen, its test and its pictures. It takes cargo and nothing else of ours: the \
             crates that it needs come from our repository, at one revision that stays the same until you change it.",
        )
        .args([
            Arg::new("name").required(true).help("What a person reads, such as \"Lap timer\". At most 30 letters"),
            Arg::new("id")
                .long("id")
                .help("The name of its folder and of its files. Without it, the same name as in lap_timer"),
            Arg::new("maker").long("maker").value_name("NAME").help("Who made it, as the Flipper shows it"),
            Arg::new("rev").long("rev").help("The revision of our crates. Without it, the newest"),
            Arg::new("crates")
                .long("crates")
                .value_name("FOLDER")
                .value_parser(value_parser!(PathBuf))
                .conflicts_with("rev")
                .help("Takes our crates from a copy of our repository on this computer"),
        ])
}

pub fn make(typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let name = given(typed, "name");
    let is_name = (1..=30).contains(&name.chars().count()) && name.trim() == name && !name.contains(char::is_control);
    if !is_name {
        return Err(here(Path::new(name), "the name of an app has 1 to 30 letters"));
    }
    let id = typed.get_one::<String>("id").cloned().unwrap_or_else(|| id_of(name));
    if !is_id(&id) {
        let why = "an app cannot have this id. Say another one with --id: small letters from a to z, digits and _, with a \
                   letter first, and no word of Rust";
        return Err(here(Path::new(&id), why));
    }
    let folder = Path::new(&id);
    if folder.exists() {
        return Err(here(folder, "it is there already. Say another id with --id"));
    }
    let from = match typed.get_one::<PathBuf>("crates") {
        Some(crates) => {
            let root = crates.canonicalize().map_err(|why| Error::Here { path: crates.clone(), why })?;
            Origin::Folder(root)
        }
        None => Origin::Revision(match typed.get_one::<String>("rev") {
            Some(revision) => revision.clone(),
            None => newest()?,
        }),
    };

    let maker = given(typed, "maker");
    let files = [
        ("Cargo.toml", manifest(&id, maker, &from)),
        ("rust-toolchain.toml", TOOLCHAIN.into()),
        (".gitignore", "/target\n".into()),
        ("README.md", readme(name)),
        ("src/lib.rs", fill(LIBRARY, name, &id)),
        ("src/main.rs", fill(PROGRAM, name, &id)),
        ("tests/keys.rs", fill(TESTS, name, &id)),
    ];
    for (file, content) in files {
        let path = folder.join(file);
        let made = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, content));
        made.map_err(|why| Error::Here { path, why })?;
    }

    // It also says at once whether all that it takes to build one is on this computer.
    eprintln!("Building it once, to draw its pictures.");
    let drawn = Workspace::of(folder).cargo().args(["run", "--quiet"]).status();
    if !drawn.as_ref().is_ok_and(|status| status.success()) {
        let why = drawn.map_or_else(|why| why.to_string(), |status| format!("cargo: {status}"));
        return Err(here(
            folder,
            format!("the app is there, and it did not build ({why}). In its folder, `cargo run` tries again"),
        ));
    }
    let text = format!(
        "{name} is in {id}, and pictures of its screens in {id}/pictures. In that folder:\n  \
         cargo test      presses its keys\n  cargo run       draws its pictures again\n  \
         oxi app build   makes its .oxi file\n  oxi app run     opens it on the Flipper"
    );
    say(&json!({ "folder": folder, "id": id, "pictures": folder.join("pictures") }), is_json, &text);
    Ok(())
}

/// "Lap timer" is lap_timer.
fn id_of(name: &str) -> String {
    // A letter that an id cannot have stays, so that nobody gets a name with a hole in it.
    let words = name.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join("_").to_lowercase()
}

fn is_id(id: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_';
    id.starts_with(|letter: char| letter.is_ascii_lowercase())
        && id.len() <= LONGEST
        && id.chars().all(is_plain)
        && !id.starts_with("oxiflipper")
        && !TAKEN.contains(&id)
}

/// The starter with other names in it. Each one that the compiler would not find fails the build that comes after.
fn fill(source: &str, name: &str, id: &str) -> String {
    source
        .replace("oxiflipper_starter", id)
        .replace("\"starter\"", &format!("\"{id}\""))
        .replace("\"My app\"", &format!("{name:?}"))
        .replace("Starter", &type_of(id))
}

/// `lap_timer` is `LapTimer`, unless the source has another use for that word.
fn type_of(id: &str) -> String {
    let words = id.split('_').filter_map(|word| {
        let mut letters = word.chars();
        letters.next().map(|first| first.to_ascii_uppercase().to_string() + letters.as_str())
    });
    let own: String = words.collect();
    let mut taken = [LIBRARY, PROGRAM, TESTS]
        .into_iter()
        .flat_map(|source| source.split(|letter: char| !letter.is_alphanumeric()))
        .chain([
            "Box", "Copy", "Default", "Drop", "Err", "Fn", "Iterator", "Ok", "Result", "Send", "String", "Sync", "Vec",
        ]);
    if taken.any(|word| word == own) { own + "App" } else { own }
}

/// Where our crates come from.
enum Origin {
    Folder(PathBuf),
    Revision(String),
}

impl Origin {
    fn dependency(&self, name: &str, folder: &str) -> String {
        match self {
            // What JSON does with a text is right in TOML as well.
            Self::Folder(root) => {
                format!("{name} = {{ path = {} }}\n", json!(root.join(folder).to_string_lossy()))
            }
            Self::Revision(revision) => format!("{name} = {{ git = \"{REPOSITORY}\", rev = {} }}\n", json!(revision)),
        }
    }
}

fn manifest(id: &str, maker: &str, from: &Origin) -> String {
    let authors = if maker.is_empty() { String::new() } else { format!("authors = [{}]\n", json!(maker)) };
    let kit = from.dependency("oxiflipper-design", "crates/design") + &from.dependency("oxiflipper-kit", "crates/kit");
    let program = from.dependency("oxiflipper-program", "firmware/program");
    let pictures = from.dependency("oxiflipper-pictures", "crates/pictures");
    let stage = from.dependency("oxiflipper-stage", "crates/stage");
    format!(
        "[workspace]\n\n[package]\nname = \"{id}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{authors}\
         # The screen that it begins with is ours, and so is this license.\nlicense = \"GPL-3.0-only\"\npublish = false\n\n\
         [dependencies]\n{kit}\n\
         [target.'cfg(target_os = \"none\")'.dependencies]\n{program}\n\
         [target.'cfg(not(target_os = \"none\"))'.dependencies]\n{pictures}\n\
         [dev-dependencies]\n{stage}\n\
         [profile.dev]\nopt-level = 2\n\n\
         # What it takes of the memory of a Flipper is decided here.\n\
         [profile.release]\nopt-level = \"s\"\nlto = \"fat\"\ncodegen-units = 1\n"
    )
}

fn readme(name: &str) -> String {
    format!(
        "# {name}\n\nAn app for Oxiflipper.\n\n```sh\ncargo test      # presses its keys, on this computer\n\
         cargo run       # draws its screens, in the folder pictures\noxi app build   # makes the .oxi file\n\
         oxi app run     # opens it on the Flipper that is connected\n```\n\n\
         [How an app works]({REPOSITORY}/blob/main/docs/architecture/apps.md)\n"
    )
}

/// What everybody can get now.
fn newest() -> Result<String, Error> {
    let failed = |why: String| {
        here(
            Path::new(REPOSITORY),
            format!("{why}. Say which revision with --rev, or where a copy of it is with --crates"),
        )
    };
    let said = Process::new("git").args(["ls-remote", REPOSITORY, "HEAD"]).output();
    let said = said.map_err(|why| failed(format!("git did not run ({why})")))?;
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    let revision = text.split_whitespace().next().filter(|_| said.status.success());
    revision.map(Into::into).ok_or_else(|| failed("nobody says which revision is the newest".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_one_that_cargo_takes() {
        assert_eq!((id_of("Lap timer"), type_of("lap_timer")), ("lap_timer".into(), "LapTimer".into()));
        assert_eq!(type_of("card"), "CardApp", "the source has a Card of its own");
        for (name, is_fine) in
            [("Snake 2", true), ("2048", false), ("Match", false), ("Relógio", false), ("Lap-timer!", true)]
        {
            assert_eq!(is_id(&id_of(name)), is_fine, "{name}");
        }
    }
}
