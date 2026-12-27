// SPDX-License-Identifier: GPL-3.0-only

//! A host for tests, with the same few functions as `tools/mjs/main.c`. It writes down what a script does the way that
//! mJS does it, so that the two can be compared.

pub mod cases;
#[allow(dead_code, reason = "only what Node and test262 judge needs it")]
pub mod judged;
pub mod show;
pub mod turns;
#[allow(dead_code, reason = "only the sessions need it")]
pub mod world;

use std::fmt::{self, Write};

use oxiflipper_script::{
    CallId, Class, ClassId, Classes, Event, Fault, Loaded, Member, Object, PAGE, Part, Script, Text, Value,
};
use show::{MOST_TEXT, arguments, show};
use turns::{Names, Source, Steps};

/// Finds a file by the name that a script gives.
pub type Files<'f> = &'f dyn Fn(&str) -> Option<Vec<u8>>;

pub static CLASSES: &[Class] = &[
    Class {
        name: "",
        members: &[
            ("print", Member::Function),
            ("show", Member::Function),
            ("delay", Member::Function),
            ("load", Member::Function),
            ("require", Member::Function),
        ],
        is_owned: false,
    },
    Class {
        name: "console",
        members: &[
            ("log", Member::Function),
            ("warn", Member::Function),
            ("error", Member::Function),
            ("debug", Member::Function),
        ],
        is_owned: false,
    },
];

pub fn console() -> ClassId {
    Classes::FIRST.plus(1)
}

const NO_FILE: Fault = Fault::Module(0);
const NO_MODULE: Fault = Fault::Module(1);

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

/// Where a script goes after each run, if it does not stay.
type Spare<'m> = Option<&'m mut [u8]>;

struct Run<'f> {
    files: Files<'f>,
    pieces: Pieces,
    /// The steps of a run.
    steps: u32,
    printed: String,
    /// The names of the files that wait for another one, and the calls that wait for them.
    loading: Vec<(String, CallId)>,
    /// The call that failed last. If the script goes on after that, it waits for no file any more.
    failed: Option<CallId>,
}

/// A file that a script wants.
struct Wanted {
    path: String,
    source: Vec<u8>,
    names: Names,
}

/// What the reader of a file gets to work in: more than any test needs.
pub const SCRATCH: usize = 64 * 1024;

/// How a file is read when that is not what a test is about.
const WHOLE: Pieces = Pieces { steps: 97, page: PAGE, scratch: SCRATCH };

/// Runs a file in so much memory.
pub fn run(name: &str, source: &[u8], memory: &mut [u8], files: Files) -> Outcome {
    run_in(name, source, memory, files, WHOLE)
}

/// The same, with every file in pieces.
pub fn run_in(name: &str, source: &[u8], memory: &mut [u8], files: Files, pieces: Pieces) -> Outcome {
    // A number that no loop of a script has, so that it stops in the middle of everything.
    let run = Run { files, pieces, steps: 97, printed: String::new(), loading: Vec::new(), failed: None };
    run.whole(name, source, memory, None)
}

/// Runs a file a step at a time. After each one the script is put down, and goes on in other memory.
#[allow(dead_code, reason = "one test needs it")]
pub fn run_moved(name: &str, source: &[u8], size: usize, files: Files) -> Outcome {
    let run = Run { files, pieces: WHOLE, steps: 1, printed: String::new(), loading: Vec::new(), failed: None };
    run.whole(name, source, &mut vec![0; size], Some(&mut vec![0; size]))
}

fn set_up(script: &mut Script, name: &str) -> Result<(), Fault> {
    let values = script.values().ok_or(Fault::Busy)?;
    let filename = values.new_text(name.as_bytes())?;
    let folder = values.new_text(b".")?;
    let global = values.global();
    values.set(global, "__filename", filename)?;
    values.set(global, "__dirname", folder)?;
    values.set(global, "console", console().into())?;
    for part in Part::ALL {
        script.offer(part, true);
    }
    Ok(())
}

/// Puts a script down, and takes it up again in the spare memory. Nothing is left where it was.
fn moved<'m>(script: Script<'m>, classes: &'m Classes, spare: &mut Spare<'m>) -> Script<'m> {
    let Some(there) = spare.take() else { return script };
    let here = script.pause();
    there.copy_from_slice(here);
    here.fill(0xff);
    *spare = Some(here);
    Script::resume(there, classes).expect("the script was put down")
}

