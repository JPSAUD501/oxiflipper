// SPDX-License-Identifier: GPL-3.0-only

//! A made-up Flipper for the scripts of Momentum. Its modules do nothing: they write down each call, and answer from the
//! list of a session. Only the event loop, the files, `math.floor` and what is on the display work for real, because the
//! scripts count on them.
//!
//! `tools/mjs/world.c` is the same for mJS, and says what is right. `tools/mjs/README.md` has the format of a session.
//!
//! It only needs `alloc`, so that `tools/script-count` can run it on a model of the chip.

use alloc::borrow::ToOwned;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use oxiflipper_script::{
    Bytes, CallId, Class, ClassId, Classes, Event, Fault, Function, Kept, Kind, List, Member, Object, PAGE, Part,
    Script, Text, Value, Values,
};

use super::show::{self, MOST_TEXT, arguments, show};
use super::turns::{self, Name, Names, Pace, Source};

/// What a session says.
#[derive(Default)]
pub struct Session {
    /// The script, and the files that it finds beside it: where they are on the made-up card, and in `tests/scripts`.
    pub files: Vec<(String, String)>,
    /// Files that are on the card before it starts.
    texts: Vec<(String, Vec<u8>)>,
    answers: Vec<Answer>,
    events: VecDeque<(u32, String, Data)>,
    /// When the person stops the script.
    stop: Option<u32>,
    /// The folder of the library, if the script has it.
    library: Option<String>,
}

struct Answer {
    function: String,
    /// How long the function takes, in milliseconds.
    takes: u32,
    value: Data,
}

/// A value as a session writes it: JSON, `undefined`, and `buffer(00ff)`.
#[derive(Clone)]
enum Data {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    Text(Vec<u8>),
    Bytes(Vec<u8>),
    List(Vec<Self>),
    Object(Vec<(Vec<u8>, Self)>),
}

/// Where the examples are on the card.
const FOLDER: &str = "/ext/apps/Scripts/";

impl Session {
    pub fn parse(text: &str) -> Self {
        let mut session = Self::default();
        for line in text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let mut words = line.splitn(4, ' ');
            let mut word = || words.next().unwrap_or_else(|| panic!("half a line: {line}"));
            match word() {
                "script" => {
                    let path = word();
                    let name = path.rsplit('/').next().unwrap_or(path);
                    session.files.push((format!("{FOLDER}{name}"), path.to_owned()));
                }
                "file" => {
                    let (_, rest) = line.split_once(' ').unwrap_or_default();
                    let (path, value) = rest.split_once(' ').unwrap_or_default();
                    let Data::Text(bytes) = data(value) else { panic!("no text: {line}") };
                    session.texts.push((path.to_owned(), bytes));
                }
                "answer" => session.answers.push(Answer {
                    function: word().to_owned(),
                    takes: number(word()),
                    value: data(word()),
                }),
                "event" => session.events.push_back((number(word()), word().to_owned(), data(word()))),
                "stop" => session.stop = Some(number(word())),
                "library" => session.library = Some(word().to_owned()),
                _ => panic!("what is this? {line}"),
            }
        }
        session
    }
}

fn number(text: &str) -> u32 {
    text.parse().unwrap_or_else(|_| panic!("not a number: {text}"))
}

fn data(text: &str) -> Data {
    let mut rest = text.as_bytes();
    let value = parse(&mut rest);
    assert!(rest.is_empty(), "something is left of {text}");
    value
}

fn parse(rest: &mut &[u8]) -> Data {
    for (word, value) in [
        ("undefined", Data::Undefined),
        ("null", Data::Null),
        ("true", Data::Boolean(true)),
        ("false", Data::Boolean(false)),
    ] {
        if take(rest, word) {
            return value;
        }
    }
    if take(rest, "buffer(") {
        let mut bytes = Vec::new();
        while !take(rest, ")") {
            bytes.push(hex(rest));
        }
        return Data::Bytes(bytes);
    }
    if take(rest, "\"") {
        return Data::Text(quoted(rest));
    }
    if take(rest, "[") {
        let mut list = Vec::new();
        while !take(rest, "]") {
            list.push(parse(rest));
            take(rest, ", ");
        }
        return Data::List(list);
    }
    if take(rest, "{") {
        let mut fields = Vec::new();
        while !take(rest, "}") {
            assert!(take(rest, "\""), "a field has a name in quotes");
            let name = quoted(rest);
            assert!(take(rest, ": "), "a field has a value");
            fields.push((name, parse(rest)));
            take(rest, ", ");
        }
        return Data::Object(fields);
    }
    let length = rest.iter().position(|byte| matches!(byte, b',' | b']' | b'}')).unwrap_or(rest.len());
    let (number, after) = rest.split_at(length);
    *rest = after;
    let number = core::str::from_utf8(number).ok().and_then(|number| number.parse().ok());
    Data::Number(number.expect("a value"))
}

