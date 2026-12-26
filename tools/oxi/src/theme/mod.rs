// SPDX-License-Identifier: GPL-3.0-only

//! Themes made on a computer, with nothing to install but this program. What the files are is in
//! docs/architecture/packs.md.

mod check;
mod letters;
mod picture;
mod source;

use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead as _},
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use oxiflipper_area_look::Why;
use oxiflipper_client::Error;
use oxiflipper_packs::is_name;
use oxiflipper_theme::Summary;
use serde_json::{Value, json};

/// Where the themes of a Flipper are, and what the folder for new ones is called here.
const FOLDER: &str = "asset_packs";

/// The files of a theme, by their paths in it.
type Content = BTreeMap<String, Vec<u8>>;

/// A file that is not used.
struct LeftOut {
    file: String,
    why: Reason,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// As the device says it.
    Device(Why),
    /// An animation that is not in the list, so it would never play.
    NotListed,
}

impl From<Why> for Reason {
    fn from(why: Why) -> Self {
        Self::Device(why)
    }
}

impl Reason {
    /// For a program, and for a person.
    const fn says(self) -> (&'static str, &'static str) {
        match self {
            Self::Device(Why::TooBig) => ("TOO_BIG", "too big"),
            Self::Device(Why::CutShort) => ("CUT_SHORT", "it ends too early"),
            Self::Device(Why::WrongSize) => ("WRONG_SIZE", "its size is not that of the others, or it has none"),
            Self::Device(Why::Missing) => ("MISSING", "it is missing"),
            Self::Device(Why::NotAFont) => ("NOT_A_FONT", "it is not a font of u8g2"),
            Self::Device(Why::Damaged) => ("DAMAGED", "something in it makes no sense"),
            Self::NotListed => ("NOT_LISTED", "it is not in manifest.txt, so it would never play"),
        }
    }
}

pub fn command() -> Command {
    let folder = |help| Arg::new("folder").required(true).value_parser(value_parser!(PathBuf)).help(help);
    Command::new("theme")
        .about("Makes themes for the Flipper on this computer: pack, check")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommands([
            Command::new("pack")
                .about("Makes a theme out of PNG pictures and letters")
                .long_about(
                    "Makes a theme out of PNG pictures and letters. A theme is a folder with one or more of these in it:\n\n  \
                     Anims  a manifest.txt, and a folder for each animation, with frame_0.png and a meta.txt\n  \
                     Icons  folders with PNG pictures, or with a folder of them and a file `frame_rate` for one that moves\n  \
                     Fonts  letters of u8g2, as .c or .u8f\n\n\
                     A dot that is light, or that is not there, is the light of the display. Your files stay as they are.",
                )
                .args([
                    folder("The folder of the theme, or one with several themes in it"),
                    Arg::new("out")
                        .value_parser(value_parser!(PathBuf))
                        .help("Where the themes go. Without it, a folder `asset_packs` beside yours"),
                    Arg::new("yes").long("yes").short('y').action(ArgAction::SetTrue).help("Does not ask before it begins"),
                ]),
            Command::new("check")
                .about("Says how much of a theme a Flipper uses, and what is wrong with the rest. It changes nothing")
                .arg(folder("The folder of the theme, packed or not")),
        ])
}

/// A theme, and what a Flipper has of it.
struct Looked {
    name: String,
    summary: Summary,
    left_out: Vec<LeftOut>,
}

/// Does it, and gives what came of it for a program and for a person, and whether there is something for a Flipper in it.
pub fn obey(action: &str, typed: &ArgMatches) -> Result<(Value, String, bool), Error> {
    let folder = typed.get_one::<PathBuf>("folder").cloned().unwrap_or_default();
    // "." has no name, and the theme has that of its folder.
    let folder = folder.canonicalize().map_err(|why| Error::Here { path: folder, why })?;
    match action {
        "check" => check(&folder),
        _ => pack(&folder, typed.get_one::<PathBuf>("out").cloned(), typed.get_flag("yes")),
    }
}

fn check(folder: &Path) -> Result<(Value, String, bool), Error> {
    if !is_theme(folder) {
        return Err(no_theme(folder));
    }
    let name = name_of(folder)?;
    let (content, left_out) = match source::as_it_is(folder)? {
        Some(content) => (content, Vec::new()),
        None => {
            let packed = source::pack(folder)?;
            (packed.content, packed.left_out)
        }
    };
    let looked = look(folder, name, &content, left_out)?;
    let text = looked.text();
    Ok((looked.value(), text, !looked.summary.is_empty()))
}

