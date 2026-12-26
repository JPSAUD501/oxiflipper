// SPDX-License-Identifier: GPL-3.0-only

//! Scripts in the JavaScript and the TypeScript of today, and whether our engine does with them what Node does.
//! `tools/script-judges` records the answers.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use oxiflipper_golden::{Golden, unquote};
use oxiflipper_script::{
    CallId, Class, Classes, Event, Fault, Function, Kept, Member, Object, PAGE, Part, Script, Value, Values,
};

use super::cases::{self, Case};
use super::turns::{self, Names, Source, Steps};
use super::{SCRATCH, console, show};

/// The files of `tests/modern`.
pub const TOPICS: &[&str] =
    &["errors", "iteration", "jobs", "library", "names", "noticed", "objects", "ours", "parts", "syntax", "values"];
/// What a case says where the judges do not agree, and Node does what the standard wants.
pub const AS_NODE: &str = "as Node\n";
/// The cases of section after section of the grammar of types, and files that others wrote.
pub const TYPES: &str = "types";
pub const FIXTURES: &str = "types/ts-blank-space";
pub const PROGRAMS: &str = "programs";

static CLASSES: &[Class] = &[
    Class {
        name: "",
        members: &[
            ("print", Member::Function),
            ("require", Member::Function),
            ("setTimeout", Member::Function),
            ("setInterval", Member::Function),
            ("clearTimeout", Member::Function),
            ("clearInterval", Member::Function),
        ],
        is_owned: false,
    },
    Class {
        name: "console",
        members: &[
            ("log", Member::Function),
            ("info", Member::Function),
            ("warn", Member::Function),
            ("error", Member::Function),
            ("debug", Member::Function),
        ],
        is_owned: false,
    },
];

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
        let is_refused = matches!(run.failure, Some(Fault::Syntax | Fault::Twice | Fault::Unsupported(_)));
        match &self.meant {
            Meant::Prints(meant) => {
                let ours = cases::trimmed(&run.to_string());
                (ours != *meant).then(|| format!("meant:\n{meant}ours:\n{ours}"))
            }
            Meant::Refused => {
                let is_right = matches!(run.failure, Some(Fault::Syntax | Fault::Twice));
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

/// The timers of a script. Time only passes when nothing runs.
#[derive(Default)]
struct Timers {
    now: f64,
    last: u32,
    waiting: Vec<Timer>,
}

struct Timer {
    id: u32,
    at: f64,
    every: Option<f64>,
    act: Kept,
    arguments: Vec<Kept>,
}

impl Timers {
    fn start(&mut self, values: &mut dyn Values, is_again: bool) -> Result<Value, Fault> {
        let act: Function = values.argument(0)?;
        let time = values.argument::<f64>(1).unwrap_or(0.0).max(1.0);
        let act = values.keep(act.into())?;
        let mut arguments = Vec::new();
        for value in show::arguments(values).into_iter().skip(2) {
            arguments.push(values.keep(value)?);
        }
        self.last += 1;
        let (id, at) = (self.last, self.now + time);
        self.waiting.push(Timer { id, at, every: is_again.then_some(time), act, arguments });
        values.new_number(f64::from(id))
    }

    fn stop(&mut self, values: &mut dyn Values) {
        let id = values.argument::<u32>(0).unwrap_or(0);
        if let Some(index) = self.waiting.iter().position(|timer| timer.id == id) {
            self.waiting.remove(index).release(values);
        }
    }

    /// Lets the next one ring, if there is one.
    fn next(&mut self, script: &mut Script) -> Result<bool, Fault> {
        let next = self.waiting.iter().enumerate().min_by(|a, b| a.1.at.total_cmp(&b.1.at)).map(|next| next.0);
        let Some(index) = next else { return Ok(false) };
        let mut timer = self.waiting.remove(index);
        self.now = timer.at;
        let values = script.values().ok_or(Fault::Busy)?;
        let act = values.read_as::<Function>(values.kept(&timer.act)).ok_or(Fault::NotCallable)?;
        let arguments: Vec<Value> = timer.arguments.iter().map(|value| values.kept(value)).collect();
        script.call(act, Value::UNDEFINED, &arguments)?;
        match timer.every {
            Some(every) => {
                timer.at += every;
                self.waiting.push(timer);
            }
            None => timer.release(script.values().ok_or(Fault::Busy)?),
        }
        Ok(true)
    }
}

impl Timer {
    fn release(self, values: &mut dyn Values) {
        values.release(self.act);
        self.arguments.into_iter().for_each(|value| values.release(value));
    }
}

/// What a script printed, and why it stopped if it did not come to its end.
pub struct Run {
    pub printed: String,
    pub failure: Option<Fault>,
    /// The name of what it threw, or that itself if it has none.
    thrown: Option<String>,
    timers: Timers,
    /// It came to the end of its file. What fails after that is a promise that nobody took, or a timer.
    pub has_returned: bool,
    pub is_too_long: bool,
}

impl Run {
    /// Runs a file that has `print`, `console` and `require` from the device.
    pub fn new(name: &str, source: &[u8], memory: usize) -> Self {
        let timers = Timers::default();
        let mut run = Self {
            printed: String::new(),
            failure: None,
            thrown: None,
            timers,
            has_returned: false,
            is_too_long: false,
        };
        run.failure = run.go(name, source, &mut vec![0; memory]).err();
        run
    }

    fn go(&mut self, name: &str, source: &[u8], memory: &mut [u8]) -> Result<(), Fault> {
        let classes = Classes::new(CLASSES);
        let mut script = Script::new(memory, &classes)?;
        let values = script.values().ok_or(Fault::Busy)?;
        let global = values.global();
        values.set(global, "console", console().into())?;
        for part in Part::ALL {
            script.offer(part, true);
        }
        let source = Source { name, bytes: source, names: Names::Global, page: PAGE, scratch: SCRATCH };
        let (mut script, _) = turns::load(script, &classes, &source, &mut Steps(STEPS));
        for _ in 0..MOST_STEPS / STEPS {
            if self.printed.len() >= show::MOST_TEXT {
                break;
            }
            match script.run(STEPS) {
                Event::Paused { .. } | Event::Left(_) => {}
                Event::Returned(..) => self.has_returned = true,
                Event::Call(call, class, item) => {
                    let (class, member) = turns::name_of(CLASSES, class, item);
                    if let Err(fault) = self.call(&mut script, call, class, member) {
                        script.fail(call, fault);
                    }
                }
                Event::NeedsCode(code) => turns::bring(&classes, code),
                Event::Needs(part) => {
                    if let Err(fault) = turns::load_part(&mut script, part, &mut Steps(STEPS)) {
                        script.end(fault);
                    }
                }
                Event::Idle => {
                    if !self.timers.next(&mut script)? {
                        return Ok(());
                    }
                }
                Event::Failed(fault) => {
                    self.thrown = thrown(&mut script);
                    return Err(fault);
                }
                event => panic!("{event:?} without a reason"),
            }
        }
        self.is_too_long = true;
        Ok(())
    }

    fn call(&mut self, script: &mut Script, call: CallId, class: &str, member: &str) -> Result<(), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        let value = match (class, member) {
            ("console", _) | (_, "print") => {
                show::print(values, &mut self.printed)?;
                Value::UNDEFINED
            }
            (_, "require") => {
                let name = values.given(0).unwrap_or(Value::UNDEFINED);
                let module = values.new_object()?;
                values.set(module, "name", name)?;
                module.into()
            }
            (_, "setTimeout" | "setInterval") => self.timers.start(values, member == "setInterval")?,
            _ => {
                self.timers.stop(values);
                Value::UNDEFINED
            }
        };
        script.answer(call, value);
        Ok(())
    }
}

fn thrown(script: &mut Script) -> Option<String> {
    let value = script.thrown()?;
    let values = script.values()?;
    let name = match values.read_as::<Object>(value) {
        Some(object) => values.get(object, "name").ok()?,
        None => value,
    };
    let mut text = Vec::new();
    values.show(name, &mut |piece| text.extend_from_slice(piece)).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The words of `tools/script-judges`: the name of the error is the last line.
impl std::fmt::Display for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.printed)?;
        if let Some(thrown) = &self.thrown {
            return writeln!(f, "= {thrown}");
        }
        let error = match &self.failure {
            None if self.is_too_long => "too long",
            None => return Ok(()),
            Some(Fault::Unsupported(_)) => "not supported",
            Some(Fault::Died) => "died",
            Some(Fault::Memory | Fault::TooLarge | Fault::TooManyFiles) => "too large",
            Some(fault) => fault.error(),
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
