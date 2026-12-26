// SPDX-License-Identifier: GPL-3.0-only

//! What somebody who writes an app does with it: begin one, build it, put it on a Flipper and open it.
//!
//! Whoever typed the name of a file meant that file, so nobody is asked again whether an app may be of someone that nobody
//! knows. What it may do on the Flipper is still for the person to say there.

mod build;
mod new;
mod package;

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use oxiflipper_client::{
    Device, Done, Error, Save, Wait, operations,
    oxi::{Job, problem::Code},
};
use serde_json::{Value, json};

use crate::{
    ask::{advised, found, found_by, problem},
    cli::{given, say},
    text,
};

pub use package::Package;

const APPS: &str = "/ext/apps";
const NOT_THERE: (Code, &str) =
    (Code::NotFound, "There is no such app on the SD card. `oxi app list` shows which there are.");

pub fn commands() -> Vec<Command> {
    let is_planned = operations().iter().any(|known| known.name == "app.install" && known.is_planned);
    let file = |help: &'static str| {
        Arg::new("file").value_name("FILE").value_parser(value_parser!(PathBuf)).default_value(".").help(help)
    };
    vec![
        new::command(),
        Command::new("build")
            .about("Makes the .oxi file of the app that is in a folder")
            .arg(file("The folder. Without it, this one").value_name("FOLDER")),
        Command::new("put")
            .about("Puts an app on the SD card, in the place of the version that is there")
            .long_about(
                "Puts an app on the SD card, in the place of the version that is there. That one stays until the new one is \
                 there whole, and goes to the trash then. When it is open it is closed first.",
            )
            .arg(file("An .oxi file, or the folder of an app, which is built first. Without it, this folder"))
            .hide(is_planned),
        Command::new("run")
            .about("Puts an app on the SD card, opens it, and waits until it closes")
            .long_about(
                "Puts an app on the SD card, opens it, and waits until it closes. An app that a program opened closes when \
                 that program leaves, so Ctrl+C closes it too.",
            )
            .args([
                file("An .oxi file, or the folder of an app, which is built first. Without it, this folder"),
                Arg::new("with").long("with").value_name("PATH").help("A file on the Flipper that the app opens"),
                Arg::new("replace")
                    .long("replace")
                    .action(ArgAction::SetTrue)
                    .help("Closes the app that is open, when it is another one"),
                Arg::new("for")
                    .long("for")
                    .value_name("SECONDS")
                    .value_parser(value_parser!(u32))
                    .help("Closes it again after this long"),
            ])
            .hide(is_planned),
        Command::new("list")
            .about("Lists the apps on the SD card")
            .args([
                Arg::new("query").long("query").help("Only those with this in their name"),
                Arg::new("all").long("all").action(ArgAction::SetTrue).help("Also what is in the firmware"),
            ])
            .hide(is_planned),
        Command::new("remove")
            .about("Moves an app and the files that it keeps to the trash")
            .args([
                Arg::new("id").required(true).help("The one that `oxi app list` shows"),
                Arg::new("keep-files").long("keep-files").action(ArgAction::SetTrue).help("Leaves the files that it keeps"),
                Arg::new("for-good").long("for-good").action(ArgAction::SetTrue).help("Deletes it. It cannot come back then"),
            ])
            .hide(is_planned),
    ]
}

/// Does one of [`commands`], or gives nothing for any other. A code says that what was asked came to an end that is not
/// good, and that it was told already.
pub fn obey(
    action: &str,
    typed: &ArgMatches,
    device: impl Fn() -> Result<Device, Error>,
    is_json: bool,
) -> Option<Result<Option<Code>, Error>> {
    Some(match action {
        "new" => new::make(typed, is_json).map(|()| None),
        "build" => build::build(&file(typed)).map(|built| {
            let (json, text) = built.told();
            say(&json, is_json, &text);
            None
        }),
        "put" => put_typed(typed, device, is_json).map(|()| None),
        "run" => run(typed, device, is_json),
        "list" => device().and_then(|device| list(&device, typed, is_json)).map(|()| None),
        "remove" => device().and_then(|device| remove(&device, typed, is_json)).map(|()| None),
        _ => return None,
    })
}

fn file(typed: &ArgMatches) -> PathBuf {
    typed.get_one::<PathBuf>("file").cloned().unwrap_or_default()
}

