// SPDX-License-Identifier: GPL-3.0-only

//! Installs a firmware from a package on this computer. The package is checked here first, with the code of the Flipper, so
//! a bad one costs nobody a minute and no write. The person says yes on the Flipper, and nothing here gets around that.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use clap::{Arg, ArgMatches, Command, value_parser};
use flate2::read::MultiGzDecoder;
use oxiflipper_archive::Tar;
use oxiflipper_client::{Device, Done, Error, Greeting, Save, Wait, operations, oxi::problem::Code};
use oxiflipper_pretend::{Card, run};
use oxiflipper_rescue::{DESCRIPTION, Page};
use oxiflipper_storage::Storage;
use oxiflipper_update::{Damaged, Device as Chip, Event, Problem, Reason, Workspace};
use serde_json::{Value, json};

use crate::{
    ask::{advised, found, found_by, here, problem},
    cli::say,
};

const FOLDER: &str = "/ext/update";
/// Its path has to fit in the message that asks for the installation.
const LONGEST: usize = 40;
/// The hardware of every Flipper Zero that was sold.
const TARGET: u32 = 7;
/// An installation takes about a minute. With a slow card, and another firmware in it, it is longer.
const COMES_BACK_WITHIN: Duration = Duration::from_secs(600);
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// A package that can be installed, as far as a computer can tell.
struct Package {
    /// Of the firmware and its version: "Oxiflipper 1.3.0".
    name: String,
    /// The folder on the card.
    folder: String,
    files: BTreeMap<String, Vec<u8>>,
}

pub fn commands() -> Vec<Command> {
    let is_planned = operations().iter().any(|known| known.name == "update.install" && known.is_planned);
    vec![
        Command::new("send")
            .about("Installs a firmware from a package on this computer, once the person says yes on the Flipper")
            .long_about(
                "Installs a firmware from a package on this computer: checks it, copies it to the SD card, asks the person on \
                 the Flipper, waits until the Flipper is back, and says how it went.",
            )
            .arg(
                Arg::new("package")
                    .required(true)
                    .value_parser(value_parser!(PathBuf))
                    .help("The .tgz of a release, the folder that it was downloaded to, or that of a package"),
            )
            .hide(is_planned),
    ]
}

/// `device` finds the one that was asked for each time, because after a restart it can be on another port.
pub fn send(
    typed: &ArgMatches,
    device: impl Fn() -> Result<Device, Error>,
    is_json: bool,
) -> Result<Option<Code>, Error> {
    let path = typed.get_one::<PathBuf>("package").cloned().unwrap_or_default();
    let package = Package::open(&path)?;
    let flipper = device()?;
    let status = found(&flipper, "status", json!({}))?;
    let from = [&status["firmware"], &status["version"]].map(|word| word.as_str().unwrap_or_default()).join(" ");
    let to = &package.name;
    // All of this is not on the output, which is for the answer.
    eprintln!("From {from} to {to}.");

    let boot = boot_of(&flipper.greeting()?);
    let folder = format!("{FOLDER}/{}", package.folder);
    flipper.make_folder(&folder)?;
    // What makes it a package comes last, so half of one is never offered on the Flipper.
    let (description, others): (Vec<_>, Vec<_>) = package.files.iter().partition(|(name, _)| *name == DESCRIPTION);
    for (name, content) in others.into_iter().chain(description) {
        let path = format!("{folder}/{name}");
        if flipper.has(&path, content)? {
            eprintln!("{name} is there already.");
        } else {
            eprintln!("Copying {name}, {} KB.", content.len().div_ceil(1024));
            flipper.save(&path, content, Save::Over)?;
        }
    }

    eprintln!("The Flipper asks whether to install it. Answer there: it waits for a minute.");
    let asked = json!({ "path": format!("{folder}/{DESCRIPTION}"), "may_be_unsigned": true });
    if let Some(problem) = asks(&flipper, asked)? {
        let says = format!("Nothing was installed: {}.", words(&problem));
        say(&json!({ "from": from, "to": to, "result": "failed", "problem": problem, "says": says }), is_json, &says);
        return Ok(Some(Code::Failed));
    }
    flipper.close();
    eprintln!("It installs now. Do not turn it off. The Flipper is gone for about a minute.");

    let back = comes_back(&device, boot)?;
    let greeting = back.greeting()?;
    let Some(_) = greeting.hello else {
        let says = format!("The Flipper runs {} now.", greeting.firmware);
        say(&json!({ "from": from, "to": to, "result": "another firmware", "says": says }), is_json, &says);
        return Ok(None);
    };
    let last = found(&back, "update.last", json!({}))?;
    let result = last["result"].as_str().unwrap_or_default();
    let is_this_one = last["to"].as_str() == Some(to);
    let (is_fine, says) = match result {
        "done" if is_this_one => (true, format!("The Flipper runs {to} now.")),
        "without files" if is_this_one => (
            true,
            format!(
                "The Flipper runs {to} now, without its files for the SD card. `oxi update repair` puts them there."
            ),
        ),
        "failed" => (false, format!("It was not installed: {}. {from} is still there.", words(&last["problem"]))),
        _ => (false, format!("The Flipper started again and installed nothing. {from} is still there. Try again.")),
    };
    let told = json!({ "from": from, "to": to, "result": result, "problem": last["problem"], "says": says });
    say(&told, is_json, &says);
    Ok((!is_fine).then_some(Code::Failed))
}

