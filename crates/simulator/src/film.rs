// SPDX-License-Identifier: GPL-3.0-only

//! Films of the device at true speed: a script of keys, time and things that happen goes through the same shell and the
//! same works as on the device, and what the display showed is written down. How to use it, and what a script can say, is
//! in `films/README.md`.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use oxiflipper_apps::{Visit, each};
use oxiflipper_design::Turn;
use oxiflipper_kit::App;
use oxiflipper_ui::Language;

mod parts;
mod picture;
mod player;
mod reel;
mod script;
mod world;

use player::{Device, Store, play};
use reel::Reel;
use script::Script;
use world::Room;

type System = crate::System;
type Shell = oxiflipper_ui::Shell<System>;

/// How slow the display is, in milliseconds, when somebody wants to see that and says no other number. Assumed: a display
/// of this kind gets most of the way in 50 to 100, and more in the cold. Only a device can tell.
const SMEAR: u32 = 60;

/// What was asked for.
struct Wanted {
    /// None for all of them.
    name: Option<String>,
    folder: PathBuf,
    turns: Vec<Turn>,
    languages: Vec<Language>,
    smear: u32,
    /// Settings that are not as they come, as in the file of the settings.
    settings: Vec<String>,
    from: u32,
    to: u32,
}

const USAGE: &str = "cargo film NAME FOLDER [--held landscape|portrait|left] [--in en|pt-BR] [--smear [MILLISECONDS]]
           [--set NAME=VALUE] [--from SECONDS] [--to SECONDS]
NAME is one of crates/simulator/films, or all";

impl Wanted {
    fn read(arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut plain = Vec::new();
        let mut wanted = Self {
            name: None,
            folder: PathBuf::new(),
            turns: Vec::new(),
            languages: Vec::new(),
            smear: 0,
            settings: Vec::new(),
            from: 0,
            to: u32::MAX,
        };
        let mut arguments = arguments.peekable();
        while let Some(argument) = arguments.next() {
            let mut value = || arguments.next().ok_or_else(|| format!("{argument} needs something after it"));
            let seconds = |text: String| {
                let seconds: f64 = text.parse().map_err(|_| format!("{text} is no time in seconds"))?;
                Ok::<_, String>((seconds * 1_000.0) as u32)
            };
            match argument.as_str() {
                "--held" => {
                    let name = value()?;
                    wanted.turns.push(script::turn(&name).ok_or_else(|| format!("nobody holds it {name}"))?);
                }
                "--in" => {
                    let code = value()?;
                    let language = LANGUAGES.iter().find(|(_, name)| *name == code);
                    wanted.languages.push(language.ok_or_else(|| format!("it does not speak {code}"))?.0);
                }
                "--smear" => {
                    let number = arguments.next_if(|next| next.parse::<u32>().is_ok());
                    wanted.smear = number.and_then(|number| number.parse().ok()).unwrap_or(SMEAR);
                }
                "--set" => wanted.settings.push(value()?.replacen('=', ": ", 1)),
                "--from" => wanted.from = seconds(value()?)?,
                "--to" => wanted.to = seconds(value()?)?,
                _ if argument.starts_with("--") => return Err(format!("{argument}?\n{USAGE}")),
                _ => plain.push(argument),
            }
        }
        let [name, folder] = plain.try_into().map_err(|_| USAGE)?;
        wanted.name = (name != "all").then_some(name);
        wanted.folder = folder.into();
        if wanted.turns.is_empty() {
            wanted.turns = vec![Turn::Landscape, Turn::Portrait];
        }
        if wanted.languages.is_empty() {
            wanted.languages = vec![Language::English];
        }
        Ok(wanted)
    }
}

const LANGUAGES: [(Language, &str); 2] = [(Language::English, "en"), (Language::Portuguese, "pt-BR")];