/// A folder is built, and anything else has to be the file of an app.
fn read(path: &Path) -> Result<Package, Error> {
    if path.is_dir() { Ok(build::build(path)?.package) } else { Package::open(path) }
}

fn put_typed(typed: &ArgMatches, device: impl Fn() -> Result<Device, Error>, is_json: bool) -> Result<(), Error> {
    let package = read(&file(typed))?;
    let put = put(&device()?, &package, false)?;
    let instead = match put["replaced_version"].as_str().unwrap_or_default() {
        "" => String::new(),
        old => format!(", in the place of {old}"),
    };
    let text = format!("{} {} is on the SD card{instead}.", package.name, package.version);
    say(&put, is_json, &text);
    Ok(())
}

/// The new one comes beside the old one, and only takes its place when it is whole.
fn put(device: &Device, package: &Package, also_another: bool) -> Result<Value, Error> {
    let Package { id, group, content, .. } = package;
    close(device, |open| also_another || open == id)?;
    let folder = format!("{APPS}/{group}");
    device.make_folder(&folder)?;
    let new = format!("{folder}/{id}.new");
    device.save(&new, content, Save::Over)?;
    let asked = json!({ "path": new, "group": group, "may_be_unsigned": true });
    let installed = found(device, "app.install", asked);
    if installed.as_ref().is_err_and(|error| error.code() != Code::StoppedByPerson.as_str_name()) {
        // The reason to tell is the first one.
        let _ = found(device, "files.delete", json!({ "path": new }));
    }
    installed.map_err(|error| {
        advised(error, &[
            (
                Code::Unsupported,
                "The Flipper cannot open this app: one of the two is too old for the other. Update the Flipper, or build \
                 the app again.",
            ),
            (Code::Invalid, "The file came to the SD card damaged. The card may be broken: try another one."),
            (Code::Full, "There is no room for it on the SD card. Delete something there, and try again."),
            (Code::Busy, "The Flipper is busy with something else. Go back to its first screen, and try again."),
        ])
    })
}

/// Closes the app that is open, when it is `one` of those that are in the way.
fn close(device: &Device, one: impl Fn(&str) -> bool) -> Result<(), Error> {
    let open = found(device, "app.status", json!({}))?;
    if open["state"] == "NONE" || !open["id"].as_str().is_some_and(one) {
        return Ok(());
    }
    let closed = found(device, "app.exit", json!({}));
    let advice = [(Code::Busy, "The app is open on the Flipper and cannot close now. Close it there, and try again.")];
    closed.map(drop).map_err(|error| advised(error, &advice))
}

fn run(typed: &ArgMatches, device: impl Fn() -> Result<Device, Error>, is_json: bool) -> Result<Option<Code>, Error> {
    let with = typed.get_one::<String>("with");
    if with.is_some_and(|with| !with.starts_with("/ext/")) {
        let why = "`--with` takes a file on the Flipper, such as /ext/apps_data/notes/a.txt. Copy yours there with `oxi files put`";
        return Err(crate::ask::here(Path::new(given(typed, "with")), why));
    }
    let closes_another = typed.get_flag("replace");
    let package = read(&file(typed))?;
    let device = device()?;
    if let Some(with) = with
        && !device.is_there(with)?
    {
        return Err(crate::ask::here(
            Path::new(with),
            "there is no such file on the Flipper. Copy it there with `oxi files put`",
        ));
    }
    let put = put(&device, &package, closes_another)?;

    let name = &package.name;
    let ends = typed.get_one::<u32>("for").map(|seconds| Duration::from_secs((*seconds).into()));
    let mut began = None;
    let mut wait = Wait::for_the_end().telling(|_| {
        let began = *began.get_or_insert_with(|| {
            // Not on the output, which is for the answer.
            eprintln!("{name} is open on the Flipper. Ctrl+C closes it.");
            Instant::now()
        });
        ends.is_none_or(|ends| began.elapsed() < ends)
    });
    let asked = json!({
        "name": package.id, "text": with.map(String::as_str).unwrap_or_default(), "replace": closes_another,
        "may_be_unsigned": true,
    });
    let advice = [
        NOT_THERE,
        (
            Code::Busy,
            "Something else is open on the Flipper. Close it there, or say --replace to close another app from here.",
        ),
        (Code::Unsupported, "The Flipper cannot open this app. Update the Flipper, or build the app again."),
    ];
    let done = device.run("app.start", asked, &mut wait).map_err(|error| advised(error, &advice))?;
    let Done::Job(mut job) = done else { return Err(Error::NotUnderstood("it opened an app and gave no job for it")) };
    let mut had_to_end = false;
    if problem(&job).is_none() && !has_ended(&job) {
        had_to_end = found(&device, "app.exit", json!({}))?["is_ended"] == true;
        let waited = device.run("job.wait", json!({ "job": job.job }), &mut Wait::for_the_end())?;
        let Done::Job(ended) = waited else { return Err(Error::NotUnderstood("it lost the job of the app")) };
        job = ended;
    }
    if let Some(problem) = problem(&job) {
        return Err(advised(problem.into(), &advice));
    }
    let ended = found_by(&job);
    let refusal = ended["refusal"].as_str().unwrap_or_default();
    let says = match refusal {
        "" if had_to_end => format!("{name} did not close when it was asked to, so the Flipper ended it."),
        "" => format!("{name} closed."),
        _ => format!("{name}: {}", why(refusal)),
    };
    let told = json!({
        "id": package.id, "version": package.version, "replaced_version": put["replaced_version"],
        "refusal": refusal, "had_to_end": had_to_end, "says": says,
    });
    say(&told, is_json, &says);
    Ok((!refusal.is_empty() || had_to_end).then_some(Code::Failed))
}

