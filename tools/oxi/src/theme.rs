// SPDX-License-Identifier: GPL-3.0-only

//! Themes made on this computer, for a person in a terminal and for a model. `crates/themes` does all of it, and here is
//! how it is asked for and how it is told.

use std::{
    fs,
    io::{self, BufRead as _, IsTerminal as _},
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use oxiflipper_client::Error;
use oxiflipper_themes::{Kind, Plan, Problem, Report, State, find};
use serde_json::{Value, json};

/// How many files with the same problem a person reads the names of.
const NAMED: usize = 3;

/// What came of it, for a program and for a person.
pub struct Answer {
    pub value: Value,
    pub text: String,
    /// Otherwise something was not done, or is wrong.
    pub is_right: bool,
    pub png: Option<Vec<u8>>,
}

pub fn command() -> Command {
    let folder = |help| Arg::new("folder").required(true).value_parser(value_parser!(PathBuf)).help(help);
    let flag = |name, help| Arg::new(name).long(name).action(ArgAction::SetTrue).help(help);
    Command::new("theme")
        .about("Makes themes for the Flipper on this computer: pack, check")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommands([
            Command::new("pack")
                .about("Makes a theme out of PNG pictures and letters")
                .long_about(
                    "Makes a theme out of PNG pictures and letters, the same files that Momentum's packer makes. A theme is \
                     a folder with one or more of these in it:\n\n  \
                     Anims  a manifest.txt, and a folder for each animation, with frame_0.png and a meta.txt.\n         \
                     A folder upright in there has the same for the display held upright, 64 by 128\n  \
                     Icons  folders with PNG pictures, or with a folder of them and a file `frame_rate` for one that moves\n  \
                     Fonts  letters of u8g2, as .c or .u8f\n\n\
                     Your files stay as they are. It takes the place of a theme that it made before, and of nothing else \
                     unless you say --over.",
                )
                .args([
                    folder("The folder of the theme, or one with several themes in it"),
                    Arg::new("out")
                        .value_parser(value_parser!(PathBuf))
                        .help("Where the themes go. Without it, a folder `asset_packs` beside yours"),
                    flag("over", "Replaces what is there, also when oxi did not make it"),
                    flag("yes", "Does not ask in a terminal before it begins").short('y'),
                ]),
            Command::new("check")
                .about("Says what a Flipper has of a theme, and what is wrong with it. It changes nothing")
                .long_about(
                    "Says what a Flipper has of a theme, and what is wrong with it. It changes nothing, and packs in memory \
                     what is not packed yet. The exit code is 1 when something is wrong.",
                )
                .args([
                    folder("The folder of the theme, packed or not"),
                    Arg::new("preview")
                        .long("preview")
                        .value_name("FILE")
                        .value_parser(value_parser!(PathBuf))
                        .help("Saves a PNG of how it looks on the display"),
                    flag("over", "Writes over the picture that is there"),
                ]),
        ])
}

/// What was typed.
pub fn obey(action: &str, typed: &ArgMatches) -> Result<Answer, Error> {
    let folder = typed.get_one::<PathBuf>("folder").cloned().unwrap_or_default();
    let is_over = typed.get_flag("over");
    if action == "pack" {
        let is_sure = typed.get_flag("yes") || !io::stdin().is_terminal();
        let out = typed.get_one::<PathBuf>("out");
        return pack(&folder, out.map(PathBuf::as_path), is_over, |plan| if is_sure { Ok(()) } else { ask(plan) });
    }
    let Some(file) = typed.get_one::<PathBuf>("preview") else { return check(&folder, None) };
    let at = |why| Error::Here { path: file.clone(), why };
    if !is_over && file.exists() {
        let why = "it is there already. Say --over to write over it";
        return Err(at(io::Error::new(io::ErrorKind::AlreadyExists, why)));
    }
    let mut answer = check(&folder, Some(usize::MAX))?;
    if let Some(png) = &answer.png {
        fs::write(file, png).map_err(at)?;
        answer.value["preview"]["saved"] = json!(file);
        answer.text += &format!("\nSaved in {}.", file.display());
    }
    Ok(answer)
}

/// Says what it is about to do, and waits for the person once. The question is not on the output, which is for the answer.
fn ask(plan: &Plan) -> io::Result<()> {
    eprintln!("Themes to make in {}:", plan.folder.display());
    for planned in &plan.themes {
        let instead = match planned.state {
            State::Nothing => "",
            State::Ours => ", in the place of the one that oxi made before",
            State::Theirs => ", in the place of what is there, which oxi did not make",
        };
        eprintln!("  {}{instead}", planned.theme.name);
    }
    eprintln!("Press Enter to go on, or Ctrl+C to leave it.");
    match io::stdin().lock().read_line(&mut String::new())? {
        0 => Err(io::Error::other("nobody said yes, so nothing was made")),
        _ => Ok(()),
    }
}

/// `sure` can still stop it when all is known that will be written.
pub fn pack(
    folder: &Path,
    out: Option<&Path>,
    is_over: bool,
    sure: impl FnOnce(&Plan) -> io::Result<()>,
) -> Result<Answer, Error> {
    let plan = Plan::new(folder, out, is_over).map_err(of_themes)?;
    sure(&plan).map_err(|why| Error::Here { path: plan.folder.clone(), why })?;
    let (mut values, mut text, mut is_right) = (Vec::new(), String::new(), true);
    for planned in &plan.themes {
        let packed = planned.theme.pack().map_err(of_themes)?;
        let report = packed.look();
        let (mut value, name) = (value(&planned.theme.name, &report), &planned.theme.name);
        text += &said(name, &report);
        if report.is_stopped() {
            is_right = false;
            text += "\n  It was not made. Put that right first.\n";
        } else {
            plan.save(planned, &packed).map_err(of_themes)?;
            value["saved"] = json!(planned.to);
            text += &format!("\n  Saved in {}.\n", planned.to.display());
        }
        values.push(value);
    }
    if values.iter().any(|value| value["saved"].is_string()) {
        text += "Copy the folder of a theme to asset_packs on the SD card. Then choose it in Settings, Look, Theme.";
    }
    Ok(Answer { value: json!({ "themes": values }), text: text.trim_end().to_owned(), is_right, png: None })
}

/// Can also draw it, with at most so many animations.
pub fn check(folder: &Path, animations: Option<usize>) -> Result<Answer, Error> {
    let themes = find(folder).map_err(of_themes)?;
    if animations.is_some() && themes.len() > 1 {
        let why = io::Error::other("there are several themes in it. Say the folder of one of them for a picture");
        return Err(Error::Here { path: folder.to_owned(), why });
    }
    let mut answer = Answer { value: json!({}), text: String::new(), is_right: true, png: None };
    let mut values = Vec::new();
    for theme in themes {
        let packed = theme.pack().map_err(of_themes)?;
        let report = packed.look();
        answer.is_right &= report.is_right();
        values.push(value(&theme.name, &report));
        answer.text += &said(&theme.name, &report);
        answer.text.push('\n');
        let Some(most) = animations else { continue };
        let drawn = packed.preview(most).map_err(|why| Error::Here { path: theme.folder.clone(), why })?;
        let Some(preview) = drawn else {
            answer.text += "There is nothing in it to draw.";
            continue;
        };
        answer.value["preview"] = json!({ "rows": preview.rows, "left_out": preview.left });
        answer.text += &format!("The picture has a row for each of these: {}.", preview.rows.join(", "));
        if preview.left > 0 {
            answer.text += &format!(" There are {} more animations.", preview.left);
        }
        answer.png = Some(preview.png);
    }
    answer.value["themes"] = json!(values);
    answer.text = answer.text.trim_end().to_owned();
    Ok(answer)
}

fn of_themes(error: oxiflipper_themes::Error) -> Error {
    Error::Here { path: error.path, why: error.why }
}

fn value(name: &str, report: &Report) -> Value {
    let Report { letters, icons, animations, unused_icons, files, bytes, problems } = report;
    let problem =
        |Problem { files, kind, says }: &Problem| json!({ "kind": kind.name(), "files": files, "says": says });
    json!({
        "name": name,
        "letters": letters,
        "icons": icons,
        "animations": animations,
        "unused_icons": unused_icons,
        "files": files,
        "bytes": bytes,
        "problems": problems.iter().map(problem).collect::<Vec<_>>(),
    })
}

fn said(name: &str, report: &Report) -> String {
    let Report { letters, icons, animations, unused_icons, files, bytes, problems } = report;
    let mut lines = vec![format!(
        "{name}: letters {letters}, icons {icons}, animations {animations} ({files} files, {} KB)",
        bytes.div_ceil(1024)
    )];
    if *unused_icons > 0 {
        lines.push(format!("  {unused_icons} more icons are fine, and Oxiflipper has no place for them"));
    }
    for Problem { files, kind, says } in problems {
        let kind = match kind {
            Kind::Stops => "cannot be packed",
            Kind::Wrong => "wrong",
            Kind::Note => "note",
        };
        let names = files.iter().take(NAMED).map(|file| if file.is_empty() { "the theme" } else { file });
        let mut names = names.collect::<Vec<_>>().join(", ");
        if files.len() > NAMED {
            names += &format!(" and {} more", files.len() - NAMED);
        }
        lines.push(format!("  {kind}: {names}: {says}"));
    }
    lines.join("\n")
}