/// Writes the films that somebody asked for, a sheet with the pictures of each, and says what can be told of them.
pub fn make(arguments: impl Iterator<Item = String>) -> Result<(), Box<dyn Error>> {
    let wanted = Wanted::read(arguments)?;
    let names = match &wanted.name {
        Some(name) => vec![name.clone()],
        None => names()?,
    };
    fs::create_dir_all(&wanted.folder)?;
    let mut failed = Vec::new();
    for name in names {
        let script = read(&name)?;
        for turn in &wanted.turns {
            for language in &wanted.languages {
                let title = title(&name, *turn, *language);
                // One that got lost says so, and the others are made all the same.
                match shoot(&script, *turn, *language, &wanted.settings) {
                    Ok((reel, undone)) => wanted.write(reel, &title, &undone)?,
                    Err(problem) => failed.push(format!("{title}, {problem}")),
                }
            }
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\n").into()) }
}

impl Wanted {
    fn write(&self, reel: Reel, title: &str, undone: &[String]) -> Result<(), Box<dyn Error>> {
        let reel = reel.cut(self.from, self.to);
        picture::write(&reel, self.smear, &self.folder.join(format!("{title}.png")))?;
        picture::write_strip(&reel, title, &self.folder)?;
        println!("{title}: {}", reel.facts());
        if !undone.is_empty() {
            println!("  nobody does this yet: {}", undone.join(", "));
        }
        Ok(())
    }
}

fn title(name: &str, turn: Turn, language: Language) -> String {
    let held = match turn {
        Turn::Landscape => "landscape",
        Turn::LeftHanded => "left",
        Turn::Portrait => "portrait",
    };
    let code = LANGUAGES.iter().find(|(other, _)| *other == language).map_or("", |(_, code)| code);
    format!("{name}.{held}.{code}")
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("films")
}

/// Every film that there is a script of.
fn names() -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder())? {
        let path = entry?.path();
        if path.extension().is_some_and(|end| end == "film")
            && let Some(name) = path.file_stem()
        {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    names.sort_unstable();
    Ok(names)
}

fn read(name: &str) -> Result<Script, Box<dyn Error>> {
    let path = folder().join(format!("{name}.film"));
    let text = fs::read_to_string(&path).map_err(|_| match names() {
        Ok(names) => format!("no film is called {name}. There are: {}", names.join(", ")),
        Err(error) => error.to_string(),
    })?;
    Ok(Script::read(&text).map_err(|problem| format!("{name}, {problem}"))?)
}

/// Plays a script, and gives what there was to see and which works nobody did.
fn shoot(script: &Script, turn: Turn, language: Language, settings: &[String]) -> Result<(Reel, Vec<String>), String> {
    if let Some(id) = script.app() {
        let mut shooting = Shooting { script, id, turn, language, reel: None };
        each(&mut shooting);
        let reel = shooting.reel.ok_or_else(|| format!("no app is called {id}"))?;
        return Ok((reel?, Vec::new()));
    }
    let room = Room::new(&folder().join("card"), language)?;
    let mut device = Device::new(&room, language, turn, settings)?;
    let reel = play(script, turn, &mut device)?;
    Ok((reel, device.undone().map(str::to_owned).collect()))
}

/// Looks for the app that a film is about.
struct Shooting<'s> {
    script: &'s Script,
    id: &'s str,
    turn: Turn,
    language: Language,
    reel: Option<Result<Reel, String>>,
}

impl Visit for Shooting<'_> {
    fn visit<A: App + 'static>(&mut self) {
        if A::ABOUT.id == self.id {
            self.reel = Some(play(self.script, self.turn, Store::<A>::new(self.language, self.turn)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script says which screen it is on, so a film that went somewhere else fails here, and not when somebody looks.
    #[test]
    fn every_film_goes_where_its_script_says() {
        let mut problems = Vec::new();
        for name in names().expect("the scripts are there") {
            let script = read(&name).expect("it can be read");
            for turn in [Turn::Landscape, Turn::Portrait, Turn::LeftHanded] {
                for (language, _) in LANGUAGES {
                    if let Err(problem) = shoot(&script, turn, language, &[]) {
                        problems.push(format!("{}, {problem}", title(&name, turn, language)));
                    }
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
