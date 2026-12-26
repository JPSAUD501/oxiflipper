// SPDX-License-Identifier: GPL-3.0-only

//! Puts a script on the card, runs it, and shows here what it prints there.

use std::{
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use oxiflipper_client::{
    Device, Done, Error, Problem, Save, Wait, operations,
    oxi::{problem::Code, problem::Retry},
};
use serde_json::{Value, json};

use crate::{
    ask::{advised, found, found_by, here, problem},
    cli::say,
};

const SCRIPTS: &str = "/ext/apps/Scripts";
/// How often it asks for what was printed.
const LOOK_AGAIN: Duration = Duration::from_millis(300);
const ANOTHER: &str =
    "Another script is paused on the Flipper. Go on with it there, or say --replace to end it from here.";

pub fn command() -> Command {
    let is_planned = operations().iter().any(|known| known.name == "script.run" && known.is_planned);
    Command::new("start")
        .about("Puts a script on the SD card, runs it, and shows here what it prints")
        .long_about(
            "Puts a script on the SD card, runs it, and shows here what it prints. It takes the place of the one with the \
             same name there. A folder with several scripts goes there as a folder, and the one that runs is the one named \
             as the folder, or index.ts.",
        )
        .args([
            Arg::new("from")
                .value_name("FILE")
                .value_parser(value_parser!(PathBuf))
                .default_value(".")
                .help("A .ts or .js file, or the folder that it is in. Without it, this folder"),
            Arg::new("replace")
                .long("replace")
                .action(ArgAction::SetTrue)
                .help("Ends the script that is paused, when it is another one"),
            Arg::new("anyway")
                .long("anyway")
                .action(ArgAction::SetTrue)
                .help("Also when it is made for another version, or needs what this Flipper does not have"),
        ])
        .hide(is_planned)
}

/// What goes to the card.
#[derive(Debug, PartialEq, Eq)]
struct Sending {
    /// Where it goes there.
    folder: String,
    /// Each file here, and its name inside of that folder.
    files: Vec<(PathBuf, String)>,
    /// The one that runs, as in `files`.
    main: String,
}

pub fn start(
    typed: &ArgMatches,
    device: impl Fn() -> Result<Device, Error>,
    is_json: bool,
) -> Result<Option<Code>, Error> {
    let from = typed.get_one::<PathBuf>("from").cloned().unwrap_or_default();
    let sending = Sending::of(&from)?;
    // Before the first of them goes there.
    let files = sending.files.iter().map(|(path, name)| {
        let content = fs::read(path).map_err(|why| Error::Here { path: path.clone(), why })?;
        Ok((format!("{}/{name}", sending.folder), content))
    });
    let files = files.collect::<Result<Vec<_>, Error>>()?;
    let main = format!("{}/{}", sending.folder, sending.main);
    let device = device()?;

    let paused = found(&device, "script.list", json!({}))?["paused"].as_str().unwrap_or_default().to_owned();
    if !paused.is_empty() {
        // The same one would go on in a file that is not there any more.
        if paused != main && !typed.get_flag("replace") {
            return Err(another());
        }
        found(&device, "script.end", json!({}))?;
    }
    for (path, content) in &files {
        if !device.has(path, content)? {
            let folder = path.rsplit_once('/').map_or(SCRIPTS, |(folder, _)| folder);
            device.make_folder(folder)?;
            device.save(path, content, Save::Over)?;
        }
    }

    let mut output = Output { path: &main, is_shown: !is_json, said: Vec::new(), next: 0 };
    let mut looked: Option<Instant> = None;
    let mut wait = Wait::for_the_end().telling(|_| {
        if looked.is_none() {
            // Not on the output, which is for what it prints.
            eprintln!("{} runs on the Flipper. Back pauses it there.", sending.main);
        }
        if looked.is_none_or(|looked| looked.elapsed() >= LOOK_AGAIN) {
            looked = Some(Instant::now());
            // When this does not work, waiting for the script says why.
            let _ = output.look(&device, false);
        }
        true
    });
    let asked = json!({ "path": main, "anyway": typed.get_flag("anyway") });
    let advice = [
        (Code::StoppedByPerson, "Back paused the script. It goes on, or ends, on the Flipper."),
        (Code::Busy, "Something else is going on on the Flipper. Go back to its first screen, and try again."),
    ];
    let done = device.run("script.run", asked, &mut wait).map_err(|error| advised(error, &advice))?;
    drop(wait);
    let Done::Job(job) = done else { return Err(Error::NotUnderstood("it ran a script and gave no job for it")) };
    let ran = found_by(&job);
    if ran["end"] == "ANOTHER" {
        return Err(another());
    }
    output.look(&device, true)?;
    if let Some(problem) = problem(&job) {
        return Err(advised(problem.into(), &advice));
    }

    let says = ended(&sending.main, &ran);
    let told = json!({
        "path": main, "end": ran["end"], "line": ran["line"], "about": ran["about"],
        "printed": String::from_utf8_lossy(&output.said), "says": says,
    });
    if is_json {
        say(&told, true, "");
    } else {
        eprintln!("{says}");
    }
    Ok((ran["end"] == "FAILED").then_some(Code::Failed))
}

fn another() -> Error {
    Problem { code: Code::Busy, retry: Retry::AfterChange, job: 0, again_after_ms: 0, detail: Some(ANOTHER) }.into()
}

fn ended(name: &str, ran: &Value) -> String {
    let line = match ran["line"].as_u64().unwrap_or_default() {
        0 => String::new(),
        line => format!(" at line {line}"),
    };
    let about = ran["about"].as_str().unwrap_or_default();
    match ran["end"].as_str().unwrap_or_default() {
        "DONE" => format!("{name} came to its end."),
        "ENDED" => format!("{name} was ended{line}."),
        "PAUSED" => format!("{name} is paused{line}. It goes on, or ends, on the Flipper."),
        "FAILED" if about.is_empty() => format!("{name} went wrong{line}."),
        "FAILED" => format!("{name} went wrong{line}: {about}"),
        _ => format!("{name} was left to run on the Flipper."),
    }
}

/// What the script prints. The Flipper only keeps the last of it, and says where in the whole that begins.
struct Output<'a> {
    path: &'a str,
    is_shown: bool,
    said: Vec<u8>,
    /// The place of the first byte that was not seen yet.
    next: usize,
}

