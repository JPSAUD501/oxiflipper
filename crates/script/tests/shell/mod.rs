// SPDX-License-Identifier: GPL-3.0-only

//! A host for tests, with the same few functions as `tools/mjs/main.c`. It writes down what a script does the way that
//! mJS does it, so that the two can be compared.

pub mod cases;
#[allow(dead_code, reason = "only what Node and test262 judge needs it")]
pub mod judged;
pub mod show;
#[allow(dead_code, reason = "only the sessions need it")]
pub mod world;

use std::fmt::{self, Write};

use oxiflipper_script::{
    Class, Event, Failure, Fault, Host, Kind, Member, Object, PAGE, Reader, Reading, Script, Text, Value,
};
use show::{MOST_TEXT, Names, show};

/// Finds a file by the name that a script gives.
pub type Files<'f> = &'f dyn Fn(&str) -> Option<Vec<u8>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Function {
    Print(&'static str),
    Show,
    Delay,
    Load,
    Require,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Module {
    Global,
    Console,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Broken {
    NoFile,
    NoModule,
}

pub struct Shell;

impl Host for Shell {
    type Function = Function;
    type Class = Module;
    type Fault = Broken;

    const CLASSES: &'static [Class<Module, Function>] = &[
        Class {
            name: Module::Global,
            members: &[
                ("print", Member::Function(Function::Print(""))),
                ("show", Member::Function(Function::Show)),
                ("delay", Member::Function(Function::Delay)),
                ("load", Member::Function(Function::Load)),
                ("require", Member::Function(Function::Require)),
            ],
            dropped: None,
        },
        Class {
            name: Module::Console,
            members: &[
                ("log", Member::Function(Function::Print("[log] "))),
                ("warn", Member::Function(Function::Print("[warn] "))),
                ("error", Member::Function(Function::Print("[error] "))),
                ("debug", Member::Function(Function::Print("[debug] "))),
            ],
            dropped: None,
        },
    ];
}

/// What a script printed, and how it ended: a value, or an error with the lines it went through.
#[derive(PartialEq, Debug, Default)]
pub struct Outcome {
    pub printed: String,
    pub end: String,
    pub trace: Vec<String>,
}

/// The lines of the way to an error that are worth writing down.
const MOST_LINES: usize = 8;

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}= {}", self.printed, self.end)?;
        self.trace.iter().take(MOST_LINES).try_for_each(|line| writeln!(f, "at {line}"))?;
        if self.trace.len() > MOST_LINES { writeln!(f, "at ...") } else { Ok(()) }
    }
}

impl Outcome {
    /// Reads what `tools/mjs/main.c` prints. It names a wrong argument, where we count, and it does not give a line of its
    /// own to a file that makes no sense.
    #[allow(dead_code, reason = "a test only reads what was recorded")]
    pub fn of_mjs(output: &str) -> Self {
        let output = output.replace('\r', "");
        let mut outcome = Self::default();
        let mut is_over = false;
        for line in output.lines() {
            if let Some(end) = line.strip_prefix("= ") {
                end.clone_into(&mut outcome.end);
                is_over = true;
            } else if let Some(place) = line.strip_prefix("\tat ") {
                outcome.trace.push(place.to_owned());
            } else if !is_over {
                outcome.printed += line;
                outcome.printed.push('\n');
            } else if !line.is_empty() {
                outcome.end += "\n";
                outcome.end += line;
            }
        }
        if let Some((head, rest)) = outcome.end.split_once("parse error at line ")
            && let Some((line, near)) = rest.split_once(": ")
        {
            outcome.trace.push(format!("{}:{line}", cases::FILE));
            outcome.end = format!("{head}parse error: {near}");
        }
        if let Some((name, rest)) = outcome.end.split_once(" should be a")
            && !name.contains(' ')
            && name != "this"
        {
            outcome.end = format!("argument should be a{rest}");
        }
        if outcome.end.starts_with("missing argument ") {
            "missing argument".clone_into(&mut outcome.end);
        }
        outcome
    }
}

/// Where a run ends that would go on for ever.
const MOST_STEPS: u32 = 3_000_000;
/// It has no objects of its own.
const NOBODY: Names<Shell> = None;
const TOO_LONG: &str = "(too long)";

/// How a file is given to its reader.
#[derive(Clone, Copy)]
pub struct Pieces {
    /// The steps of each turn.
    pub steps: u32,
    /// The most bytes of the file at a time.
    pub page: usize,
    /// The bytes that the reader has to work in.
    pub scratch: usize,
}

struct Run<'f> {
    files: Files<'f>,
    pieces: Pieces,
    printed: String,
    /// The names of the files that wait for another one.
    loading: Vec<String>,
}

type Answer = Result<Value, Failure<Broken>>;

/// Runs a file in so much memory.
pub fn run(name: &str, source: &[u8], memory: &mut [u8], files: Files) -> Outcome {
    run_in(name, source, memory, files, Pieces { steps: 97, page: PAGE, scratch: SCRATCH })
}

/// The same, with every file in pieces.
pub fn run_in(name: &str, source: &[u8], memory: &mut [u8], files: Files, pieces: Pieces) -> Outcome {
    let mut run = Run { files, pieces, printed: String::new(), loading: Vec::new() };
    let mut script = match Script::<Shell>::new(memory) {
        Ok(script) => script,
        Err(fault) => return Outcome { end: words(&fault.into(), "", None), ..Outcome::default() },
    };
    let (end, trace) = match run.start(&mut script, name, source) {
        Ok(value) => (run.go(&mut script, value), true),
        Err(fault) => (words(&fault, "", None), true),
    };
    let mut lines = Vec::new();
    while trace && let Some(place) = script.place(lines.len()) {
        lines.push(format!("{}:{}", String::from_utf8_lossy(place.file), place.line));
    }
    Outcome { printed: run.printed, end, trace: lines }
}