/// Asks for the installation, and is over once it began. It gives why the Flipper does not install it.
fn asks(flipper: &Device, asked: Value) -> Result<Option<Value>, Error> {
    let job = match flipper.run("update.install", asked, &mut Wait::for_the_end()) {
        Ok(Done::Job(job)) => job,
        Ok(_) => return Err(Error::NotUnderstood("it answered for an installation with something else")),
        // It restarts to install it.
        Err(Error::LinkLost { .. } | Error::Restarted) => return Ok(None),
        Err(error) => return Err(error),
    };
    let found = found_by(&job);
    if found["is_battery_low"] == true {
        return Ok(Some(json!({ "reason": "battery" })));
    }
    if found["problem"]["reason"].is_string() {
        return Ok(Some(found["problem"].clone()));
    }
    let advice = [
        (
            Code::Refused,
            "The person said no on the Flipper, so nothing was installed. Do not ask again until they say so.",
        ),
        (
            Code::NotAnswered,
            "Nobody answered on the Flipper, so nothing was installed. Ask again when somebody is there.",
        ),
        (Code::Locked, "The Flipper is locked, so nothing was installed. Unlock it, and try again."),
    ];
    problem(&job).map_or(Ok(None), |problem| Err(advised(problem.into(), &advice)))
}

/// Which start of the device it is. None on another firmware.
fn boot_of(greeting: &Greeting) -> Option<u32> {
    greeting.hello.as_ref().map(|hello| hello.boot)
}

/// Waits for the device after its restart.
fn comes_back(device: &impl Fn() -> Result<Device, Error>, before: Option<u32>) -> Result<Device, Error> {
    let start = Instant::now();
    loop {
        // What goes wrong while it is not there says nothing.
        if let Ok(device) = device()
            && device.greeting().is_ok_and(|greeting| boot_of(&greeting) != before)
        {
            return Ok(device);
        }
        if start.elapsed() > COMES_BACK_WITHIN {
            return Err(here(
                Path::new("Flipper"),
                "it did not come back. Look at its display. If it is dark, hold Left and Back, and plug the cable in again. \
                 `oxi update last` says how it went",
            ));
        }
        thread::sleep(LOOK_AGAIN);
    }
}

impl Package {
    fn open(path: &Path) -> Result<Self, Error> {
        let fails = |why| Error::Here { path: path.into(), why };
        let is_archive = path.extension().is_some_and(|kind| kind == "tgz" || kind == "tar");
        let (name, mut files) = if path.is_dir() {
            match (path.join(DESCRIPTION).is_file(), &*releases(path).map_err(fails)?) {
                (false, [release]) => unpack(release),
                (false, [_, _, ..]) => return Err(here(path, "it has more than one release. Say which .tgz it is")),
                _ => read(path),
            }
        } else if is_archive {
            unpack(path)
        } else {
            let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty());
            read(folder.unwrap_or(Path::new(".")))
        }
        .map_err(fails)?;
        if !files.contains_key(DESCRIPTION) {
            return Err(here(
                path,
                "it is no package. A package is the .tgz of a release, or a folder with an update.fuf in it",
            ));
        }
        let checked = check(&files).map_err(|problem| here(path, words(&told(&problem))))?;
        let package = checked.package;
        // Other files can be beside it, and are of no use on the card.
        let needed = [&package.loader, &package.firmware, &package.radio.file, &package.resources, &package.pictures];
        files.retain(|name, _| {
            name == DESCRIPTION || is_news(name) || needed.iter().any(|needed| needed.eq_ignore_ascii_case(name))
        });
        let plain = |letter: char| if letter.is_ascii_alphanumeric() || "-_.".contains(letter) { letter } else { '-' };
        let name: String = name.chars().map(plain).take(LONGEST).collect();
        let name = name.trim_matches('.');
        Ok(Self {
            name: package.info.to_string(),
            folder: if name.is_empty() { "oxi".into() } else { name.into() },
            files,
        })
    }
}

