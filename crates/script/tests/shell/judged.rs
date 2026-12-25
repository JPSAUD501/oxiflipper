// SPDX-License-Identifier: GPL-3.0-only

//! Scripts in the JavaScript and the TypeScript of today, and whether our engine does with them what Node does.
//! `tools/script-judges` records the answers.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use oxiflipper_golden::{Golden, unquote};
use oxiflipper_script::{Event, Failure, Fault, Script, Value};

use super::cases::{self, Case};
use super::{Broken, Function, Module, Shell, show, start};

/// The files of `tests/modern`.
pub const TOPICS: &[&str] =
    &["errors", "iteration", "jobs", "library", "names", "noticed", "objects", "ours", "parts", "syntax", "values"];
/// What a case says where the judges do not agree, and Node does what the standard wants.
pub const AS_NODE: &str = "as Node\n";
/// The cases of section after section of the grammar of types, and files that others wrote.
pub const TYPES: &str = "types";
pub const FIXTURES: &str = "types/ts-blank-space";
pub const PROGRAMS: &str = "programs";

const MEMORY: usize = 128 * 1024;
/// Where a run ends that would go on for ever.
const MOST_STEPS: u32 = 2_000_000;
const STEPS: u32 = 97;

/// A script, and what has to come out of it.
pub struct Judged {
    /// Where it is, as `modern/values: name`.
    pub name: String,
    /// The name of the file says which language it is.
    pub file: String,
    pub source: String,
    pub meant: Meant,
}

pub enum Meant {
    /// What it prints, and the error at the end if there is one.
    Prints(String),
    /// The file makes no sense.
    Refused,
    /// It is not run. It has to be read to its end.
    Taken,
}

impl Judged {
    /// What is wrong, if something is.
    pub fn fault(&self) -> Option<String> {
        let run = Run::new(&self.file, self.source.as_bytes(), MEMORY);
        let is_refused =
            matches!(run.failure, Some(Failure::Script(Fault::Syntax | Fault::Twice | Fault::Unsupported(_))));
        match &self.meant {
            Meant::Prints(meant) => {
                let ours = cases::trimmed(&run.to_string());
                (ours != *meant).then(|| format!("meant:\n{meant}ours:\n{ours}"))
            }
            Meant::Refused => {
                let is_right = matches!(run.failure, Some(Failure::Script(Fault::Syntax | Fault::Twice)));
                (!is_right).then(|| "it was taken\n".to_owned())
            }
            Meant::Taken => is_refused.then(|| "it was refused\n".to_owned()),
        }
    }
}

pub fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The cases of a topic, such as `modern/values.js` or `types/table.ts`.
pub fn cases(path: &str) -> Vec<Case> {
    cases::split(&text(&folder(path)))
}

/// The files of a folder with a script in each, in order.
pub fn files(name: &str) -> Vec<Case> {
    let entries = std::fs::read_dir(folder(name)).expect("the folder is there").flatten();
    let is_script = |path: &PathBuf| path.extension().is_some_and(|extension| extension == "js" || extension == "ts");
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).filter(is_script).collect();
    paths.sort();
    let named = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    paths.iter().map(|path| Case { name: named(path), source: text(path), ours: None }).collect()
}

/// Every script that a judge has answered.
pub fn all() -> Vec<Judged> {
    let mut all = Vec::new();
    for topic in TOPICS {
        add(&mut all, &format!("modern/{topic}"), "s.js", cases(&format!("modern/{topic}.js")));
    }
    add(&mut all, TYPES, "s.ts", cases("types/table.ts"));
    add(&mut all, FIXTURES, "", files(FIXTURES));
    add(&mut all, PROGRAMS, "", files(PROGRAMS));
    all
}