fn pack(folder: &Path, out: Option<PathBuf>, is_sure: bool) -> Result<(Value, String, bool), Error> {
    let is_one = is_theme(folder);
    let themes = if is_one {
        vec![folder.to_owned()]
    } else {
        let inside = source::folders(folder)?.into_iter().map(|name| folder.join(name));
        inside.filter(|theme| is_theme(theme)).collect()
    };
    if themes.is_empty() {
        return Err(no_theme(folder));
    }
    let beside = if is_one { folder.parent().unwrap_or(folder) } else { folder };
    let out = out.unwrap_or_else(|| beside.join(FOLDER));
    let mut all = Vec::new();
    for theme in themes {
        let name = name_of(&theme)?;
        let to = out.join(&name);
        if to.canonicalize().is_ok_and(|to| to == theme) {
            return Err(here(&to, "this is the folder of your own files. Say another one for the theme"));
        }
        if to.exists() && !is_theme(&to) {
            return Err(here(&to, "it is there already, and it is no theme"));
        }
        all.push((theme, name, to));
    }

    if !is_sure {
        ask(&out, &all)?;
    }
    let (mut looked, mut text) = (Vec::new(), String::new());
    for (theme, name, to) in all {
        let packed = source::pack(&theme)?;
        let theme = look(&theme, name, &packed.content, packed.left_out)?;
        write(&out, &theme.name, &to, &packed.content)?;
        text += &theme.text();
        text.push('\n');
        looked.push((theme, to));
    }
    text += &format!("They are in {}.\n", out.display());
    text += "Copy a folder from there to /ext/asset_packs of the Flipper, and choose it in Settings, Look, Theme.";
    let is_useful = looked.iter().all(|(theme, _)| !theme.summary.is_empty());
    let themes = looked.iter().map(|(theme, to)| {
        let mut value = theme.value();
        value["folder"] = json!(to);
        value
    });
    Ok((json!({ "themes": themes.collect::<Vec<_>>() }), text, is_useful))
}

/// Says what it is about to do, and waits for the person once. The question is not on the output, which is for the answer.
fn ask(out: &Path, themes: &[(PathBuf, String, PathBuf)]) -> Result<(), Error> {
    eprintln!("Themes to make in {}:", out.display());
    for (_, name, to) in themes {
        eprintln!("  {name}{}", if to.exists() { ", in the place of the one that is there" } else { "" });
    }
    eprintln!("Press Enter to go on, or Ctrl+C to leave it.");
    let read = io::stdin().lock().read_line(&mut String::new()).map_err(|why| Error::Here { path: out.into(), why })?;
    if read == 0 { Err(here(out, "nobody answered. Say --yes to go on without a question")) } else { Ok(()) }
}

/// The one that was there only goes when the new one is whole.
fn write(out: &Path, name: &str, to: &Path, content: &Content) -> Result<(), Error> {
    let half = out.join(format!(".{name}.part"));
    let written = (|| {
        if half.exists() {
            fs::remove_dir_all(&half)?;
        }
        fs::create_dir_all(&half)?;
        for (path, bytes) in content {
            let path = half.join(path);
            path.parent().map_or(Ok(()), fs::create_dir_all)?;
            fs::write(path, bytes)?;
        }
        if to.exists() {
            fs::remove_dir_all(to)?;
        }
        fs::rename(&half, to)
    })();
    written.map_err(|why| Error::Here { path: to.into(), why })
}

/// Has the device look at it. What was left out before has a name of the person's own file, and is only said once.
fn look(folder: &Path, name: String, content: &Content, mut left_out: Vec<LeftOut>) -> Result<Looked, Error> {
    let (summary, more) = check::check(&name, content).map_err(|why| here(folder, &why))?;
    let stem = |file: &str| file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_owned();
    let is_known = |file: &str| left_out.iter().any(|known| stem(&known.file) == stem(file));
    let more: Vec<_> = more.into_iter().filter(|found| !is_known(&found.file)).collect();
    left_out.extend(more);
    Ok(Looked { name, summary, left_out })
}

impl Looked {
    fn value(&self) -> Value {
        let Summary { letters, icons, animations, unused, .. } = self.summary;
        let left_out = self.left_out.iter().map(|LeftOut { file, why }| json!({ "file": file, "why": why.says().0 }));
        json!({
            "name": self.name,
            "letters": letters,
            "icons": icons,
            "animations": animations,
            "unused_icons": unused,
            "left_out": left_out.collect::<Vec<_>>(),
        })
    }

    fn text(&self) -> String {
        let Summary { letters, icons, animations, unused, .. } = self.summary;
        let mut lines = vec![if self.summary.is_empty() {
            format!("{}: nothing that a Flipper with Oxiflipper uses", self.name)
        } else {
            format!("{}: letters {letters}, icons {icons}, animations {animations}", self.name)
        }];
        if unused > 0 {
            lines.push(format!("  {unused} more icons are fine, and Oxiflipper has no place for them"));
        }
        lines.extend(self.left_out.iter().map(|LeftOut { file, why }| format!("  {file}: {}", why.says().1)));
        lines.join("\n")
    }
}

fn is_theme(folder: &Path) -> bool {
    source::PARTS.iter().any(|part| folder.join(part).is_dir())
}

fn name_of(folder: &Path) -> Result<String, Error> {
    let name = folder.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if is_name(name) {
        Ok(name.to_owned())
    } else {
        Err(here(folder, "the name of a theme has 1 to 64 letters, and does not start with a dot"))
    }
}

fn no_theme(folder: &Path) -> Error {
    here(folder, "there is no theme in it. A theme is a folder with Anims, Icons or Fonts in it")
}

fn here(path: &Path, why: &str) -> Error {
    Error::Here { path: path.into(), why: io::Error::other(why.to_owned()) }
}