impl Run<'_> {
    fn start(&mut self, script: &mut Script<Shell>, name: &str, source: &[u8]) -> Result<(), Failure<Broken>> {
        let filename = script.new_text(name.as_bytes())?;
        let folder = script.new_text(b".")?;
        let console = script.module(Module::Console);
        let global = script.global();
        script.set(global, "__filename", filename)?;
        script.set(global, "__dirname", folder)?;
        script.set(global, "console", console)?;
        Ok(start_in(script, name, source, None, self.pieces)?)
    }

    fn go(&mut self, script: &mut Script<Shell>, (): ()) -> String {
        let mut left = MOST_STEPS;
        loop {
            // A loop that calls the host each time around never pauses, so each turn counts and not each pause.
            left = left.saturating_sub(97);
            if left == 0 || self.printed.len() >= MOST_TEXT {
                return TOO_LONG.to_owned();
            }
            // A number that no loop of a script has, so that it stops in the middle of everything.
            match script.run(97) {
                Event::Paused => {}
                Event::Call(Function::Load) => match self.load(script) {
                    Ok(true) => {}
                    Ok(false) => script.answer(Value::UNDEFINED),
                    Err(failure) => script.fail(failure),
                },
                Event::Call(function) => match self.call(script, function) {
                    Ok(value) => script.answer(value),
                    Err(failure) => script.fail(failure),
                },
                Event::Returned(value) => {
                    if self.loading.pop().is_none() {
                        let mut text = String::new();
                        return match show(script, value, NOBODY, &mut text) {
                            Err(fault) => words(&fault.into(), "", None),
                            Ok(()) if text.len() >= MOST_TEXT => TOO_LONG.to_owned(),
                            Ok(()) => text,
                        };
                    }
                    script.answer(value);
                }
                Event::Failed(failure) => {
                    let wrong = script.arguments().find(|value| matches!(script.kind(*value), Kind::Function));
                    let subject = String::from_utf8_lossy(script.subject()).into_owned();
                    let mut text = String::new();
                    for name in &self.loading {
                        let _ = write!(text, "failed to exec file \"{name}\": ");
                    }
                    return text + &words(&failure, &subject, wrong);
                }
                event => panic!("{event:?} without a reason"),
            }
        }
    }

    /// Starts a file, or says that there is none to start.
    fn load(&mut self, script: &mut Script<Shell>) -> Result<bool, Failure<Broken>> {
        let Ok(path) = script.argument::<Text>(0) else { return Ok(false) };
        let path = String::from_utf8_lossy(script.text(path)).into_owned();
        let names = script.argument::<Object>(1).ok();
        self.loading.push(path.clone());
        let source = (self.files)(&path).ok_or(Broken::NoFile).map_err(Failure::Module)?;
        start_in(script, &path, &source, names, self.pieces)?;
        Ok(true)
    }

    fn call(&mut self, script: &mut Script<Shell>, function: Function) -> Answer {
        match function {
            Function::Print(prefix) => {
                self.printed += prefix;
                show::print(script, &mut self.printed)?;
            }
            Function::Show => {
                let values: Vec<Value> = script.arguments().collect();
                for (index, value) in values.into_iter().enumerate() {
                    if index > 0 {
                        self.printed.push(' ');
                    }
                    show(script, value, NOBODY, &mut self.printed)?;
                }
                self.printed.push('\n');
            }
            Function::Delay => {
                script.argument::<f64>(0)?;
            }
            Function::Require => {
                script.argument::<Text>(0)?;
                return Err(Failure::Module(Broken::NoModule));
            }
            Function::Load => unreachable!("load has its own way"),
        }
        Ok(Value::UNDEFINED)
    }
}

/// What the reader of a file gets to work in: more than any test needs.
pub const SCRATCH: usize = 64 * 1024;

/// Reads a file, for so many steps at a time, and starts it.
pub fn start<H: Host>(
    script: &mut Script<H>,
    name: &str,
    source: &[u8],
    names: Option<Object>,
    steps: u32,
) -> Result<(), Fault> {
    start_in(script, name, source, names, Pieces { steps, page: PAGE, scratch: SCRATCH })
}

fn start_in<H: Host>(
    script: &mut Script<H>,
    name: &str,
    source: &[u8],
    names: Option<Object>,
    pieces: Pieces,
) -> Result<(), Fault> {
    let mut scratch = vec![0; pieces.scratch];
    let mut reader = script.open(name.as_bytes(), &mut scratch, names)?;
    while read(script, &mut reader, source, pieces.steps, pieces.page) != Reading::Done {}
    script.start(reader);
    Ok(())
}

/// One turn of a reader, which gets so many bytes of the file if it wants them.
pub fn read<H: Host>(
    script: &mut Script<H>,
    reader: &mut Reader,
    source: &[u8],
    steps: u32,
    page: usize,
) -> Reading {
    let reading = script.read(reader, steps);
    if let Reading::Page(at) = reading {
        let rest = &source[at as usize..];
        reader.give(&rest[..rest.len().min(page)]);
    }
    reading
}

fn words(failure: &Failure<Broken>, subject: &str, wrong: Option<Value>) -> String {
    match failure {
        Failure::Module(Broken::NoFile) => "failed to read file".to_owned(),
        Failure::Module(Broken::NoModule) => "module load fail".to_owned(),
        Failure::Script(fault) => show::words(fault, subject, wrong),
    }
}