impl Run<'_> {
    fn whole(mut self, name: &str, source: &[u8], memory: &mut [u8], spare: Spare) -> Outcome {
        let classes = turns::classes(CLASSES);
        let started = Script::new(memory, &classes).and_then(|mut script| set_up(&mut script, name).map(|()| script));
        let script = match started {
            Ok(script) => script,
            Err(fault) => return Outcome { end: words(fault, ""), ..Outcome::default() },
        };
        let script = self.read(script, &classes, name, source, Names::Global);
        let (script, end) = self.go(script, &classes, spare);
        let mut lines = Vec::new();
        while let Some(place) = script.place(lines.len()) {
            lines.push(format!("{}:{}", String::from_utf8_lossy(place.file), place.line));
        }
        Outcome { printed: self.printed, end, trace: lines }
    }

    fn read<'m>(&self, script: Script<'m>, classes: &'m Classes, name: &str, bytes: &[u8], names: Names) -> Script<'m> {
        let Pieces { steps, page, scratch } = self.pieces;
        turns::load(script, classes, &Source { name, bytes, names, page, scratch }, &mut Steps(steps)).0
    }

    fn go<'m>(&mut self, mut script: Script<'m>, classes: &'m Classes, mut spare: Spare<'m>) -> (Script<'m>, String) {
        let mut left = MOST_STEPS;
        // What the file came to. After that there are only jobs.
        let mut end = None;
        loop {
            // A loop that calls the host each time around never pauses, so each turn counts and not each pause.
            left = left.saturating_sub(self.steps);
            if left == 0 || self.printed.len() >= MOST_TEXT {
                return (script, TOO_LONG.to_owned());
            }
            script = moved(script, classes, &mut spare);
            let event = script.run(self.steps);
            if let Event::Call(..) | Event::Returned(..) = event
                && let Some(failed) = self.failed.take()
            {
                self.loading.retain(|loading| loading.1 != failed);
            }
            match event {
                Event::Paused { .. } => {}
                Event::Left(call) => self.loading.retain(|loading| loading.1 != call),
                Event::NeedsCode(_) => classes.bring(Loaded::ALL),
                Event::Needs(part) => {
                    if let Err(fault) = turns::load_part(&mut script, part, &mut Steps(self.pieces.steps)) {
                        script.end(fault);
                    }
                }
                Event::Call(call, class, item) => {
                    let result = match turns::name_of(CLASSES, class, item) {
                        ("", "load") => self.load(&mut script, call),
                        (class, member) => self.call(&mut script, class, member).map(|()| None),
                    };
                    match result {
                        Ok(Some(Wanted { path, source, names })) => {
                            script = self.read(script, classes, &path, &source, names);
                        }
                        Ok(None) => {
                            script.answer(call, Value::UNDEFINED);
                        }
                        Err(fault) => {
                            script.fail(call, fault);
                            self.failed = Some(call);
                        }
                    }
                }
                Event::Returned(_, value) => {
                    if let Some((_, call)) = self.loading.pop() {
                        script.answer(call, value);
                        continue;
                    }
                    let mut text = String::new();
                    let result = script.values().ok_or(Fault::Busy).and_then(|it| show(it, value, None, &mut text));
                    end = Some(match result {
                        Err(fault) => words(fault, ""),
                        Ok(()) if text.len() >= MOST_TEXT => TOO_LONG.to_owned(),
                        Ok(()) => text,
                    });
                }
                Event::Idle => return (script, end.unwrap_or_else(|| "(waits)".to_owned())),
                Event::Failed(fault) => {
                    let subject = String::from_utf8_lossy(script.subject()).into_owned();
                    let mut text = String::new();
                    for (name, _) in &self.loading {
                        let _ = write!(text, "failed to exec file \"{name}\": ");
                    }
                    let words = show::thrown(&mut script).unwrap_or_else(|| words(fault, &subject));
                    return (script, text + &words);
                }
                event => panic!("{event:?} without a reason"),
            }
        }
    }

    /// The file that a script wants, if it names one.
    fn load(&mut self, script: &mut Script, call: CallId) -> Result<Option<Wanted>, Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        let Ok(path) = values.argument::<Text>(0) else { return Ok(None) };
        let path = String::from_utf8_lossy(values.text(path)).into_owned();
        let names = if values.argument::<Object>(1).is_ok() { Names::Argument(1) } else { Names::Global };
        self.loading.push((path.clone(), call));
        let source = (self.files)(&path).ok_or(NO_FILE)?;
        Ok(Some(Wanted { path, source, names }))
    }

    fn call(&mut self, script: &mut Script, class: &str, member: &str) -> Result<(), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        match (class, member) {
            ("console", _) => {
                let _ = write!(self.printed, "[{member}] ");
                show::print(values, &mut self.printed)?;
            }
            (_, "print") => show::print(values, &mut self.printed)?,
            (_, "show") => {
                for (index, value) in arguments(values).into_iter().enumerate() {
                    if index > 0 {
                        self.printed.push(' ');
                    }
                    show(values, value, None, &mut self.printed)?;
                }
                self.printed.push('\n');
            }
            (_, "delay") => {
                values.argument::<f64>(0)?;
            }
            _ => {
                values.argument::<Text>(0)?;
                return Err(NO_MODULE);
            }
        }
        Ok(())
    }
}

fn words(fault: Fault, subject: &str) -> String {
    match fault {
        NO_FILE => "failed to read file".to_owned(),
        NO_MODULE => "module load fail".to_owned(),
        fault => show::words(&fault, subject),
    }
}