impl Output<'_> {
    fn look(&mut self, device: &Device, is_over: bool) -> Result<(), Error> {
        let output = found(device, "script.output", json!({}))?;
        // Until it runs, this is what came of the one before it.
        if output["path"] != self.path || (!is_over && output["end"] != "RUNS") {
            return Ok(());
        }
        let from = output["from"].as_u64().unwrap_or_default() as usize;
        let new = self.take(from, output["printed"].as_str().unwrap_or_default().as_bytes());
        if self.is_shown {
            // Whoever reads may be gone, and then there is nobody to tell.
            let _ = io::stdout().write_all(&new).and_then(|()| io::stdout().flush());
        }
        self.said.extend(new);
        Ok(())
    }

    /// The part of it that is new. It says so when something went by in between.
    fn take(&mut self, from: usize, printed: &[u8]) -> Vec<u8> {
        let end = from + printed.len();
        if end <= self.next {
            return Vec::new();
        }
        let missed = match from.saturating_sub(self.next) {
            0 => String::new(),
            missed => format!("\n[{missed} bytes went by too fast]\n"),
        };
        let known = self.next.saturating_sub(from);
        self.next = end;
        [missed.as_bytes(), &printed[known..]].concat()
    }
}

impl Sending {
    fn of(path: &Path) -> Result<Self, Error> {
        let whole = path.canonicalize().map_err(|why| Error::Here { path: path.into(), why })?;
        let name = |of: &Path| of.file_name().and_then(OsStr::to_str).unwrap_or_default().to_owned();
        if !whole.is_dir() {
            let main = name(&whole);
            if !is_script(&main) {
                return Err(here(path, "it is no script. Those end with .ts or .js"));
            }
            return Ok(Self { folder: SCRIPTS.into(), files: vec![(whole, main.clone())], main });
        }

        let mut files = Vec::new();
        collect(&whole, "", &mut files).map_err(|why| Error::Here { path: path.into(), why })?;
        files.sort();
        let folder = name(&whole);
        if let [(_, main)] = files.as_slice() {
            let main = main.clone();
            return Ok(Self { folder: SCRIPTS.into(), files, main });
        }
        let wanted =
            [&*folder, "index"].into_iter().flat_map(|stem| [".ts", ".js"].map(|ending| format!("{stem}{ending}")));
        let main = wanted.into_iter().find(|wanted| files.iter().any(|(_, name)| name == wanted));
        let main = main.ok_or_else(|| {
            let why = match files.is_empty() {
                true => "there is no script in it, which ends with .ts or .js".to_owned(),
                false => format!(
                    "it has several scripts. Name the one that runs {folder}.ts or index.ts, or say the file when it needs \
                     no other"
                ),
            };
            here(path, why)
        })?;
        Ok(Self { folder: format!("{SCRIPTS}/{folder}"), files, main })
    }
}

