// SPDX-License-Identifier: GPL-3.0-only

//! A checkout of the repository: the crates that run on the device, and the programs that are built from them.

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::offers::{self, Unread};
use crate::program::{Program, Source};

const TARGET: &str = "thumbv7em-none-eabihf";
/// The crate that calls all the others.
const EVERYTHING: &str = "oxiflipper-everything";
const FIRMWARE: &str = "oxiflipper-firmware";
/// The list of the external apps, without `oxiflipper`. They come from the card, and are never in the firmware.
const EXTERNAL: &str = "apps";

pub struct Checkout {
    root: PathBuf,
    pub crates: Vec<Crate>,
    /// The names of what the firmware itself is made of.
    used: Vec<String>,
}

pub struct Crate {
    /// Without `oxiflipper`.
    pub name: String,
    /// From the root of the checkout, and with a slash at its end.
    pub folder: String,
}

#[derive(Clone, Copy)]
pub enum Build<'a> {
    /// What is written to a device.
    Image,
    /// The same, with everything that all crates offer.
    Together,
    /// Only this crate, or none.
    Alone(Option<&'a Crate>),
}

impl Checkout {
    /// None when this checkout is from before there was a budget.
    pub fn open(root: &Path) -> Result<Option<Self>, Box<dyn Error>> {
        let root = root.canonicalize()?;
        let output = cargo(&root)
            .args(["metadata", "--no-deps", "--format-version=1"])
            .stderr(std::process::Stdio::inherit())
            .output()?;
        if !output.status.success() {
            return Err("cargo metadata failed".into());
        }
        let metadata: Value = serde_json::from_slice(&output.stdout)?;
        let packages = metadata["packages"].as_array().ok_or("cargo metadata has no packages")?;
        let find = |name: &str| packages.iter().find(|package| package["name"] == name);
        let Some(everything) = find(EVERYTHING) else { return Ok(None) };
        let mut crates = ours(everything, &root)?;
        crates.sort_by(|one, other| one.name.cmp(&other.name));
        let used = ours(find(FIRMWARE).ok_or("there is no firmware")?, &root)?;
        let used = used.into_iter().map(|one| one.name).filter(|name| Some(&**name) != short(EVERYTHING)).collect();
        Ok(Some(Self { root, crates, used }))
    }

    pub fn build(&self, build: Build<'_>) -> Result<Program, Box<dyn Error>> {
        self.run(build, "release")
    }

    /// What the crate offers and [`EVERYTHING`] does not call, and what cannot be read, each in a sentence.
    ///
    /// The program for it is not optimized, because then every function that anyone calls has a place of its own.
    pub fn not_called(&self, one: &Crate) -> Result<Vec<String>, Box<dyn Error>> {
        let program = self.run(Build::Alone(Some(one)), "called")?;
        let called: HashSet<_> = program.functions.iter().filter_map(|function| function.source.as_ref()).collect();
        let offers = offers::read(&self.root, Path::new(&one.folder))?;
        let missing = offers.functions.iter().filter(|offer| !called.contains(&offer.source)).map(|offer| {
            let Source { file, line, .. } = &offer.source;
            let by = offer.by.as_ref().map(|by| format!(" of `{by}!`")).unwrap_or_default();
            format!("crates/everything/src/{}.rs does not call `{}`{by} ({file}:{line})", one.name, offer.name)
        });
        let unread = offers.unread.iter().map(|Unread { name, file, line }| {
            format!("`{name}!` ({file}:{line}) may write functions, and this cannot read which: write them without it")
        });
        Ok(missing.chain(unread).collect())
    }

    /// The crates that `cargo device-lint` or the firmware knows and [`EVERYTHING`] does not.
    pub fn not_measured(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let config: toml::Table = fs::read_to_string(self.root.join(".cargo/config.toml"))?.parse()?;
        // Cargo takes an alias as one text or as a list of words.
        let words: Vec<&str> = match config.get("alias").and_then(|aliases| aliases.get("device-lint")) {
            Some(toml::Value::String(text)) => text.split_whitespace().collect(),
            Some(toml::Value::Array(words)) => words.iter().filter_map(toml::Value::as_str).collect(),
            _ => return Err("there is no cargo device-lint".into()),
        };
        let names = words.iter().filter_map(|word| short(word.trim_start_matches("--package=")));
        let mut names: Vec<&str> = names.collect();
        if names.is_empty() {
            return Err("cargo device-lint names no crate".into());
        }
        names.extend(self.used.iter().map(String::as_str));
        names.sort_unstable();
        names.dedup();
        let is_measured = |name: &str| name == EXTERNAL || self.crates.iter().any(|one| one.name == name);
        Ok(names.into_iter().filter(|name| !is_measured(name)).map(String::from).collect())
    }

    fn run(&self, build: Build<'_>, profile: &str) -> Result<Program, Box<dyn Error>> {
        // Its own, whatever CARGO_TARGET_DIR says: in a shared one, cargo takes a crate of one checkout for the same one
        // of the other.
        let target = self.root.join("target");
        let mut cargo = cargo(&self.root);
        cargo.args(["build", "--quiet", "--locked", "--package", FIRMWARE]);
        cargo.args(["--target", TARGET, "--profile", profile]).arg("--target-dir").arg(&target);
        let name = match build {
            Build::Image => "oxiflipper",
            Build::Together => {
                cargo.args(["--features", "everything"]);
                "oxiflipper"
            }
            Build::Alone(one) => {
                cargo.args(["--features", "everything"]);
                cargo.env("BUDGET_CRATE", one.map_or("", |one| &one.name));
                "alone"
            }
        };
        if !cargo.args(["--bin", name]).status()?.success() {
            return Err(format!("{name} does not build").into());
        }
        let file = target.join(TARGET).join(profile).join(name);
        Program::read(&fs::read(file)?, &self.root)
    }
}

/// Cargo in a checkout, with the compiler that this one asks for. Without this it would be the one of the checkout that
/// `cargo budget` was started in, because rustup hands it on.
fn cargo(root: &Path) -> Command {
    let mut cargo = Command::new("cargo");
    cargo.current_dir(root).env_remove("RUSTUP_TOOLCHAIN");
    cargo
}

/// The crates of the repository that a package needs, apart from those only for its tests and examples.
fn ours(package: &Value, root: &Path) -> Result<Vec<Crate>, Box<dyn Error>> {
    let mut crates = Vec::new();
    for dependency in package["dependencies"].as_array().into_iter().flatten().filter(|one| one["kind"].is_null()) {
        let (Some(name), Some(path)) = (dependency["name"].as_str(), dependency["path"].as_str()) else { continue };
        let folder = Path::new(path).strip_prefix(root)?.to_string_lossy();
        crates.push(Crate { name: short(name).unwrap_or(name).to_owned(), folder: format!("{folder}/") });
    }
    Ok(crates)
}

fn short(name: &str) -> Option<&str> {
    name.strip_prefix("oxiflipper-")
}