/// Without a file for all of them, the name of each case is the name of its file.
fn add(all: &mut Vec<Judged>, place: &str, file: &str, scripts: Vec<Case>) {
    let golden: Golden = oxiflipper_golden::open(&format!("script/{place}"));
    assert_eq!(scripts.len(), golden.cases().len(), "{place} was changed and not recorded again");
    for (case, recorded) in scripts.into_iter().zip(golden.cases()) {
        assert_eq!(case.name, recorded.name(), "{place} was changed and not recorded again");
        let node = recorded.find("node").map(|text| String::from_utf8_lossy(&unquote(text)).into_owned());
        let meant = match (case.ours, node) {
            (Some(ours), _) if ours == "error\n" => Meant::Refused,
            (Some(ours), _) if ours != AS_NODE => Meant::Prints(ours),
            _ if recorded.find("error").is_some() => Meant::Refused,
            (_, Some(node)) => Meant::Prints(cases::trimmed(&node)),
            (_, None) => Meant::Taken,
        };
        let file = if file.is_empty() { case.name.clone() } else { file.to_owned() };
        all.push(Judged { name: format!("{place}: {}", case.name), file, source: case.source, meant });
    }
}

/// What a script printed, and why it stopped if it did not come to its end.
pub struct Run {
    pub printed: String,
    pub failure: Option<Failure<Broken>>,
    pub is_too_long: bool,
}

impl Run {
    /// Runs a file that has `print`, `console` and `require` from the device.
    pub fn new(name: &str, source: &[u8], memory: usize) -> Self {
        let mut run = Self { printed: String::new(), failure: None, is_too_long: false };
        run.failure = run.go(name, source, &mut vec![0; memory]).err();
        run
    }

    fn go(&mut self, name: &str, source: &[u8], memory: &mut [u8]) -> Result<(), Failure<Broken>> {
        let mut script = Script::<Shell>::new(memory)?;
        let console = script.module(Module::Console);
        let global = script.global();
        script.set(global, "console", console)?;
        start(&mut script, name, source, None, STEPS)?;
        for _ in 0..MOST_STEPS / STEPS {
            if self.printed.len() >= show::MOST_TEXT {
                break;
            }
            match script.run(STEPS) {
                Event::Paused => {}
                Event::Call(function) => match self.call(&mut script, function) {
                    Ok(value) => script.answer(value),
                    Err(fault) => script.fail(fault),
                },
                Event::Returned(_) => return Ok(()),
                Event::Failed(failure) => return Err(failure),
                event => panic!("{event:?} without a reason"),
            }
        }
        self.is_too_long = true;
        Ok(())
    }

    fn call(&mut self, script: &mut Script<Shell>, function: Function) -> Result<Value, Fault> {
        match function {
            Function::Print(_) => show::print(script, &mut self.printed)?,
            Function::Require => {
                let name = script.arguments().next().unwrap_or(Value::UNDEFINED);
                let module = script.new_object()?;
                script.set(module, "name", name)?;
                return Ok(module.into());
            }
            Function::Show | Function::Delay | Function::Load => {}
        }
        Ok(Value::UNDEFINED)
    }
}

/// The words of `tools/script-judges`: the name of the error is the last line.
impl std::fmt::Display for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.printed)?;
        let error = match &self.failure {
            None if self.is_too_long => "too long",
            None => return Ok(()),
            Some(Failure::Script(Fault::Syntax | Fault::Twice)) => "SyntaxError",
            Some(Failure::Script(Fault::NotDefined | Fault::TooEarly)) => "ReferenceError",
            Some(Failure::Script(Fault::Unsupported(_))) => "not supported",
            Some(Failure::Script(Fault::Died)) => "died",
            Some(Failure::Script(Fault::Memory | Fault::TooLarge | Fault::TooManyFiles)) => "too large",
            Some(_) => "TypeError",
        };
        writeln!(f, "= {error}")
    }
}

/// The names of those that fail, one on each line.
pub fn failing() -> String {
    all().iter().filter(|judged| judged.fault().is_some()).fold(String::new(), |mut list, judged| {
        let _ = writeln!(list, "{}", judged.name);
        list
    })
}
