// SPDX-License-Identifier: GPL-3.0-only

//! A host for tests, with the same few functions as `tools/mjs/main.c`. It writes down what a script does the way that
//! mJS does it, so that the two can be compared.

pub mod cases;

use std::fmt::{self, Write};

use oxiflipper_script::{Class, Event, Failure, Fault, Host, Kind, List, Member, Object, Script, Text, Value};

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
/// Where a run ends that prints without an end. A list with twenty times itself in it has three million elements, as deep
/// as `show` looks.
const MOST_TEXT: usize = 1 << 20;
const TOO_LONG: &str = "(too long)";

struct Run<'f> {
    files: Files<'f>,
    printed: String,
    /// The names of the files that wait for another one.
    loading: Vec<String>,
}

type Answer = Result<Value, Failure<Broken>>;

/// Runs a file in so much memory.
pub fn run(name: &str, source: &[u8], memory: &mut [u8], files: Files) -> Outcome {
    let mut run = Run { files, printed: String::new(), loading: Vec::new() };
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
        script.open(name.as_bytes())?;
        read(script, source, 97);
        script.start(None);
        Ok(())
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
                        return match show(script, value, 0, &mut text) {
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
        script.open(path.as_bytes())?;
        read(script, &source, 1);
        script.start(names);
        Ok(true)
    }

    fn call(&mut self, script: &mut Script<Shell>, function: Function) -> Answer {
        match function {
            Function::Print(prefix) => {
                self.printed += prefix;
                let mut result = Ok(());
                for value in script.arguments() {
                    if self.printed.len() >= MOST_TEXT {
                        break;
                    }
                    let mut text = Vec::new();
                    if let Err(fault) = script.show(value, &mut |piece| text.extend_from_slice(piece)) {
                        text = format!("err {}", no_text(script.kind(value) == Kind::Function)).into_bytes();
                        result = Err(fault);
                    }
                    self.printed += &String::from_utf8_lossy(&text);
                    self.printed.push(' ');
                }
                self.printed.push('\n');
                result?;
            }
            Function::Show => {
                let values: Vec<Value> = script.arguments().collect();
                for (index, value) in values.into_iter().enumerate() {
                    if index > 0 {
                        self.printed.push(' ');
                    }
                    show(script, value, 0, &mut self.printed)?;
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

/// Reads a file, for so many steps at a time.
pub fn read(script: &mut Script<Shell>, mut source: &[u8], steps: u32) {
    while !source.is_empty() {
        source = &source[script.read(source, steps)..];
    }
}

/// Shows a value whole, with the bytes of a text and what is inside an object. When the text has got too long it shows
/// nothing more, and whoever called it sees that.
fn show(script: &mut Script<Shell>, value: Value, depth: usize, out: &mut String) -> Result<(), Fault> {
    if out.len() >= MOST_TEXT {
        return Ok(());
    }
    let kind = script.kind(value);
    let word = match kind {
        Kind::Number => {
            let number = script.read_as::<f64>(value).unwrap_or(f64::NAN);
            *out += &shortest(number);
            return Ok(());
        }
        Kind::Text => {
            let text = script.read_as::<Text>(value).map(|text| script.text(text).to_vec()).unwrap_or_default();
            out.push('"');
            for byte in text {
                if (32..127).contains(&byte) && byte != b'"' && byte != b'\\' {
                    out.push(byte as char);
                } else {
                    let _ = write!(out, "\\x{byte:02x}");
                }
            }
            out.push('"');
            return Ok(());
        }
        Kind::Buffer | Kind::View => {
            let bytes = script.read_as(value).map(|bytes| script.bytes(bytes).to_vec()).unwrap_or_default();
            let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            let _ = write!(out, "{}buffer({digits})", if kind == Kind::View { "view:" } else { "" });
            return Ok(());
        }
        Kind::Array => {
            if depth > 4 {
                *out += "[...]";
                return Ok(());
            }
            out.push('[');
            if let Some(list) = script.read_as::<List>(value) {
                for index in 0..script.length(list) {
                    if index > 0 {
                        *out += ", ";
                    }
                    let element = script.element(list, index);
                    show(script, element, depth + 1, out)?;
                }
            }
            out.push(']');
            return Ok(());
        }
        Kind::Object => {
            if depth > 4 {
                *out += "{...}";
                return Ok(());
            }
            out.push('{');
            let mut first = true;
            if let Some(object) = script.read_as::<Object>(value) {
                let mut fields = script.fields(object);
                while let Some((key, value)) = script.next_field(&mut fields)? {
                    if !std::mem::take(&mut first) {
                        *out += ", ";
                    }
                    show(script, key.into(), depth, out)?;
                    *out += ": ";
                    show(script, value, depth + 1, out)?;
                }
            }
            out.push('}');
            return Ok(());
        }
        Kind::Undefined => "undefined",
        Kind::Null => "null",
        Kind::Boolean => {
            if value == Value::TRUE {
                "true"
            } else {
                "false"
            }
        }
        Kind::Function => "function",
        Kind::Foreign => "foreign_ptr",
    };
    *out += word;
    Ok(())
}

/// `%.17g` of C.
fn shortest(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_owned();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    let text = format!("{number:.16e}");
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let trim = |text: &str| {
        if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text.to_owned() }
    };
    if (-4..17).contains(&power) {
        trim(&format!("{number:.*}", (16 - power) as usize))
    } else {
        format!("{}e{}{:02}", trim(digits), if power < 0 { '-' } else { '+' }, power.abs())
    }
}

fn no_text(is_function: bool) -> &'static str {
    if is_function { "unknown type to convert to string" } else { "conversion from object to string is not supported" }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Undefined => "undefined",
        Kind::Null => "null",
        Kind::Boolean => "boolean",
        Kind::Number => "number",
        Kind::Text => "string",
        Kind::Object => "object",
        Kind::Array => "array",
        Kind::Function => "function",
        Kind::Buffer => "array_buf",
        Kind::View => "data_view",
        Kind::Foreign => "foreign_ptr",
    }
}

/// The words of mJS for an error. An argument has a number here, and not the name that mJS gives it.
fn words(failure: &Failure<Broken>, subject: &str, wrong: Option<Value>) -> String {
    let fault = match failure {
        Failure::Module(Broken::NoFile) => return "failed to read file".to_owned(),
        Failure::Module(Broken::NoModule) => return "module load fail".to_owned(),
        Failure::Script(fault) => fault,
    };
    match fault {
        Fault::Syntax => format!("parse error: [{subject}]"),
        Fault::Unsupported => format!("[{subject}] is not implemented"),
        Fault::TooLarge => "too large".to_owned(),
        Fault::TooManyFiles => "too many files".to_owned(),
        Fault::Memory => "out of memory".to_owned(),
        Fault::NotDefined => format!("[{subject}] is not defined"),
        Fault::OfTheFirmware => format!("[{subject}] reaches into the firmware, which a script cannot do here"),
        Fault::NotCallable => "calling non-callable".to_owned(),
        Fault::NoMember => "type error".to_owned(),
        Fault::NotWritable => "unsupported object type".to_owned(),
        Fault::MixedKinds => "implicit type conversion is prohibited".to_owned(),
        Fault::NoKeys => "can't iterate over non-object value".to_owned(),
        Fault::LooseEqual => "Use ===, not ==".to_owned(),
        Fault::LooseNotEqual => "Use !==, not !=".to_owned(),
        Fault::MisplacedBreak => "misplaced 'break'".to_owned(),
        Fault::MisplacedContinue => "misplaced 'continue'".to_owned(),
        Fault::MisplacedReturn => "cannot return".to_owned(),
        Fault::WrongThis { wanted, given } => {
            format!("this should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::MissingArgument(_) => "missing argument".to_owned(),
        Fault::WrongArgument { wanted, given, .. } => {
            format!("argument should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::BadArgument(_) => "bad argument".to_owned(),
        Fault::MissingField => format!("missing {subject}"),
        Fault::WrongField { wanted, given } => {
            format!("{subject} should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::BadField => format!("bad {subject}"),
        Fault::NoText => no_text(wrong.is_some()).to_owned(),
        Fault::Died => subject.to_owned(),
    }
}