/// The scripts of a folder and of those in it, but for what is hidden or was installed.
fn collect(folder: &Path, inside: &str, files: &mut Vec<(PathBuf, String)>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(OsStr::to_str) else { continue };
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let whole = format!("{inside}{name}");
        if path.is_dir() {
            collect(&path, &format!("{whole}/"), files)?;
        } else if is_script(name) {
            files.push((path, whole));
        }
    }
    Ok(())
}

/// A `.d.ts` only has types, which nothing on the Flipper reads.
fn is_script(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    (name.ends_with(".ts") || name.ends_with(".js")) && !name.ends_with(".d.ts")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_goes_there_whole_and_one_script_goes_alone() {
        let root = std::env::temp_dir().join(format!("oxi-script-{}", std::process::id()));
        let folder = root.join("radio");
        let put = |name: &str| {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().expect("a folder"))
                .and_then(|()| fs::write(path, "1"))
                .expect("there is room");
        };
        put("index.ts");
        put("oxiflipper/device.d.ts");
        put("node_modules/a/a.js");
        let sent = |path: &Path| {
            let sending = Sending::of(path).ok()?;
            let names = sending.files.into_iter().map(|(_, name)| name).collect::<Vec<_>>();
            Some((sending.folder, names.join(" "), sending.main))
        };
        let expected = |folder: &str, names: &str, main: &str| Some((folder.into(), names.into(), main.into()));
        assert_eq!(sent(&folder), expected(SCRIPTS, "index.ts", "index.ts"));

        put("lib/tune.ts");
        assert_eq!(sent(&folder), expected("/ext/apps/Scripts/radio", "index.ts lib/tune.ts", "index.ts"));
        assert_eq!(sent(&folder.join("lib")), expected(SCRIPTS, "tune.ts", "tune.ts"));
        put("radio.js");
        assert_eq!(
            sent(&folder),
            expected("/ext/apps/Scripts/radio", "index.ts lib/tune.ts radio.js", "radio.js"),
            "the one with the name of the folder"
        );
        put("lib/other.ts");
        assert_eq!(sent(&folder.join("lib")), None, "nobody knows which one runs");
        assert_eq!(sent(&folder.join("oxiflipper")), None);
        assert_eq!(sent(&folder.join("oxiflipper/device.d.ts")), None);
        fs::remove_dir_all(root).expect("it was there");
    }

    #[test]
    fn what_was_printed_is_shown_once() {
        let mut output = Output { path: "", is_shown: false, said: Vec::new(), next: 0 };
        assert_eq!(output.take(0, b"one\n"), b"one\n");
        assert_eq!(output.take(0, b"one\ntwo\n"), b"two\n");
        assert_eq!(output.take(4, b"two\n"), b"", "nothing is new");
        assert_eq!(output.take(6, b"o\nthree\n"), b"three\n", "the first of it is gone there");
        assert_eq!(output.take(16, b"five"), b"\n[2 bytes went by too fast]\nfive");
    }
}
