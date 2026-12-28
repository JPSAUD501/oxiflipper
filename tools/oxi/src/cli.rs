// SPDX-License-Identifier: GPL-3.0-only

//! The command line. The commands for the operations of a device come from their definitions, so a new operation is here
//! without a line of code. By hand is only what is about this computer.

use std::{
    ffi::OsString,
    fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

use clap::{Arg, ArgAction, ArgMatches, Command, builder::PossibleValuesParser, value_parser};
use oxiflipper_client::{
    Device, Done, Error, Found, Keys, Operation, Save, Wait, address, event, find, operations,
    oxi::{Job, job::State, problem::Code, problem::Retry},
    pb_gui::{InputKey, InputType},
};
use serde_json::{Map, Value, json};

use crate::{
    app, console, find as finder, log, mcp,
    picture::{self, Picture},
    script,
    simulate::{Act, Clock, Simulator, WORDS},
    text, theme, update,
};

/// What a person does with one command of their own, and not with the operation behind it.
const BY_HAND: [&str; 7] =
    ["hello", "pair", "events.follow", "events.leave", "app.list", "app.delete", "connection.leave"];

const EXAMPLES: &str = "\
Start here:
  oxi devices                                  which Flippers are connected
  oxi pair                                     ask the person to let this computer use it, once
  oxi status
  oxi files list /ext
  oxi files get /ext/infrared/tv.ir            copy a file to this computer
  oxi console                                  type commands on the Flipper itself
  oxi app new \"Lap timer\"                      begin an app of your own
  oxi script new \"Hello\"                       or a script, which needs no tools
  oxi theme pack my-theme                      make a theme out of PNG pictures

With no Flipper at hand, `oxi simulate` runs one, and `--device sim:4242` talks to it.

For a program, --json prints one JSON value: what the operation gives, or {\"problem\": {\"code\", ..}}.
How it ended is also the exit code:
  0  it worked
  1  it did not work
  2  the command makes no sense
  3  there is no device, or the connection was lost
  4  the person has to pair, accept or unlock first
  5  the person stopped it with Back: do not try again until they say so
  6  something else is going on
  7  this device cannot do it";

const UDEV: &str = include_str!("../udev.rules");
const SKILL: &str = include_str!("../skill/SKILL.md");
/// Where a simulated device is when nobody says it.
const PORT: &str = "4242";
/// How often it looks for a device that is waited for.
const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// How often it looks whether a display is still its own.
const GLANCE: Duration = Duration::from_millis(500);

/// Does what the command line says, and gives the exit code.
pub fn run(line: impl IntoIterator<Item = OsString>) -> ExitCode {
    let matches = command().get_matches_from(line);
    let is_json = matches.get_flag("json");
    match obey(&matches, is_json) {
        Ok(None) => ExitCode::SUCCESS,
        // It was said already, with what came of it.
        Ok(Some(code)) => ExitCode::from(exit(code.as_str_name())),
        Err(error) => {
            if is_json {
                print(&problem(&error).to_string());
            } else {
                eprintln!("oxi: {error}");
                if let Some(hint) = hint(error.code()) {
                    eprintln!("{hint}");
                }
            }
            ExitCode::from(exit(error.code()))
        }
    }
}

/// All commands, with their help.
pub fn command() -> Command {
    let device = Arg::new("device").long("device").env("OXI_DEVICE").value_name("ADDRESS").global(true).help(
        "Which one: usb:/dev/ttyACM0, or sim:4242 for a simulated one. Without it, the only one that is connected",
    );
    let json = Arg::new("json")
        .long("json")
        .action(ArgAction::SetTrue)
        .global(true)
        .help("Prints JSON, for a program to read");
    let mut root = Command::new("oxi")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Uses a Flipper Zero with Oxiflipper from a computer")
        .after_help(EXAMPLES)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .args([device, json])
        .subcommand(
            Command::new("devices").about("Lists the Flippers on the cables of this computer. It opens none").arg(
                Arg::new("wait")
                    .long("wait")
                    .value_name("SECONDS")
                    .value_parser(value_parser!(u32))
                    .help("Waits this long for one to come, as after a restart"),
            ),
        )
        .subcommand(
            Command::new("console")
                .about("Opens the line for commands of the Flipper in this terminal, until Ctrl+]")
                .long_about(
                    "Opens the line for commands of the Flipper in this terminal, until Ctrl+]. Type `help` there. It works \
                     with other firmwares too. When its input is a file or another program, it types each line there once \
                     the one before is done, and leaves after the last. So `echo log | oxi console` shows the log until \
                     Ctrl+C.",
                ),
        )
        .subcommand(
            Command::new("pair")
                .about("Asks the person, on the Flipper, to let this computer use it")
                .long_about(
                    "Asks the person, on the Flipper, to let this computer use it. Both show the same four digits. From \
                     then on oxi, and every agent that uses it on this computer, reads, writes and sends without another \
                     question. The display shows when someone acts, and Back stops them.",
                )
                .arg(Arg::new("name").long("name").help("The name that the Flipper shows. At most 32 plain letters")),
        )
        .subcommand(
            Command::new("unpair").about("Gives the pairing of this computer back. After that the Flipper asks again"),
        )
        .subcommand(
            Command::new("events")
                .about("Prints what changes on the Flipper, as it happens, until Ctrl+C")
                .arg(
                    Arg::new("after")
                        .long("after")
                        .value_parser(value_parser!(u32))
                        .default_value("0")
                        .help("Only what came after the event with this number"),
                ),
        );
    for group in groups() {
        let of_group = operations().iter().filter(|known| is_generated(known) && group_of(known) == group);
        // What this computer does by itself, or out of several operations.
        let by_hand = match group {
            "app" => app::commands(),
            "files" => vec![get(), put()],
            "find" => vec![finder::keys()],
            "log" => vec![log::command().hide(of_group.clone().all(|known| known.is_planned))],
            "script" => script::commands(),
            "update" => update::commands(),
            "screen" => vec![draw()],
            _ => Vec::new(),
        };
        let is_planned = by_hand.iter().all(Command::is_hide_set) && of_group.clone().all(|known| known.is_planned);
        let command = match of_group.clone().next() {
            Some(alone) if !alone.name.contains('.') => command_of(alone, group),
            _ => {
                let inner = of_group.map(|known| command_of(known, known.name.split('.').nth(1).unwrap_or(known.name)));
                let inner = inner.chain(by_hand);
                let names = inner.clone().filter(|command| !command.is_hide_set());
                let names: Vec<_> = names.map(|command| command.get_name().to_owned()).collect();
                let mut command = Command::new(group)
                    .about(format!("{}: {}", about(group), names.join(", ")))
                    .subcommand_required(true)
                    .arg_required_else_help(true)
                    .subcommands(inner);
                if group == "screen" {
                    let save = Arg::new("save")
                        .long("save")
                        .value_name("FILE")
                        .value_parser(value_parser!(PathBuf))
                        .help("Saves it as a PNG, and does not draw it here");
                    command = command.mut_subcommand("image", |image| image.arg(save));
                }
                command
            }
        };
        root = root.subcommand(command.hide(is_planned));
    }
    root.subcommand(theme::command())
    .subcommand(
        Command::new("mcp")
            .about("Serves the Flipper to a model, as an MCP server on this program's input and output")
            .long_about(
                "Serves the Flipper to a model, as an MCP server on this program's input and output. An agent starts it: \
                 give it the command `oxi mcp`. Run `oxi pair` once before.",
            )
            .arg(planned("Also offers what no firmware does yet. It is for whoever builds that")),
    )
    .subcommand(
        Command::new("simulate")
            .about("Runs a Flipper with no hardware on this computer. You hold its keys by typing")
            .after_help(words())
            .arg(
                Arg::new("port")
                    .long("port")
                    .value_parser(value_parser!(u16))
                    .default_value(PORT)
                    .help("Where it listens, on this computer alone"),
            )
            .arg(planned("Also does what no firmware does yet, such as the login key, the lost tag, apps and updates")),
    )
    .subcommand(Command::new("skill").about("Prints the skill that teaches an agent to use oxi"))
    .subcommand(
        Command::new("udev")
            .about("Prints the rules that let you use a Flipper on Linux without root")
            .after_help("Install them with:\n  oxi udev | sudo tee /etc/udev/rules.d/42-oxiflipper.rules\n  sudo udevadm control --reload && sudo udevadm trigger"),
    )
}

fn planned(help: &'static str) -> Arg {
    Arg::new("planned").long("planned").action(ArgAction::SetTrue).help(help)
}

fn get() -> Command {
    Command::new("get").about("Copies a file from the Flipper to this computer").args([
        Arg::new("path").required(true).help("The file on the Flipper"),
        Arg::new("to")
            .value_parser(value_parser!(PathBuf))
            .help("The file here. Without it, the same name in this folder. \"-\" is the output"),
        Arg::new("over").long("over").action(ArgAction::SetTrue).help("Writes over the file that is here"),
    ])
}

fn put() -> Command {
    Command::new("put").about("Copies a file from this computer to the Flipper").args([
        Arg::new("from").required(true).value_parser(value_parser!(PathBuf)).help("The file here"),
        Arg::new("path").required(true).help("The whole path on the Flipper"),
        Arg::new("over").long("over").action(ArgAction::SetTrue).help("Writes over the file that is there"),
    ])
}

fn draw() -> Command {
    Command::new("draw")
        .about("Shows a picture on the display, and prints the keys, until Back or Ctrl+C")
        .long_about(
            "Shows a picture on the display, and prints the keys that the person presses, until Ctrl+C. The Flipper first \
             says who has the display. Back takes it back there, and then this ends with exit code 5.",
        )
        .arg(
            Arg::new("picture")
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("A PNG of 128 by 64 dots. What is dark is drawn"),
        )
}

fn words() -> String {
    let lines = WORDS.iter().map(|(word, does)| format!("  {word:<27}{does}"));
    let lines: Vec<_> = lines.collect();
    format!("Type, where it runs:\n{}\n\nIt also ends when its input does.", lines.join("\n"))
}

fn is_generated(operation: &Operation) -> bool {
    !BY_HAND.contains(&operation.name)
}

fn group_of(operation: &Operation) -> &'static str {
    operation.name.split('.').next().unwrap_or(operation.name)
}

fn groups() -> Vec<&'static str> {
    let mut groups = Vec::new();
    for group in operations().iter().filter(|known| is_generated(known)).map(group_of) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

fn about(group: &str) -> String {
    let mut letters = group.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The command of an operation, out of its schema.
fn command_of(operation: &Operation, name: &'static str) -> Command {
    let mut said = operation.description.trim_end_matches('.').to_owned();
    if operation.is_planned {
        said += ". No firmware does this yet";
    }
    let required = operation.input["required"].as_array().cloned().unwrap_or_default();
    let fields = operation.input["properties"].as_object().into_iter().flatten();
    let args = fields.map(|(field, schema)| {
        let mut help = schema["description"].as_str().unwrap_or_default().to_owned();
        let mut arg = Arg::new(field.clone()).value_name(field.to_uppercase());
        arg = match required.contains(&json!(field)) {
            true => arg.required(true),
            false => arg.long(field.replace('_', "-")),
        };
        arg = match (schema["type"].as_str(), schema["enum"].as_array()) {
            (Some("boolean"), _) => arg.action(ArgAction::SetTrue),
            (Some("integer"), _) => {
                let [least, most] = ["minimum", "maximum"].map(|end| schema[end].as_i64().unwrap_or(0));
                arg.value_parser(value_parser!(i64).range(least..=most)).allow_negative_numbers(least < 0)
            }
            (_, Some(choices)) => {
                let choices = choices.iter().filter_map(Value::as_str).map(as_word);
                arg.value_parser(PossibleValuesParser::new(choices))
            }
            _ => arg,
        };
        if schema["contentEncoding"] == "base64" {
            help += " In base64.";
        }
        arg.help(help.trim().to_owned())
    });
    // It is there for `oxi simulate --planned`, and the help promises only what works.
    Command::new(name).about(said).args(args).hide(operation.is_planned)
}

/// "LONG_NAME" is typed as "long-name".
fn as_word(choice: &str) -> String {
    choice.to_lowercase().replace('_', "-")
}

/// The other way round: what an operation takes, out of what was typed.
fn arguments(operation: &Operation, typed: &ArgMatches) -> Value {
    let fields = operation.input["properties"].as_object().into_iter().flatten();
    let given = fields.filter_map(|(field, schema)| {
        let value = match (schema["type"].as_str(), schema["enum"].is_array()) {
            (Some("boolean"), _) => json!(typed.get_flag(field)),
            (Some("integer"), _) => json!(typed.get_one::<i64>(field)?),
            (_, true) => json!(typed.get_one::<String>(field)?.to_uppercase().replace('-', "_")),
            _ => json!(typed.get_one::<String>(field)?),
        };
        Some((field.clone(), value))
    });
    Value::Object(given.collect::<Map<_, _>>())
}

/// Gives a code when what was asked came to an end that is not good, and that was printed already.
fn obey(matches: &ArgMatches, is_json: bool) -> Result<Option<Code>, Error> {
    let named = matches.get_one::<String>("device").map(String::as_str);
    let device = || Ok::<_, Error>(Device::new(address(named)?, Keys::of_this_person()?));
    let Some((group, inner)) = matches.subcommand() else { return Ok(None) };
    match (group, inner.subcommand()) {
        ("devices", _) => devices(named, inner.get_one::<u32>("wait").copied(), is_json)?,
        ("console", _) => console::open(&address(named)?)?,
        ("pair", _) => pair(&device()?, inner.get_one::<String>("name"), is_json)?,
        ("unpair", _) => {
            device()?.unpair()?;
            say(&json!({}), is_json, "The pairing is gone. `oxi pair` asks for a new one.");
        }
        ("events", _) => {
            for heard in device()?.events(inner.get_one::<u32>("after").copied().unwrap_or(0))? {
                let mut heard = event(&heard?);
                if !is_json {
                    print(&text::event(&heard));
                    continue;
                }
                if let Some(job) = heard.get_mut("job") {
                    with_words(job);
                }
                if let Some(stopped) = heard.get_mut("stopped") {
                    stopped["says"] = json!(text::stopped(stopped));
                }
                print(&heard.to_string());
            }
        }
        ("mcp", _) => {
            mcp::serve(named.map(Into::into), inner.get_flag("planned")).map_err(|why| here("mcp", why))?;
        }
        ("simulate", _) => {
            let port = inner.get_one::<u16>("port").copied().unwrap_or_default();
            simulate(port, inner.get_flag("planned")).map_err(|why| here(&format!("sim:{port}"), why))?;
        }
        ("skill", _) => print(SKILL.trim_end()),
        ("udev", _) => print(UDEV.trim_end()),
        ("theme", Some((action, typed))) => {
            let answer = theme::obey(action, typed)?;
            say(&answer.value, is_json, &answer.text);
            return Ok((!answer.is_right).then_some(Code::Failed));
        }
        ("files", Some(("get", typed))) => copy_here(&device()?, typed, is_json)?,
        ("files", Some(("put", typed))) => copy_there(&device()?, typed, is_json)?,
        ("screen", Some(("draw", typed))) => show_there(device, typed, is_json)?,
        ("find", Some(("keys", typed))) => {
            let (made, text) = finder::make(typed, device)?;
            say(&made, is_json, &text);
        }
        ("update", Some(("send", typed))) => return update::send(typed, device, is_json),
        ("log", Some(("follow", typed))) => {
            let device = device()?;
            let read = |asked| match device.run("log.read", asked, &mut Wait::for_the_end())? {
                Done::Job(job) => Ok(Some(*job)),
                _ => Ok(None),
            };
            let last = log::follow(&log::level(typed), read, |new| {
                if is_json {
                    print(&json!({ "lines": new.lines, "last": new.last, "lost": new.lost }).to_string());
                    return;
                }
                if new.lost > 0 {
                    eprintln!("{} lines are gone.", new.lost);
                }
                print(new.lines.trim_end());
            })?;
            let Some(last) = last else { return Ok(None) };
            // What it found is printed already.
            let last = Job { found: None, ..last };
            let said = oxiflipper_client::job(&last);
            print(&if is_json { said.to_string() } else { text::job(&said) });
            return Ok(ended(&last));
        }
        (_, action) => {
            if let ("app", Some((action, typed))) = (group, action)
                && let Some(done) = app::obey(action, typed, device, is_json)
            {
                return done;
            }
            if let ("script", Some((action, typed))) = (group, action)
                && let Some(done) = script::obey(action, typed, device, is_json)
            {
                return done;
            }
            let (name, typed) = match action {
                Some((action, typed)) => (format!("{group}.{action}"), typed),
                None => (group.to_owned(), inner),
            };
            let operation = operations().iter().find(|known| known.name == name);
            let operation = operation.ok_or(Error::Refused(oxiflipper_client::Refused::Unknown))?;
            let device = device()?;
            let done = device.run(operation.name, arguments(operation, typed), &mut wait())?;
            return show(operation, done, typed, is_json);
        }
    }
    Ok(None)
}

fn show(operation: &Operation, done: Done, typed: &ArgMatches, is_json: bool) -> Result<Option<Code>, Error> {
    if let Done::Job(job) = &done {
        let mut said = oxiflipper_client::job(job);
        if is_json {
            with_words(&mut said);
            print(&said.to_string());
        } else {
            print(&text::job(&said));
        }
        return Ok(ended(job));
    }
    if let Done::Image(image) = &done {
        let picture = Picture::read(image).ok_or(Error::NotUnderstood("it holds its picture in a way that is new"))?;
        if let Some(path) = typed.get_one::<PathBuf>("save") {
            let png = picture.as_png().map_err(|why| here(&path.to_string_lossy(), io::Error::other(why)))?;
            fs::write(path, png).map_err(|why| Error::Here { path: path.clone(), why })?;
            say(&json!({ "saved": path }), is_json, &format!("Saved in {}.", path.display()));
            return Ok(None);
        }
        if !is_json {
            print(&picture.as_text());
            return Ok(None);
        }
    }
    let said = done.into_json();
    if is_json {
        print(&said.to_string());
    } else if operation.name == "files.read" {
        file(&said);
    } else {
        print(&text::value(&said));
    }
    Ok(None)
}

/// Why a job ended is a code, and a program reads what it means beside it.
fn with_words(job: &mut Value) {
    if let Some(why) = text::why(&job["problem"]) {
        job["problem"]["says"] = json!(why);
    }
}

/// A file as it is, so that it can go on to another program.
fn file(said: &Value) {
    if said["is_text"] != true {
        eprintln!("It is not text. Copy it to this computer with: oxi files get");
        return;
    }
    let _ = write!(io::stdout(), "{}", said["text"].as_str().unwrap_or_default());
    if said["has_more"] == true {
        eprintln!("There is more. Read on with: --skip {}", said["next"]);
    }
}

fn ended(job: &Job) -> Option<Code> {
    let code = job.problem.as_ref().map(|problem| problem.code());
    match job.state() {
        State::Done | State::Running | State::Stopping => None,
        State::Stopped | State::Failed => code.filter(|code| *code != Code::None).or(Some(Code::Failed)),
    }
}

/// Until the job ends, and a person sees how far it is.
fn wait<'a>() -> Wait<'a> {
    let shows = io::stderr().is_terminal();
    let mut last = 0;
    Wait::for_the_end().telling(move |job| {
        if shows && job.done != last {
            last = job.done;
            eprint!("\r{} {}", job.operation, text::progress(job.done, job.total));
            if job.done == job.total {
                eprintln!();
            }
        }
        true
    })
}

fn devices(named: Option<&str>, wait: Option<u32>, is_json: bool) -> Result<(), Error> {
    let look = || match named {
        Some(named) => find().into_iter().filter(|found| found.address.to_string() == named).collect(),
        None => find(),
    };
    let mut found = look();
    if let Some(seconds) = wait {
        let start = Instant::now();
        while found.is_empty() {
            if start.elapsed() > Duration::from_secs(seconds.into()) {
                return Err(Error::NoDevice);
            }
            thread::sleep(LOOK_AGAIN);
            found = look();
        }
    }
    if is_json {
        let device = |found: &Found| json!({ "address": found.address.to_string(), "name": found.name });
        print(&json!({ "devices": found.iter().map(device).collect::<Vec<_>>() }).to_string());
    } else if found.is_empty() {
        print("No Flipper is connected. Plug one in, or run `oxi simulate`.");
    } else {
        found.iter().for_each(|found| print(&format!("{}  {}", found.address, found.name)));
    }
    Ok(())
}

fn pair(device: &Device, name: Option<&String>, is_json: bool) -> Result<(), Error> {
    let greeting = device.greeting()?;
    if greeting.hello.is_some_and(|hello| hello.is_paired) {
        let program = greeting.program.unwrap_or_default();
        say(&json!({ "program": program }), is_json, &format!("It is paired already, as \"{program}\"."));
        return Ok(());
    }
    let program = name.cloned().unwrap_or_else(own_name);
    let code = getrandom::u32().map_err(|why| here("chance", io::Error::other(why)))? % 10_000;
    // Not on the output, which is for the answer.
    eprintln!("The Flipper shows a question from \"{program}\" with the code {code:04}.");
    eprintln!("If it is the same code, answer yes there.");
    device.pair(&program, code)?;
    say(&json!({ "program": program }), is_json, &format!("Paired as \"{program}\"."));
    Ok(())
}

/// What the person reads in the question. Two computers have two names, or the second would take the place of the first.
fn own_name() -> String {
    let host = gethostname::gethostname().to_string_lossy().into_owned();
    let host: String = host.chars().filter(char::is_ascii_graphic).take(25).collect();
    if host.is_empty() { "oxi".into() } else { format!("oxi on {host}") }
}

fn copy_here(device: &Device, typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let path = given(typed, "path");
    let name = path.rsplit('/').next().unwrap_or(path);
    let to = typed.get_one::<PathBuf>("to").cloned().unwrap_or_else(|| name.into());
    let to = if to.is_dir() { to.join(name) } else { to };
    let is_output = to.as_os_str() == "-";
    if !is_output && !typed.get_flag("over") && to.exists() {
        let why = io::Error::new(io::ErrorKind::AlreadyExists, "it is there already. Say --over to write over it");
        return Err(Error::Here { path: to, why });
    }
    let content = device.read_file(path)?;
    if is_output {
        return io::stdout().write_all(&content).map_err(|why| Error::Here { path: to, why });
    }
    fs::write(&to, &content).map_err(|why| Error::Here { path: to.clone(), why })?;
    let said = format!("Saved in {} ({} bytes).", to.display(), content.len());
    say(&json!({ "saved": to, "size": content.len() }), is_json, &said);
    Ok(())
}

fn copy_there(device: &Device, typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let path = given(typed, "path");
    let from = typed.get_one::<PathBuf>("from").cloned().unwrap_or_default();
    let content = fs::read(&from).map_err(|why| Error::Here { path: from, why })?;
    device.save(path, &content, if typed.get_flag("over") { Save::Over } else { Save::New })?;
    let said = format!("Saved in {path} ({} bytes), and compared.", content.len());
    say(&json!({ "size": content.len() }), is_json, &said);
    Ok(())
}

/// It only comes back when the display was taken, or could not be had.
fn show_there(device: impl FnOnce() -> Result<Device, Error>, typed: &ArgMatches, is_json: bool) -> Result<(), Error> {
    let from = typed.get_one::<PathBuf>("picture").cloned().unwrap_or_default();
    let read = fs::read(&from).and_then(|file| picture::from_png(&file));
    let picture = read.map_err(|why| Error::Here { path: from, why })?;
    let display = device()?.lend(&picture)?;
    loop {
        let Some((key, r#type)) = display.key(GLANCE)? else { continue };
        let name = key.as_str_name();
        match r#type {
            _ if is_json => print(&json!({ "key": name, "type": r#type.as_str_name() }).to_string()),
            InputType::Short => print(&name.to_lowercase()),
            InputType::Long => print(&format!("hold {}", name.to_lowercase())),
            InputType::Press | InputType::Release | InputType::Repeat => {}
        }
        // On another firmware nothing else would give the person their display back.
        if (key, r#type) == (InputKey::Back, InputType::Short) {
            return Ok(());
        }
    }
}

pub(crate) fn given<'a>(typed: &'a ArgMatches, name: &str) -> &'a str {
    typed.get_one::<String>(name).map(String::as_str).unwrap_or_default()
}

fn simulate(port: u16, is_planned: bool) -> io::Result<()> {
    let (device, notices) = Simulator::start(port, is_planned, Clock::Real)?;
    let address = device.address();
    println!("A simulated Flipper runs at {address}. Use it from another terminal:");
    println!("  oxi --device {address} pair");
    println!("Here you are the person who holds it. Type `help` for the words, and `quit` to end.");
    thread::spawn(move || notices.iter().for_each(|notice| println!("{notice}")));
    for line in io::stdin().lines() {
        match line?.trim() {
            "" => {}
            "quit" => break,
            "help" => println!("{}", words()),
            "show" => println!("{}", device.show()),
            word => match word.parse::<Act>() {
                Ok(act) => device.act(act),
                Err(()) => println!("There is no \"{word}\". Type `help` for the words."),
            },
        }
    }
    Ok(())
}

/// Whoever reads may be gone, as with `head`, and then there is nobody to tell.
fn print(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

pub(crate) fn say(value: &Value, is_json: bool, text: &str) {
    print(&if is_json { value.to_string() } else { text.to_owned() });
}

fn here(what: &str, why: io::Error) -> Error {
    Error::Here { path: what.into(), why }
}

/// An error, as a program reads it.
fn problem(error: &Error) -> Value {
    let retry = Retry::as_str_name(&error.retry());
    let (about, subject) = error.about();
    json!({ "problem": {
        "code": error.code(),
        "retry": retry,
        "job": error.job(),
        "again_after_ms": error.again_after_ms(),
        "about": about.as_str_name(),
        "subject": subject,
        "says": error.to_string(),
    } })
}

fn hint(code: &str) -> Option<&'static str> {
    Some(match code {
        "NOT_PAIRED" => "Pair this computer with: oxi pair",
        "LOCKED" => "Unlock the Flipper and try again.",
        "REFUSED" => "To be asked again, plug the cable in again.",
        "BUSY" => "See what goes on with: oxi status",
        _ => return None,
    })
}

fn exit(code: &str) -> u8 {
    match code {
        "INVALID" => 2,
        "NO_DEVICE" | "SEVERAL_DEVICES" | "PORT_TAKEN" | "NO_BLUETOOTH" | "LINK_LOST" => 3,
        "NOT_PAIRED" | "REFUSED" | "NOT_ANSWERED" | "LOCKED" | "SHUT_OUT" => 4,
        "STOPPED_BY_PERSON" => 5,
        "BUSY" => 6,
        "UNSUPPORTED" | "OTHER_FIRMWARE" => 7,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_one_that_clap_accepts() {
        command().debug_assert();
    }

    #[test]
    fn every_operation_can_be_typed() {
        for operation in operations().iter().filter(|operation| is_generated(operation)) {
            for (field, schema) in operation.input["properties"].as_object().into_iter().flatten() {
                let is_known = match schema["type"].as_str() {
                    Some("string" | "boolean") => true,
                    Some("integer") => schema["minimum"].is_i64() && schema["maximum"].is_i64(),
                    _ => false,
                };
                assert!(is_known, "teach `command_of` and `arguments` to take {field} of {}: {schema}", operation.name);
            }
        }
    }

    #[test]
    fn what_is_typed_becomes_what_the_operation_takes() {
        let typed =
            command().get_matches_from(["oxi", "signal", "send", "/ext/tv.ir", "--button", "Power", "--times", "2"]);
        let (_, group) = typed.subcommand().expect("a group");
        let (_, action) = group.subcommand().expect("an action");
        let operation = |name| operations().iter().find(|known| known.name == name).expect("an operation");
        let expected = json!({ "path": "/ext/tv.ir", "button": "Power", "times": 2, "is_held": false });
        assert_eq!(arguments(operation("signal.send"), action), expected);

        let typed = command().get_matches_from(["oxi", "tag", "read", "--technology", "nfc"]);
        let action = typed.subcommand().and_then(|(_, group)| group.subcommand()).expect("an action").1;
        assert_eq!(arguments(operation("tag.read"), action), json!({ "technology": "NFC" }));
    }
}