fn take(rest: &mut &[u8], word: &str) -> bool {
    let after = rest.strip_prefix(word.as_bytes());
    *rest = after.unwrap_or(rest);
    after.is_some()
}

fn hex(rest: &mut &[u8]) -> u8 {
    let (digits, after) = rest.split_at(2);
    *rest = after;
    core::str::from_utf8(digits).ok().and_then(|digits| u8::from_str_radix(digits, 16).ok()).expect("two digits")
}

fn quoted(rest: &mut &[u8]) -> Vec<u8> {
    let mut text = Vec::new();
    loop {
        let (&byte, after) = rest.split_first().expect("a text ends");
        *rest = after;
        match byte {
            b'"' => return text,
            b'\\' if take(rest, "x") => text.push(hex(rest)),
            b'\\' if take(rest, "n") => text.push(b'\n'),
            b'\\' => {
                let (&byte, after) = rest.split_first().expect("a text ends");
                *rest = after;
                text.push(byte);
            }
            _ => text.push(byte),
        }
    }
}

macro_rules! classes {
    ($($class:literal: $($member:literal),* $(; const $constant:literal = $value:expr)?;)*) => {
        &[$(Class {
            name: $class,
            members: &[
                $(($member, Member::Function),)*
                $(($constant, Member::Number($value)),)?
            ],
            is_owned: false,
        },)*]
    };
}

static CLASSES: &[Class] = classes! {
    "": "print", "show", "delay", "load", "require", "checkSdkCompatibility", "checkSdkFeatures", "doesSdkSupport",
        "sdkCompatibilityStatus", "isSdkCompatible";
    "console": "log", "warn", "error", "debug";
    // Those that a script makes. A number says which one it is.
    "gui": ;
    "contract": ;
    "subscription": "cancel";
    "viewDispatcher": "switchTo", "sendTo";
    "factory": "make", "makeWith";
    "view": "set", "addChild", "resetChildren", "setChildren";
    "icon": ;
    "file": "read", "write", "close", "isOpen", "seekRelative", "seekAbsolute", "tell", "truncate", "size", "eof",
        "copyTo";
    "pin": "init", "write", "read", "readAnalog", "interrupt", "isPwmSupported", "pwmWrite", "isPwmRunning",
        "pwmStop";
    // The modules.
    "event_loop": "subscribe", "run", "stop", "timer";
    "gui/icon": "getBuiltin", "loadFxbm";
    "gui/file_picker": "pickFile";
    "flipper": "getModel", "getName", "getBatteryCharge";
    "math": "floor", "abs", "acos", "acosh", "asin", "asinh", "atan", "atan2", "atanh", "cbrt", "ceil", "clz32",
        "cos", "exp", "max", "min", "pow", "random", "sign", "sin", "sqrt", "trunc"; const "PI" = core::f64::consts::PI;
    "notification": "success", "error", "blink";
    "serial": "setup", "end", "write", "read", "readln", "readAny", "readBytes", "expect";
    "i2c": "isDeviceReady", "write", "read", "writeRead";
    "spi": "acquire", "release", "isAcquired", "write", "read", "writeRead";
    "subghz": "setup", "end", "setRx", "setIdle", "getRssi", "getState", "getFrequency", "setFrequency",
        "isExternal", "transmitFile";
    "blebeacon": "isActive", "setConfig", "setData", "start", "stop", "keepAlive";
    "badusb": "setup", "quit", "isConnected", "press", "hold", "release", "print", "println", "altPrint",
        "altPrintln";
    "gpio": "get";
    "storage": "fileExists", "directoryExists", "openFile", "remove", "rmrf", "makeDirectory", "rename", "copy";
    "usbdisk": "createImage", "start", "stop", "detach", "attach", "wasEjected";
};

/// The classes of what a script makes.
const MADE: &[&str] = &["gui", "contract", "subscription", "viewDispatcher", "factory", "view", "icon", "file", "pin"];

/// What happens to a view that a script can listen to.
const VIEWS: &[(&str, &[&str])] = &[
    ("loading", &[]),
    ("submenu", &["chosen"]),
    ("empty_screen", &[]),
    ("text_input", &["input"]),
    ("byte_input", &["input"]),
    ("text_box", &[]),
    ("dialog", &["input"]),
    ("button_menu", &["input"]),
    ("button_panel", &["input"]),
    ("menu", &["chosen"]),
    ("number_input", &["input"]),
    ("popup", &["timeout"]),
    ("vi_list", &["valueUpdate"]),
    ("widget", &["button"]),
];