fn has_ended(job: &Job) -> bool {
    use oxiflipper_client::oxi::job::State;
    !matches!(job.state(), State::Running | State::Stopping)
}

/// What the Flipper says in one word, and what to do about it.
fn why(refusal: &str) -> &'static str {
    match refusal {
        "gone" => "its file is not on the SD card any more. Put it there again.",
        "broken" | "no_manifest" => "its file on the SD card is damaged. Put it there again.",
        "too_old" => "it is too old for the Oxiflipper on this Flipper. Build it again.",
        "too_new" => "it is too new for the Oxiflipper on this Flipper. Update the Flipper.",
        "other_firmware" => "it is for another firmware.",
        "missing" => "it needs something that the Oxiflipper on this Flipper does not have. Update the Flipper.",
        "needs_files" => "it needs files that are not on the SD card. Its README says which.",
        "other_device" => "it is for another device.",
        "not_alone" => "it is a part of another app. Open that one.",
        "too_big" => "it needs more memory than the Flipper has free. Close what else is open, or make it smaller.",
        "stopped" => {
            "it broke, or did not answer, and the Flipper closed it. Too little stack is often why: `app!` in its main.rs \
             says how much it gets."
        }
        _ => "the Flipper did not open it, for a reason that this oxi does not know. Get a newer oxi.",
    }
}

fn list(device: &Device, typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let (mut apps, mut after) = (Vec::new(), 0);
    loop {
        let page = found(device, "app.list", json!({ "query": given(typed, "query"), "after": after }))?;
        apps.extend(page["apps"].as_array().cloned().unwrap_or_default());
        let next = page["next"].as_u64().unwrap_or(0);
        if next <= after {
            break;
        }
        after = next;
    }
    if !typed.get_flag("all") {
        apps.retain(|app| app["path"].as_str().is_some_and(|path| !path.is_empty()));
    }
    let none = "There is no such app on the SD card. Put one there with: oxi app put FILE";
    let said = json!({ "apps": apps });
    say(&said, is_json, &if apps.is_empty() { none.into() } else { text::value(&said) });
    Ok(())
}

fn remove(device: &Device, typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let id = given(typed, "id");
    close(device, |open| open == id)?;
    let asked = json!({ "id": id, "for_good": typed.get_flag("for-good"), "keep_files": typed.get_flag("keep-files") });
    let removed = found(device, "app.delete", asked).map_err(|error| advised(error, &[NOT_THERE]))?;
    let text = match removed["trash"].as_u64() {
        Some(number @ 1..) => format!("{id} is in the trash, with the number {number}."),
        _ => format!("{id} is deleted."),
    };
    say(&removed, is_json, &text);
    Ok(())
}