/// The packages in the folder where somebody put what they downloaded.
fn releases(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let paths = fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect::<io::Result<Vec<_>>>()?;
    let is_release = |path: &PathBuf| {
        path.extension() == Some(OsStr::new("tgz"))
            && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("oxiflipper-"))
    };
    Ok(paths.into_iter().filter(is_release).collect())
}

/// The name of a folder, and the files in it.
fn read(folder: &Path) -> io::Result<(String, BTreeMap<String, Vec<u8>>)> {
    let mut files = BTreeMap::new();
    for file in fs::read_dir(folder)? {
        let file = file?;
        if file.file_type()?.is_file()
            && let Ok(name) = file.file_name().into_string()
        {
            files.insert(name, fs::read(file.path())?);
        }
    }
    let name = folder.canonicalize()?.file_name().map(|name| name.to_string_lossy().into_owned());
    Ok((name.unwrap_or_default(), files))
}

/// The same of the folder in an archive.
fn unpack(archive: &Path) -> io::Result<(String, BTreeMap<String, Vec<u8>>)> {
    let mut bytes = fs::read(archive)?;
    if archive.extension() == Some(OsStr::new("tgz")) {
        let mut plain = Vec::new();
        MultiGzDecoder::new(&*bytes).read_to_end(&mut plain)?;
        bytes = plain;
    }
    let damaged = |Damaged| io::Error::new(io::ErrorKind::InvalidData, "it is not whole. Download it again");
    let (mut tar, mut left) = (Tar::new(), &*bytes);
    let (mut folder, mut files, mut last) = (String::new(), BTreeMap::new(), None);
    while let Some(event) = tar.next(&mut left).map_err(damaged)? {
        match event {
            Event::File(path, _) => {
                let (inside, name) = path.rsplit_once('/').unwrap_or_default();
                last = (!name.is_empty()).then(|| (name.to_owned(), Vec::new()));
                if name == DESCRIPTION {
                    folder = inside.into();
                }
            }
            Event::Bytes(more) => last.iter_mut().for_each(|(_, content)| content.extend(more)),
            Event::End => files.extend(last.take()),
            Event::Folder(_) => {}
        }
    }
    tar.finish().map_err(damaged)?;
    Ok((folder, files))
}

/// What the Flipper shows after an update, in each language.
fn is_news(name: &str) -> bool {
    name.starts_with("news.") && name.ends_with(".txt")
}

/// The same check as on the Flipper, on a card in memory.
pub fn check(files: &BTreeMap<String, Vec<u8>>) -> Result<oxiflipper_update::Checked, Problem> {
    let card = Card::with_room_for(files.values().map(Vec::len).sum());
    for (name, content) in files {
        card.put(&format!("update/it/{name}"), content);
    }
    // The option bytes and the radio stack are of a device, and nothing here is refused because of them.
    let chip = Chip { target: TARGET, end: Page::COUNT, options: [0; 128], radio: None };
    let mut storage = Storage::new(card);
    let mut work = Box::new(Workspace::new());
    run(async {
        // It was formatted a moment ago.
        let _ = storage.mount().await;
        let path = format!("update/it/{DESCRIPTION}");
        let mut checked = oxiflipper_update::check(&mut storage, &path, &chip, &mut work.desk()).await?;
        oxiflipper_update::check_files(&mut storage, &mut checked, &mut work).await?;
        Ok(checked)
    })
}

fn told(problem: &Problem) -> Value {
    let missing = if let Reason::NoRoom(kilobytes) = problem.reason { kilobytes } else { 0 };
    json!({
        "step": problem.step.name(), "reason": problem.reason.name(), "file": problem.part.map_or("", |part| part.name()),
        "kilobytes": missing,
    })
}

/// Why, and what to do. It goes on after a colon, and ends without a point.
fn words(problem: &Value) -> String {
    let file = match problem["file"].as_str() {
        None | Some("") => "a file of the package",
        Some(file) => file,
    };
    match problem["reason"].as_str().unwrap_or_default() {
        "battery" => "the battery has less than 30%. Plug the Flipper in, and try again".into(),
        "not-whole" => format!("{file} is missing or is not all there. Copy or build the package again"),
        "damaged" => format!("{file} is damaged. Copy or build the package again"),
        "other-model" => "it is for another model, and not for a Flipper Zero".into(),
        "too-old" => "the package is of a kind that is too old. Get a newer one".into(),
        "outside" => "it would write where only the radio stack may be. Get it from somebody else".into(),
        "card-read" | "card-write" => "the SD card did not work. Try another one".into(),
        "no-room" => "there is no room on the SD card. Delete something there, and try again".into(),
        "not-written" | "not-equal" => "the chip did not take what was written. Try again".into(),
        "chip-options" => "the chip is not set up as in other Flippers".into(),
        _ => "nobody knows why".into(),
    }
}