const NO_FILE: Fault = Fault::Module(0);
const NO_MODULE: Fault = Fault::Module(1);
const NOT_AN_EVENT: Fault = Fault::Module(2);

/// The number of a class, by its name.
fn class(name: &str) -> ClassId {
    let place = CLASSES.iter().position(|class| class.name == name).expect("there is such a class");
    Classes::FIRST.plus(place as u8)
}

/// Something that a script made.
struct Made {
    /// `dialog0`, as the session and the record call it.
    name: String,
    what: What,
}

enum What {
    Plain,
    Timer { every: Option<u32>, time: u32 },
    Subscription(Subscription),
    File { path: String, place: usize },
}

struct Subscription {
    contract: usize,
    /// When its timer rings.
    next: Option<u32>,
    held: Option<Held>,
}

struct Held {
    itself: Kept,
    callback: Kept,
    more: Kept,
}

/// What has to return before the script goes on.
enum Waiting {
    Loop(CallId),
    /// The function of this subscription runs.
    Callback(usize, CallId),
    File(String, CallId),
}

impl Waiting {
    fn call(&self) -> CallId {
        match self {
            Self::Loop(call) | Self::Callback(_, call) | Self::File(_, call) => *call,
        }
    }
}

/// What a script did, and how it ended.
#[derive(Default)]
pub struct Record {
    pub text: String,
    pub end: String,
    /// Where it went wrong. mJS gives the way there in another form when the event loop is on it.
    pub place: Option<String>,
}

#[derive(Default)]
pub struct World {
    now: u32,
    is_stopped: bool,
    has_failed: bool,
    text: String,
    files: Vec<(String, Vec<u8>)>,
    answers: Vec<Answer>,
    events: VecDeque<(u32, String, Data)>,
    stop: Option<u32>,
    made: Vec<Made>,
    modules: Vec<(String, Kept)>,
    dispatcher: Option<Kept>,
    waiting: Vec<Waiting>,
    is_loop_over: bool,
}

/// Runs a session. `open` gives the files of `tests/scripts`.
pub fn run(session: Session, open: &dyn Fn(&str) -> Vec<u8>, memory: &mut [u8], pace: &mut dyn Pace) -> Record {
    let main = session.files.first().map(|file| file.0.clone()).expect("a session has a script");
    let files = session.files.into_iter().map(|(path, real)| (path, open(&real))).chain(session.texts).collect();
    let Session { answers, events, stop, library, .. } = session;
    let mut world = World { files, answers, events, stop, ..World::default() };
    let parts = if library.is_some() { &Part::ALL[..] } else { &[] };
    let parts = parts.iter().zip(library.iter().cycle());
    world
        .files
        .extend(parts.map(|(part, folder)| (part.file().to_owned(), open(&format!("{folder}/{}", part.file())))));
    let classes = Classes::new(CLASSES);
    let started =
        Script::new(memory, &classes).and_then(|mut script| World::set_up(&mut script, &main).map(|()| script));
    let mut script = match started {
        Ok(script) => script,
        Err(fault) => return Record { end: show::words(&fault, "", None), ..Record::default() },
    };
    for part in Part::ALL {
        script.offer(part, library.is_some());
    }
    let source = world.file(&main).cloned().unwrap_or_default();
    script = world.read(script, &classes, &main, &source, Names::Global, pace);
    let (script, end) = world.go(script, &classes, pace);
    let place = script.place(0).filter(|_| world.has_failed);
    let place = place.map(|place| format!("{}:{}", String::from_utf8_lossy(place.file), place.line));
    Record { text: world.text, end, place }
}

/// What the reader of a file gets to work in.
const SCRATCH: usize = 16 * 1024;
/// The bytes that this host makes at most for a call, and how many values, besides an answer of the session.
const BYTES: usize = 1024;
const VALUES: usize = 24;

