// SPDX-License-Identifier: GPL-3.0-only

//! New keys for a Flipper that is a finder tag of Apple's network. Whoever has the secret part sees where the Flipper was,
//! so it stays on this computer, in a file of its own, and the Flipper only gets the other part.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use oxiflipper_client::{Device, Error, Save, Wait};
use oxiflipper_findmy::{Contents, FOLDER, Pair, PrivateKey, PublicKey};
use p224::elliptic_curve::point::AffineCoordinates as _;
use serde_json::{Value, json};

/// Where they go on this computer, as with upstream's script.
const KEYS: &str = "keys";
/// So many of 15 minutes are a day.
const MOST_IN_A_FILE: i64 = 96;

pub fn keys() -> Command {
    Command::new("keys")
        .about("Makes keys, so that this Flipper can be found as an Apple finder tag")
        .long_about(
            "Makes keys, so that this Flipper can be found as an Apple finder tag. The Flipper needs the .keys file. The \
             .private.keys file shows where it is, in a program such as Macless Haystack or OpenHaystack, and stays on \
             this computer. Both go in the folder `keys`.",
        )
        .args([
            Arg::new("count")
                .long("count")
                .value_parser(value_parser!(u32).range(1..=1000))
                .default_value("1")
                .help("How many finder tags to make keys for"),
            Arg::new("name")
                .long("name")
                .value_parser(name)
                .default_value("")
                .hide_default_value(true)
                .help("What each file begins with"),
            Arg::new("rotate")
                .long("rotate")
                .value_name("KEYS")
                .value_parser(value_parser!(u32).range(1..=MOST_IN_A_FILE))
                .default_value("1")
                .help("How many keys each finder tag has. It changes between them every 15 minutes, so that it is hard to follow"),
            Arg::new("to-flipper")
                .long("to-flipper")
                .action(ArgAction::SetTrue)
                .help("Puts the .keys file on the Flipper that is connected, and not on this computer"),
            Arg::new("one-file")
                .long("one-file")
                .action(ArgAction::SetTrue)
                .conflicts_with("to-flipper")
                .help("Writes both parts in one file, for programs that want it so. Do not put that one on the Flipper"),
        ])
}

fn name(typed: &str) -> Result<String, &'static str> {
    let is_fine = |letter: char| !letter.is_control() && !r#"\/:*?"<>|"#.contains(letter);
    typed.chars().all(is_fine).then(|| typed.to_owned()).ok_or("the name of a file has no such letters")
}

/// Makes what was asked for, and gives where it is, for a program and for a person. `device` is only asked for when the
/// keys go to one.
pub fn make(typed: &ArgMatches, device: impl FnOnce() -> Result<Device, Error>) -> Result<(Value, String), Error> {
    let number = |name| typed.get_one::<u32>(name).copied().unwrap_or(1);
    let (count, each) = (number("count"), number("rotate"));
    let name = typed.get_one::<String>("name").map(String::as_str).unwrap_or_default();
    let is_one_file = typed.get_flag("one-file");
    // Whether there is one is known before anything is written.
    let device = typed.get_flag("to-flipper").then(device).transpose()?;
    if let Some(device) = &device {
        make_folder(device)?;
    }
    fs::create_dir_all(KEYS).map_err(|why| Error::Here { path: KEYS.into(), why })?;

    let (mut made, mut lines) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let pairs = (0..each).map(|_| pair()).collect::<Result<Vec<_>, _>>()?;
        let Some(first) = pairs.first() else { continue };
        let file = first.file_name(name);
        let file = file.as_str();
        if is_one_file {
            let path = Path::new(KEYS).join(file);
            write(&path, &text(&pairs, Contents::Whole))?;
            lines.push(format!("Saved in {}, with the secret part. Do not put it on the Flipper.", path.display()));
            made.push(json!({ "private": path }));
            continue;
        }
        // The secret part first: without it the other one is good for nothing.
        let private = Path::new(KEYS).join(file.replace(".keys", ".private.keys"));
        write(&private, &text(&pairs, Contents::Whole))?;
        let public = text(&pairs, Contents::Public);
        let there = if let Some(device) = &device {
            let path = format!("{FOLDER}/{file}");
            device.save(&path, public.as_bytes(), Save::New)?;
            lines.push(format!("Saved in {path} of the Flipper. Add it there, in Find Flipper."));
            path
        } else {
            let path = Path::new(KEYS).join(file);
            write(&path, &public)?;
            lines.push(format!("Saved in {}. Put it in {FOLDER} of the Flipper.", path.display()));
            path.to_string_lossy().into_owned()
        };
        lines.push(format!(
            "The secret part is in {}. It shows where the Flipper is, so it stays here.",
            private.display()
        ));
        made.push(json!({ "public": there, "private": private }));
    }
    Ok((json!({ "keys": made }), lines.join("\n")))
}

/// The folder of the app, and the one that it is in.
fn make_folder(device: &Device) -> Result<(), Error> {
    let above = FOLDER.rsplit_once('/').map(|(above, _)| above);
    for folder in above.into_iter().chain([FOLDER]) {
        match device.run("files.folder", json!({ "path": folder }), &mut Wait::for_the_end()) {
            Err(error) if error.code() != "EXISTS" => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

fn text(pairs: &[Pair], contents: Contents) -> String {
    let mut text = String::new();
    for pair in pairs {
        // A String takes everything.
        let _ = pair.write(contents, &mut text);
    }
    text
}

/// Only the person who made it can read it, where a file can say that.
fn write(path: &Path, text: &str) -> Result<(), Error> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(path).and_then(|mut file| file.write_all(text.as_bytes()));
    written.map_err(|why| Error::Here { path: PathBuf::from(path), why })
}

fn pair() -> Result<Pair, Error> {
    loop {
        let mut random = [0; 28];
        getrandom::fill(&mut random)
            .map_err(|why| Error::Here { path: "chance".into(), why: io::Error::other(why) })?;
        // Few of them are no key, or have a name that the other programs cannot use.
        let pair = PrivateKey::new(random).and_then(|private| {
            let public = public_of(&private)?;
            Pair::new(private, public)
        });
        if let Some(pair) = pair {
            return Ok(pair);
        }
    }
}

fn public_of(private: &PrivateKey) -> Option<PublicKey> {
    let secret = p224::SecretKey::from_slice(private.bytes()).ok()?;
    Some(PublicKey(secret.public_key().as_affine().x().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by upstream's generate_keys.py, for nobody.
    const KEY_FILE: &str = include_str!("../../../protocols/findmy/tests/keys/test_ef1dc2bdb12c.keys");

    #[test]
    fn a_private_key_has_the_public_key_that_the_script_gives_it() {
        let line = |name: &str| KEY_FILE.lines().find_map(|line| line.strip_prefix(name)).expect("it is there");
        let hex = line("Private key (Hex): ");
        let private = std::array::from_fn(|at| u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).expect("it is hex"));
        let private = PrivateKey::new(private).expect("it is a key");
        assert_eq!(public_of(&private), Some(PublicKey::read(line("Public key: ")).expect("it is a key")));
    }
}