impl World {
    fn set_up(script: &mut Script, main: &str) -> Result<(), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        let global = values.global();
        let filename = values.new_text(main.as_bytes())?;
        let folder = values.new_text(FOLDER.trim_end_matches('/').as_bytes())?;
        values.set(global, "__filename", filename)?;
        values.set(global, "__dirname", folder)?;
        values.set(global, "console", class("console").into())
    }

    /// Reads a file, which runs next.
    fn read<'m>(
        &self,
        script: Script<'m>,
        classes: &'m Classes,
        name: &str,
        bytes: &[u8],
        names: Names,
        pace: &mut dyn Pace,
    ) -> Script<'m> {
        turns::load(script, classes, &Source { name, bytes, names, page: PAGE, scratch: SCRATCH }, pace).0
    }

    fn go<'m>(&mut self, mut script: Script<'m>, classes: &'m Classes, pace: &mut dyn Pace) -> (Script<'m>, String) {
        loop {
            if self.is_stopped {
                return (script, "(stopped)".to_owned());
            }
            if self.text.len() > MOST_TEXT {
                return (script, "(too long)".to_owned());
            }
            let result = match pace.run(&mut script) {
                Event::Paused { .. } | Event::Dropped(..) => Ok(()),
                Event::Left(call) => {
                    self.waiting.retain(|waiting| waiting.call() != call);
                    Ok(())
                }
                Event::Call(call, class, item) => {
                    let result = match turns::name_of(CLASSES, class, item) {
                        ("", "load") => self.load(&mut script, call).map(Some),
                        ("event_loop", "run") => {
                            self.is_loop_over = false;
                            self.waiting.push(Waiting::Loop(call));
                            script.park(call);
                            self.write("event_loop.run()\n");
                            Ok(None)
                        }
                        function => self.call(&mut script, function, pace).map(|value| {
                            script.answer(call, value);
                            None
                        }),
                    };
                    match result {
                        Ok(Some((path, source, names))) => {
                            script = self.read(script, classes, &path, &source, names, pace);
                        }
                        Ok(None) => {}
                        Err(fault) => {
                            script.fail(call, fault);
                        }
                    }
                    Ok(())
                }
                Event::Returned(_, value) => match self.waiting.pop() {
                    Some(Waiting::Callback(subscription, _)) => {
                        self.called_back(&mut script, subscription, value, pace)
                    }
                    Some(Waiting::File(_, call) | Waiting::Loop(call)) => {
                        script.answer(call, value);
                        Ok(())
                    }
                    None => {
                        let mut text = String::new();
                        let result = self.show(&mut script, value, &mut text);
                        return (script, result.map_or_else(|fault| show::words(&fault, "", None), |()| text));
                    }
                },
                Event::Needs(part) => {
                    let source = self.file(part.file()).cloned().unwrap_or_default();
                    script = turns::load_part(script, classes, part, &source, SCRATCH, pace);
                    Ok(())
                }
                Event::Idle => match self.next(&mut script, pace) {
                    Ok(true) => Ok(()),
                    Ok(false) => return (script, "(waits)".to_owned()),
                    Err(fault) => Err(fault),
                },
                Event::Failed(fault) => {
                    let text = self.failed(&mut script, fault);
                    return (script, text);
                }
            };
            if let Err(fault) = result {
                script.end(fault);
            }
        }
    }

    fn failed(&mut self, script: &mut Script, fault: Fault) -> String {
        self.has_failed = true;
        let wrong = script.values().and_then(|values| {
            arguments(values).into_iter().find(|value| matches!(values.kind(*value), Kind::Function))
        });
        let mut text = String::new();
        for waiting in &self.waiting {
            if let Waiting::File(name, _) = waiting {
                let _ = write!(text, "failed to exec file \"{name}\": ");
            }
        }
        text + &match fault {
            NO_FILE => "failed to read file".to_owned(),
            NO_MODULE => "no such module".to_owned(),
            NOT_AN_EVENT => "not an event".to_owned(),
            fault => show::words(&fault, &String::from_utf8_lossy(script.subject()), wrong),
        }
    }

    fn show(&self, script: &mut Script, value: Value, out: &mut String) -> Result<(), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        show(values, value, Some(&|values, value| self.name(values, value)), out)
    }

    /// Starts a line of the record.
    fn write(&mut self, line: &str) {
        let _ = write!(self.text, "{} {line}", self.now);
    }

    /// Lets time pass, up to where the person stops the script.
    fn pass(&mut self, time: u32) {
        self.now += time;
        if let Some(stop) = self.stop.filter(|stop| *stop <= self.now) {
            self.now = stop;
            self.is_stopped = true;
        }
    }

    // What there is.

    fn file(&self, path: &str) -> Option<&Vec<u8>> {
        self.files.iter().find(|file| file.0 == path).map(|file| &file.1)
    }

    fn name(&self, values: &dyn Values, value: Value) -> Option<String> {
        if let Some(index) = MADE.iter().find_map(|name| values.handle(value, class(name))) {
            return Some(self.made[index as usize].name.clone());
        }
        CLASSES.iter().find(|module| value == class(module.name).into()).map(|module| module.name.to_owned())
    }

    /// Something that is counted with those of its name: the first dialog is `dialog0`.
    fn make(&mut self, values: &mut dyn Values, class: &'static str, name: &str, what: What) -> Result<Object, Fault> {
        let is_one_of_them =
            |made: &&Made| made.name.strip_prefix(name).is_some_and(|rest| rest.parse::<u32>().is_ok());
        let name = format!("{name}{}", self.made.iter().filter(is_one_of_them).count());
        self.make_named(values, class, name, what)
    }

    fn make_named(
        &mut self,
        values: &mut dyn Values,
        name_of_class: &str,
        name: String,
        what: What,
    ) -> Result<Object, Fault> {
        self.made.push(Made { name, what });
        values.new_handle(class(name_of_class), self.made.len() as u32 - 1)
    }

    /// The one that a function was called on.
    fn this(&self, values: &dyn Values, name: &str) -> Result<usize, Fault> {
        values.this(class(name)).map(|index| index as usize)
    }

    fn value(values: &mut dyn Values, data: &Data) -> Result<Value, Fault> {
        Ok(match data {
            Data::Undefined => Value::UNDEFINED,
            Data::Null => Value::NULL,
            Data::Boolean(is) => Value::bool(*is),
            Data::Number(number) => values.new_number(*number)?,
            Data::Text(text) => values.new_text(text)?,
            Data::Bytes(bytes) => values.new_buffer(bytes)?,
            Data::List(all) => {
                let list = values.new_list()?;
                for data in all {
                    let value = Self::value(values, data)?;
                    values.append(list, value)?;
                }
                list.into()
            }
            Data::Object(fields) => {
                let object = values.new_object()?;
                for (name, data) in fields {
                    let value = Self::value(values, data)?;
                    values.set(object, &String::from_utf8_lossy(name), value)?;
                }
                object.into()
            }
        })
    }

    fn text(values: &dyn Values, index: u8) -> Result<String, Fault> {
        let text: Text = values.argument(index)?;
        Ok(String::from_utf8_lossy(values.text(text)).into_owned())
    }

    // What a script calls.

    /// Writes a call down with its arguments, does it, and writes down what it gives.
    fn call(&mut self, script: &mut Script, (class, member): Name, pace: &mut dyn Pace) -> Result<Value, Fault> {
        let answer = self.answer_of(class, member);
        let (bytes, count) = answer.map_or((0, 0), |index| self.answers[index].value.size());
        turns::make_room(script, pace, BYTES + bytes, VALUES + count)?;
        let values = script.values().ok_or(Fault::Busy)?;
        let prefix = match (class, member) {
            ("", "print") => Some("> ".to_owned()),
            ("console", _) => Some(format!("[{member}] ")),
            _ => None,
        };
        if let Some(prefix) = prefix {
            self.write(&prefix);
            show::print(values, &mut self.text)?;
            return Ok(Value::UNDEFINED);
        }
        let mut line = match class {
            "" => member.to_owned(),
            _ if MADE.contains(&class) => format!("{}.{member}", self.made[self.this(values, class)?].name),
            _ => format!("{class}.{member}"),
        };
        line.push('(');
        for (index, value) in arguments(values).into_iter().enumerate() {
            if index > 0 {
                line += ", ";
            }
            show(values, value, Some(&|values, value| self.name(values, value)), &mut line)?;
        }
        line.push(')');
        self.write(&line);
        let mut result = self.act(values, (class, member));
        if let Ok(None) = result {
            result = self.answer(values, answer).map(Some);
        }
        // Time passes after the line, and not before it.
        let (value, takes) = match result {
            Ok(value) => value.unwrap_or((Value::UNDEFINED, 0)),
            Err(fault) => {
                self.text.push('\n');
                return Err(fault);
            }
        };
        if value != Value::UNDEFINED {
            self.text += " = ";
            let mut text = String::new();
            show(values, value, Some(&|values, value| self.name(values, value)), &mut text)?;
            self.text += &text;
        }
        self.text.push('\n');
        self.pass(takes);
        Ok(value)
    }

    /// Where the next answer for a function is in the list.
    fn answer_of(&self, class: &str, member: &str) -> Option<usize> {
        let name = if class.is_empty() { member.to_owned() } else { format!("{class}.{member}") };
        self.answers.iter().position(|answer| answer.function == name)
    }

    /// The next answer of the list. The last one stays.
    fn answer(&mut self, values: &mut dyn Values, answer: Option<usize>) -> Result<(Value, u32), Fault> {
        let Some(first) = answer else { return Ok((Value::UNDEFINED, 0)) };
        let Answer { takes, value, function } = &self.answers[first];
        let answer = (Self::value(values, value)?, *takes);
        if self.answers.iter().filter(|answer| answer.function == *function).count() > 1 {
            self.answers.remove(first);
        }
        Ok(answer)
    }

    /// What works for real, or nothing when the list has the answer.
    fn act(&mut self, values: &mut dyn Values, function: Name) -> Result<Option<(Value, u32)>, Fault> {
        let value = match function {
            ("", "delay") => return Ok(Some((Value::UNDEFINED, values.argument(0)?))),
            ("", "require") => self.require(values)?,
            ("math", "floor") => {
                let number: f64 = values.argument(0)?;
                // `floor` needs the standard library.
                let whole = number as i64 as f64;
                values.new_number(if whole > number { whole - 1.0 } else { whole })?
            }
            ("event_loop", "timer") => {
                let often = Self::text(values, 0)?;
                let time: u32 = values.argument(1)?;
                let every = (often == "periodic").then_some(time);
                self.make(values, "contract", "timer", What::Timer { every, time })?.into()
            }
            ("event_loop", "subscribe") => self.subscribe(values)?,
            ("event_loop", "stop") => {
                self.is_loop_over = true;
                Value::UNDEFINED
            }
            ("subscription", "cancel") => {
                let index = self.this(values, "subscription")?;
                if let What::Subscription(subscription) = &mut self.made[index].what
                    && let Some(held) = subscription.held.take()
                {
                    values.release(held.itself);
                    values.release(held.callback);
                    values.release(held.more);
                }
                Value::UNDEFINED
            }
            ("viewDispatcher", "switchTo") => {
                let view: Object = values.argument(0)?;
                if let Some(dispatcher) = &self.dispatcher
                    && let Some(dispatcher) = values.read_as::<Object>(values.kept(dispatcher))
                {
                    values.set(dispatcher, "currentView", view.into())?;
                }
                Value::UNDEFINED
            }
            ("factory", _) => self.make_view(values)?,
            ("gui/icon", _) => self.make(values, "icon", "icon", What::Plain)?.into(),
            ("gpio", "get") => self.make(values, "pin", "pin", What::Plain)?.into(),
            ("pin", "interrupt") => self.make(values, "contract", "interrupt", What::Plain)?.into(),
            ("storage", "fileExists") => Value::bool(self.file(&Self::text(values, 0)?).is_some()),
            ("storage", "openFile") => self.open(values)?,
            ("storage", "remove") => {
                let path = Self::text(values, 0)?;
                let count = self.files.len();
                self.files.retain(|file| file.0 != path);
                Value::bool(self.files.len() < count)
            }
            ("file", "write") => self.write_file(values)?,
            ("file", "read") => self.read_file(values)?,
            _ => return Ok(None),
        };
        Ok(Some((value, 0)))
    }

    fn require(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let name = Self::text(values, 0)?;
        let name = ["@flipperdevices/fz-sdk/", "@next-flip/fz-sdk-mntm/"]
            .iter()
            .find_map(|package| name.strip_prefix(package))
            .unwrap_or(&name);
        if let Some(module) = self.modules.iter().find(|module| module.0 == name) {
            return Ok(values.kept(&module.1));
        }
        let is_view = |name: &str| VIEWS.iter().any(|view| view.0 == name);
        let module = match name {
            "gui" => {
                let gui = self.make_named(values, "gui", name.to_owned(), What::Plain)?;
                let dispatcher = self.make_named(values, "viewDispatcher", "viewDispatcher".to_owned(), What::Plain)?;
                let navigation = self.make_named(values, "contract", "navigation".to_owned(), What::Plain)?;
                values.set(dispatcher, "navigation", navigation.into())?;
                values.set(dispatcher, "currentView", Value::NULL)?;
                values.set(gui, "viewDispatcher", dispatcher.into())?;
                self.dispatcher = Some(values.keep(dispatcher.into())?);
                gui.into()
            }
            _ if name.strip_prefix("gui/").is_some_and(is_view) => {
                self.make_named(values, "factory", name.to_owned(), What::Plain)?.into()
            }
            _ if CLASSES.iter().any(|class| class.name == name) && !MADE.contains(&name) => class(name).into(),
            _ => return Err(NO_MODULE),
        };
        self.modules.push((name.to_owned(), values.keep(module)?));
        Ok(module)
    }

    fn make_view(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let factory = &self.made[self.this(values, "factory")?].name;
        let kind = VIEWS.iter().find(|view| factory.strip_prefix("gui/") == Some(view.0));
        let (kind, contracts) = kind.expect("a factory is made for a view");
        let view = self.make(values, "view", kind, What::Plain)?;
        let name = self.made.last().map(|made| made.name.clone()).unwrap_or_default();
        for contract in *contracts {
            let made = self.make_named(values, "contract", format!("{name}.{contract}"), What::Plain)?;
            values.set(view, contract, made.into())?;
        }
        Ok(view.into())
    }

    // Files.

    fn load(&mut self, script: &mut Script, call: CallId) -> Result<(String, Vec<u8>, Names), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        let path = Self::text(values, 0)?;
        let names = if values.argument::<Object>(1).is_ok() { Names::Argument(1) } else { Names::Global };
        self.waiting.push(Waiting::File(path.clone(), call));
        let source = self.file(&path).cloned().ok_or(NO_FILE)?;
        Ok((path, source, names))
    }

    fn open(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let path = Self::text(values, 0)?;
        let mode = Self::text(values, 2)?;
        if mode == "create_always" {
            self.files.retain(|file| file.0 != path);
        }
        if self.file(&path).is_none() {
            if mode == "open_existing" {
                return Ok(Value::UNDEFINED);
            }
            self.files.push((path.clone(), Vec::new()));
        }
        let place = self.file(&path).filter(|_| mode == "open_append").map_or(0, Vec::len);
        Ok(self.make(values, "file", "file", What::File { path, place })?.into())
    }

    /// The content of the file that a function was called on, and where in it the next byte is.
    fn opened(&mut self, values: &dyn Values) -> Result<(&mut Vec<u8>, &mut usize), Fault> {
        let index = self.this(values, "file")?;
        let What::File { path, place } = &mut self.made[index].what else { return Err(Fault::BadArgument(0)) };
        let file = self.files.iter_mut().find(|file| file.0 == *path).ok_or(Fault::BadArgument(0))?;
        Ok((&mut file.1, place))
    }

    fn write_file(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let bytes = match values.argument::<Text>(0) {
            Ok(text) => values.text(text).to_vec(),
            Err(_) => values.bytes(values.argument::<Bytes>(0)?).to_vec(),
        };
        let (file, place) = self.opened(values)?;
        file.truncate(*place);
        file.extend_from_slice(&bytes);
        *place = file.len();
        values.new_number(bytes.len() as f64)
    }

    fn read_file(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let mode = Self::text(values, 0)?;
        let count: u32 = values.argument(1)?;
        let (file, place) = self.opened(values)?;
        let end = file.len().min(*place + count as usize);
        let bytes = file[*place..end].to_vec();
        *place = end;
        if mode == "ascii" { values.new_text(&bytes) } else { values.new_buffer(&bytes) }
    }

    // The event loop.

    fn subscribe(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let contract: Object = values.argument(0)?;
        let contract = values.handle(contract.into(), class("contract")).ok_or(NOT_AN_EVENT)? as usize;
        let callback: Function = values.argument(1)?;
        let arguments: Vec<Value> = arguments(values).split_off(2);
        let more = values.new_list()?;
        for value in arguments {
            values.append(more, value)?;
        }
        let next = match self.made[contract].what {
            What::Timer { time, .. } => Some(self.now + time),
            _ => None,
        };
        let subscription = Subscription { contract, next, held: None };
        let itself = self.make(values, "subscription", "subscription", What::Subscription(subscription))?;
        let held = Held {
            itself: values.keep(itself.into())?,
            callback: values.keep(callback.into())?,
            more: values.keep(more.into())?,
        };
        if let Some(Made { what: What::Subscription(subscription), .. }) = self.made.last_mut() {
            subscription.held = Some(held);
        }
        Ok(itself.into())
    }

    /// The subscriptions that are not cancelled, with their places in `made`.
    fn subscriptions(&self) -> impl Iterator<Item = (usize, &Subscription)> {
        self.made.iter().enumerate().filter_map(|(index, made)| match &made.what {
            What::Subscription(subscription) if subscription.held.is_some() => Some((index, subscription)),
            _ => None,
        })
    }

    /// Nothing runs: lets the next thing happen. Says whether anything ever will.
    fn next(&mut self, script: &mut Script, pace: &mut dyn Pace) -> Result<bool, Fault> {
        if core::mem::take(&mut self.is_loop_over) {
            if let Some(Waiting::Loop(call)) = self.waiting.pop() {
                script.answer(call, Value::UNDEFINED);
            }
            return Ok(true);
        }
        let timer =
            self.subscriptions().filter_map(|(index, subscription)| subscription.next.map(|next| (next, index))).min();
        let event = self.events.front().map(|event| event.0);
        // What comes from outside is first when both are due.
        if let Some(time) = event.filter(|time| timer.is_none_or(|timer| *time <= timer.0)) {
            self.pass(time.saturating_sub(self.now));
            if self.is_stopped {
                return Ok(true);
            }
            let Some((_, name, data)) = self.events.pop_front() else { return Ok(true) };
            let (bytes, count) = data.size();
            turns::make_room(script, pace, BYTES + bytes, VALUES + count)?;
            let values = script.values().ok_or(Fault::Busy)?;
            let value = Self::value(values, &data)?;
            let mut shown = String::new();
            show(values, value, Some(&|_, _| None), &mut shown)?;
            let found =
                self.subscriptions().find(|found| self.made[found.1.contract].name == name).map(|found| found.0);
            let nobody = if found.is_none() { ", and nobody hears it" } else { "" };
            self.write(&format!("! {name} {shown}{nobody}\n"));
            if let Some(index) = found {
                self.call_back(script, index, value)?;
            }
        } else if let Some((time, index)) = timer {
            self.pass(time.saturating_sub(self.now));
            if self.is_stopped {
                return Ok(true);
            }
            let contract = self.subscriptions().find(|found| found.0 == index).map(|found| found.1.contract);
            let every = contract.and_then(|contract| match self.made[contract].what {
                What::Timer { every, .. } => every,
                _ => None,
            });
            if let What::Subscription(subscription) = &mut self.made[index].what {
                subscription.next = every.map(|every| time + every);
            }
            turns::make_room(script, pace, BYTES, VALUES)?;
            self.call_back(script, index, Value::UNDEFINED)?;
        } else {
            // The person can still stop it.
            let rest = self.stop.map(|stop| stop - self.now);
            self.pass(rest.unwrap_or(0));
            return Ok(rest.is_some());
        }
        Ok(true)
    }

    fn call_back(&mut self, script: &mut Script, index: usize, item: Value) -> Result<(), Fault> {
        let What::Subscription(Subscription { held: Some(held), .. }) = &self.made[index].what else { return Ok(()) };
        let values = script.values().ok_or(Fault::Busy)?;
        let mut arguments = Vec::from([values.kept(&held.itself), item]);
        if let Some(more) = values.read_as::<List>(values.kept(&held.more)) {
            arguments.extend((0..values.length(more)).map(|index| values.element(more, index)));
        }
        if let Some(callback) = values.read_as::<Function>(values.kept(&held.callback)) {
            let call = script.call(callback, Value::UNDEFINED, &arguments)?;
            self.waiting.push(Waiting::Callback(index, call));
        }
        Ok(())
    }

    /// A list that the function gave back is what it gets the next time, if it has the same length.
    fn called_back(
        &mut self,
        script: &mut Script,
        index: usize,
        value: Value,
        pace: &mut dyn Pace,
    ) -> Result<(), Fault> {
        turns::make_room(script, pace, BYTES, VALUES)?;
        let What::Subscription(Subscription { held: Some(held), .. }) = &mut self.made[index].what else {
            return Ok(());
        };
        let values = script.values().ok_or(Fault::Busy)?;
        let length = |list: Value| values.read_as::<List>(list).map(|list| values.length(list));
        if length(value).is_some() && length(value) == length(values.kept(&held.more)) {
            let more = values.keep(value)?;
            values.release(core::mem::replace(&mut held.more, more));
        }
        Ok(())
    }
}

impl Data {
    /// The bytes that it takes as a value of a script, and how many values it is. What grows is moved, so it counts twice.
    fn size(&self) -> (usize, usize) {
        let all = |sizes: &mut dyn Iterator<Item = (usize, usize)>| {
            sizes.fold((32, 1), |all, one| (all.0 + 16 + one.0, all.1 + one.1))
        };
        match self {
            Self::Undefined | Self::Null | Self::Boolean(_) => (0, 0),
            Self::Number(_) => (8, 1),
            Self::Text(bytes) => (bytes.len(), 1),
            Self::Bytes(bytes) => (bytes.len(), 2),
            Self::List(list) => all(&mut list.iter().map(Self::size)),
            Self::Object(fields) => all(&mut fields.iter().map(|(name, value)| {
                let (bytes, count) = value.size();
                (16 + bytes + name.len(), count + 2)
            })),
        }
    }
}

impl core::fmt::Display for Record {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(f, "{}= {}", self.text, self.end)?;
        self.place.iter().try_for_each(|place| writeln!(f, "at {place}"))
    }
}
