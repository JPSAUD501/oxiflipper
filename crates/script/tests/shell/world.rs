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
    Bytes, Class, Event, Failure, Fault, Function, Host, Kept, Kind, List, Member, Object, PAGE, Reader, Reading, Script, Text, Value,
};

use super::show::{self, MOST_TEXT, show};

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

/// The class of a function, and its name.
pub type Name = (&'static str, &'static str);

macro_rules! classes {
    ($($class:literal: $($member:literal),* $(; const $constant:literal = $value:expr)?;)*) => {
        &[$(Class {
            name: $class,
            members: &[
                $(($member, Member::Function(($class, $member))),)*
                $(($constant, Member::Number($value)),)?
            ],
            dropped: None,
        },)*]
    };
}

impl Host for World {
    type Function = Name;
    type Class = &'static str;
    type Fault = Broken;

    const CLASSES: &'static [Class<&'static str, Name>] = classes! {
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
}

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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Broken {
    NoFile,
    NoModule,
    NotAnEvent,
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
    Loop,
    /// The function of this subscription runs.
    Callback(usize),
    File(String),
}

/// How the engine is given its turns. A test only does it, and `tools/script-count` counts what each one takes.
pub trait Pace {
    fn read(&mut self, script: &mut Script<World>, reader: &mut Reader) -> Reading;
    fn run(&mut self, script: &mut Script<World>) -> Event<Name, Broken>;
}

/// So many steps each time.
pub struct Steps(pub u32);

impl Pace for Steps {
    fn read(&mut self, script: &mut Script<World>, reader: &mut Reader) -> Reading {
        script.read(reader, self.0)
    }

    fn run(&mut self, script: &mut Script<World>) -> Event<Name, Broken> {
        script.run(self.0)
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

type Values<'s, 'm> = &'s mut Script<'m, World>;
type Failed = Failure<Broken>;

/// Runs a session. `open` gives the files of `tests/scripts`.
pub fn run(session: Session, open: &dyn Fn(&str) -> Vec<u8>, memory: &mut [u8], pace: &mut dyn Pace) -> Record {
    let main = session.files.first().map(|file| file.0.clone()).expect("a session has a script");
    let files = session.files.into_iter().map(|(path, real)| (path, open(&real))).chain(session.texts).collect();
    let Session { answers, events, stop, .. } = session;
    let mut world = World { files, answers, events, stop, ..World::default() };
    let mut script = match Script::new(memory) {
        Ok(script) => script,
        Err(fault) => return Record { end: show::words(&fault, "", None), ..Record::default() },
    };
    let end = match world.start(&mut script, &main, pace) {
        Ok(()) => world.go(&mut script, pace),
        Err(failure) => world.failed(&script, &failure),
    };
    let place = script.place(0).filter(|_| world.has_failed);
    let place = place.map(|place| format!("{}:{}", String::from_utf8_lossy(place.file), place.line));
    Record { text: world.text, end, place }
}

/// What the reader of a file gets to work in.
const SCRATCH: usize = 16 * 1024;

/// Reads a file and starts it.
fn start(
    script: Values,
    name: &str,
    source: &[u8],
    names: Option<Object>,
    pace: &mut dyn Pace,
) -> Result<(), Fault> {
    let mut scratch = vec![0; SCRATCH];
    let mut reader = script.open(name.as_bytes(), &mut scratch, names)?;
    loop {
        match pace.read(script, &mut reader) {
            Reading::Paused => {}
            Reading::Page(at) => {
                let rest = &source[at as usize..];
                reader.give(&rest[..rest.len().min(PAGE)]);
            }
            Reading::Done => break,
        }
    }
    script.start(reader);
    Ok(())
}

impl World {
    fn start(&mut self, script: Values, main: &str, pace: &mut dyn Pace) -> Result<(), Failed> {
        let global = script.global();
        let filename = script.new_text(main.as_bytes())?;
        let folder = script.new_text(FOLDER.trim_end_matches('/').as_bytes())?;
        let console = script.module("console");
        script.set(global, "__filename", filename)?;
        script.set(global, "__dirname", folder)?;
        script.set(global, "console", console)?;
        let source = self.file(main).cloned().unwrap_or_default();
        Ok(start(script, main, &source, None, pace)?)
    }

    fn go(&mut self, script: Values, pace: &mut dyn Pace) -> String {
        loop {
            if self.is_stopped {
                return "(stopped)".to_owned();
            }
            if self.text.len() > MOST_TEXT {
                return "(too long)".to_owned();
            }
            let result = match pace.run(script) {
                Event::Paused | Event::Dropped(..) => Ok(()),
                Event::Call(("", "load")) => self.load(script, pace),
                Event::Call(("event_loop", "run")) => {
                    self.is_loop_over = false;
                    self.waiting.push(Waiting::Loop);
                    self.write("event_loop.run()\n");
                    Ok(())
                }
                Event::Call(function) => self.call(script, function).map(|value| script.answer(value)),
                Event::Returned(value) => match self.waiting.pop() {
                    Some(Waiting::Callback(subscription)) => self.called_back(script, subscription, value),
                    Some(_) => {
                        script.answer(value);
                        Ok(())
                    }
                    None => {
                        let mut text = String::new();
                        return match show(script, value, Some(&|script, value| self.name(script, value)), &mut text) {
                            Ok(()) => text,
                            Err(fault) => show::words(&fault, "", None),
                        };
                    }
                },
                Event::Idle => match self.next(script) {
                    Ok(true) => Ok(()),
                    Ok(false) => return "(waits)".to_owned(),
                    Err(failure) => Err(failure),
                },
                Event::Failed(failure) => return self.failed(script, &failure),
            };
            if let Err(failure) = result {
                script.fail(failure);
            }
        }
    }

    fn failed(&mut self, script: &Script<World>, failure: &Failed) -> String {
        self.has_failed = true;
        let wrong = script.arguments().find(|value| matches!(script.kind(*value), Kind::Function));
        let mut text = String::new();
        for waiting in &self.waiting {
            if let Waiting::File(name) = waiting {
                let _ = write!(text, "failed to exec file \"{name}\": ");
            }
        }
        text + &match failure {
            Failure::Module(Broken::NoFile) => "failed to read file".to_owned(),
            Failure::Module(Broken::NoModule) => "no such module".to_owned(),
            Failure::Module(Broken::NotAnEvent) => "not an event".to_owned(),
            Failure::Script(fault) => show::words(fault, &String::from_utf8_lossy(script.subject()), wrong),
        }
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

    fn name(&self, script: &Script<World>, value: Value) -> Option<String> {
        if let Some(index) = MADE.iter().find_map(|class| script.handle(value, class)) {
            return Some(self.made[index as usize].name.clone());
        }
        World::CLASSES.iter().find(|class| value == script.module(class.name)).map(|class| class.name.to_owned())
    }

    /// Something that is counted with those of its name: the first dialog is `dialog0`.
    fn make(&mut self, script: Values, class: &'static str, name: &str, what: What) -> Result<Object, Fault> {
        let is_one_of_them =
            |made: &&Made| made.name.strip_prefix(name).is_some_and(|rest| rest.parse::<u32>().is_ok());
        let name = format!("{name}{}", self.made.iter().filter(is_one_of_them).count());
        self.make_named(script, class, name, what)
    }

    fn make_named(&mut self, script: Values, class: &'static str, name: String, what: What) -> Result<Object, Fault> {
        self.made.push(Made { name, what });
        script.new_handle(class, self.made.len() as u32 - 1)
    }

    /// The one that a function was called on.
    fn this(&self, script: &Script<World>, class: &'static str) -> Result<usize, Fault> {
        script.this(class).map(|index| index as usize)
    }

    fn value(script: Values, data: &Data) -> Result<Value, Fault> {
        Ok(match data {
            Data::Undefined => Value::UNDEFINED,
            Data::Null => Value::NULL,
            Data::Boolean(is) => Value::bool(*is),
            Data::Number(number) => script.new_number(*number)?,
            Data::Text(text) => script.new_text(text)?,
            Data::Bytes(bytes) => script.new_buffer(bytes)?,
            Data::List(all) => {
                let list = script.new_list()?;
                for data in all {
                    let value = Self::value(script, data)?;
                    script.append(list, value)?;
                }
                list.into()
            }
            Data::Object(fields) => {
                let object = script.new_object()?;
                for (name, data) in fields {
                    let value = Self::value(script, data)?;
                    script.set(object, &String::from_utf8_lossy(name), value)?;
                }
                object.into()
            }
        })
    }

    fn text(script: &Script<World>, index: u8) -> Result<String, Fault> {
        let text: Text = script.argument(index)?;
        Ok(String::from_utf8_lossy(script.text(text)).into_owned())
    }

    // What a script calls.

    /// Writes a call down with its arguments, does it, and writes down what it gives.
    fn call(&mut self, script: Values, (class, member): Name) -> Result<Value, Failed> {
        let prefix = match (class, member) {
            ("", "print") => Some("> ".to_owned()),
            ("console", _) => Some(format!("[{member}] ")),
            _ => None,
        };
        if let Some(prefix) = prefix {
            self.write(&prefix);
            show::print(script, &mut self.text)?;
            return Ok(Value::UNDEFINED);
        }
        let mut line = match class {
            "" => member.to_owned(),
            _ if MADE.contains(&class) => format!("{}.{member}", self.made[self.this(script, class)?].name),
            _ => format!("{class}.{member}"),
        };
        line.push('(');
        let arguments: Vec<Value> = script.arguments().collect();
        for (index, value) in arguments.into_iter().enumerate() {
            if index > 0 {
                line += ", ";
            }
            show(script, value, Some(&|script, value| self.name(script, value)), &mut line)?;
        }
        line.push(')');
        self.write(&line);
        let mut result = self.act(script, (class, member));
        if let Ok(None) = result {
            result = self.answer(script, class, member).map(Some).map_err(Failed::from);
        }
        // Time passes after the line, and not before it.
        let (value, takes) = match result {
            Ok(value) => value.unwrap_or((Value::UNDEFINED, 0)),
            Err(failure) => {
                self.text.push('\n');
                return Err(failure);
            }
        };
        if value != Value::UNDEFINED {
            self.text += " = ";
            let mut text = String::new();
            show(script, value, Some(&|script, value| self.name(script, value)), &mut text)?;
            self.text += &text;
        }
        self.text.push('\n');
        self.pass(takes);
        Ok(value)
    }

    /// The next answer of the list. The last one stays.
    fn answer(&mut self, script: Values, class: &str, member: &str) -> Result<(Value, u32), Fault> {
        let name = if class.is_empty() { member.to_owned() } else { format!("{class}.{member}") };
        let mut places =
            self.answers.iter().enumerate().filter(|answer| answer.1.function == name).map(|found| found.0);
        let Some(first) = places.next() else { return Ok((Value::UNDEFINED, 0)) };
        let Answer { takes, value, .. } = &self.answers[first];
        let answer = (Self::value(script, value)?, *takes);
        if places.next().is_some() {
            self.answers.remove(first);
        }
        Ok(answer)
    }

    /// What works for real, or nothing when the list has the answer.
    fn act(&mut self, script: Values, function: Name) -> Result<Option<(Value, u32)>, Failed> {
        let value = match function {
            ("", "delay") => return Ok(Some((Value::UNDEFINED, script.argument(0)?))),
            ("", "require") => self.require(script)?,
            ("math", "floor") => {
                let number: f64 = script.argument(0)?;
                // `floor` needs the standard library.
                let whole = number as i64 as f64;
                script.new_number(if whole > number { whole - 1.0 } else { whole })?
            }
            ("event_loop", "timer") => {
                let often = Self::text(script, 0)?;
                let time: u32 = script.argument(1)?;
                let every = (often == "periodic").then_some(time);
                self.make(script, "contract", "timer", What::Timer { every, time })?.into()
            }
            ("event_loop", "subscribe") => self.subscribe(script)?,
            ("event_loop", "stop") => {
                self.is_loop_over = true;
                Value::UNDEFINED
            }
            ("subscription", "cancel") => {
                let index = self.this(script, "subscription")?;
                if let What::Subscription(subscription) = &mut self.made[index].what
                    && let Some(held) = subscription.held.take()
                {
                    script.release(held.itself);
                    script.release(held.callback);
                    script.release(held.more);
                }
                Value::UNDEFINED
            }
            ("viewDispatcher", "switchTo") => {
                let view: Object = script.argument(0)?;
                if let Some(dispatcher) = &self.dispatcher
                    && let Some(dispatcher) = script.read_as::<Object>(script.kept(dispatcher))
                {
                    script.set(dispatcher, "currentView", view.into())?;
                }
                Value::UNDEFINED
            }
            ("factory", _) => self.make_view(script)?,
            ("gui/icon", _) => self.make(script, "icon", "icon", What::Plain)?.into(),
            ("gpio", "get") => self.make(script, "pin", "pin", What::Plain)?.into(),
            ("pin", "interrupt") => self.make(script, "contract", "interrupt", What::Plain)?.into(),
            ("storage", "fileExists") => Value::bool(self.file(&Self::text(script, 0)?).is_some()),
            ("storage", "openFile") => self.open(script)?,
            ("storage", "remove") => {
                let path = Self::text(script, 0)?;
                let count = self.files.len();
                self.files.retain(|file| file.0 != path);
                Value::bool(self.files.len() < count)
            }
            ("file", "write") => self.write_file(script)?,
            ("file", "read") => self.read_file(script)?,
            _ => return Ok(None),
        };
        Ok(Some((value, 0)))
    }

    fn require(&mut self, script: Values) -> Result<Value, Failed> {
        let name = Self::text(script, 0)?;
        let name = ["@flipperdevices/fz-sdk/", "@next-flip/fz-sdk-mntm/"]
            .iter()
            .find_map(|package| name.strip_prefix(package))
            .unwrap_or(&name);
        if let Some(module) = self.modules.iter().find(|module| module.0 == name) {
            return Ok(script.kept(&module.1));
        }
        let is_view = |name: &str| VIEWS.iter().any(|view| view.0 == name);
        let module = match name {
            "gui" => {
                let gui = self.make_named(script, "gui", name.to_owned(), What::Plain)?;
                let dispatcher = self.make_named(script, "viewDispatcher", "viewDispatcher".to_owned(), What::Plain)?;
                let navigation = self.make_named(script, "contract", "navigation".to_owned(), What::Plain)?;
                script.set(dispatcher, "navigation", navigation.into())?;
                script.set(dispatcher, "currentView", Value::NULL)?;
                script.set(gui, "viewDispatcher", dispatcher.into())?;
                self.dispatcher = Some(script.keep(dispatcher.into())?);
                gui.into()
            }
            _ if name.strip_prefix("gui/").is_some_and(is_view) => {
                self.make_named(script, "factory", name.to_owned(), What::Plain)?.into()
            }
            _ => match World::CLASSES.iter().find(|class| class.name == name && !MADE.contains(&name)) {
                Some(class) => script.module(class.name),
                None => return Err(Failure::Module(Broken::NoModule)),
            },
        };
        self.modules.push((name.to_owned(), script.keep(module)?));
        Ok(module)
    }

    fn make_view(&mut self, script: Values) -> Result<Value, Fault> {
        let factory = &self.made[self.this(script, "factory")?].name;
        let kind = VIEWS.iter().find(|view| factory.strip_prefix("gui/") == Some(view.0));
        let (kind, contracts) = kind.expect("a factory is made for a view");
        let view = self.make(script, "view", kind, What::Plain)?;
        let name = self.made.last().map(|made| made.name.clone()).unwrap_or_default();
        for contract in *contracts {
            let made = self.make_named(script, "contract", format!("{name}.{contract}"), What::Plain)?;
            script.set(view, contract, made.into())?;
        }
        Ok(view.into())
    }

    // Files.

    fn load(&mut self, script: Values, pace: &mut dyn Pace) -> Result<(), Failed> {
        let path = Self::text(script, 0)?;
        let names = script.argument::<Object>(1).ok();
        self.waiting.push(Waiting::File(path.clone()));
        let source = self.file(&path).cloned().ok_or(Failure::Module(Broken::NoFile))?;
        Ok(start(script, &path, &source, names, pace)?)
    }

    fn open(&mut self, script: Values) -> Result<Value, Fault> {
        let path = Self::text(script, 0)?;
        let mode = Self::text(script, 2)?;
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
        Ok(self.make(script, "file", "file", What::File { path, place })?.into())
    }

    /// The content of the file that a function was called on, and where in it the next byte is.
    fn opened(&mut self, script: &Script<World>) -> Result<(&mut Vec<u8>, &mut usize), Fault> {
        let index = self.this(script, "file")?;
        let What::File { path, place } = &mut self.made[index].what else { return Err(Fault::BadArgument(0)) };
        let file = self.files.iter_mut().find(|file| file.0 == *path).ok_or(Fault::BadArgument(0))?;
        Ok((&mut file.1, place))
    }

    fn write_file(&mut self, script: Values) -> Result<Value, Fault> {
        let bytes = match script.argument::<Text>(0) {
            Ok(text) => script.text(text).to_vec(),
            Err(_) => script.bytes(script.argument::<Bytes>(0)?).to_vec(),
        };
        let (file, place) = self.opened(script)?;
        file.truncate(*place);
        file.extend_from_slice(&bytes);
        *place = file.len();
        script.new_number(bytes.len() as f64)
    }

    fn read_file(&mut self, script: Values) -> Result<Value, Fault> {
        let mode = Self::text(script, 0)?;
        let count: u32 = script.argument(1)?;
        let (file, place) = self.opened(script)?;
        let end = file.len().min(*place + count as usize);
        let bytes = file[*place..end].to_vec();
        *place = end;
        if mode == "ascii" { script.new_text(&bytes) } else { script.new_buffer(&bytes) }
    }

    // The event loop.

    fn subscribe(&mut self, script: Values) -> Result<Value, Failed> {
        let contract: Object = script.argument(0)?;
        let contract = script.handle(contract.into(), "contract").ok_or(Failure::Module(Broken::NotAnEvent))? as usize;
        let callback: Function = script.argument(1)?;
        let arguments: Vec<Value> = script.arguments().skip(2).collect();
        let more = script.new_list()?;
        for value in arguments {
            script.append(more, value)?;
        }
        let next = match self.made[contract].what {
            What::Timer { time, .. } => Some(self.now + time),
            _ => None,
        };
        let subscription = Subscription { contract, next, held: None };
        let itself = self.make(script, "subscription", "subscription", What::Subscription(subscription))?;
        let held = Held {
            itself: script.keep(itself.into())?,
            callback: script.keep(callback.into())?,
            more: script.keep(more.into())?,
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
    fn next(&mut self, script: Values) -> Result<bool, Failed> {
        if core::mem::take(&mut self.is_loop_over) {
            self.waiting.pop();
            script.answer(Value::UNDEFINED);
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
            let value = Self::value(script, &data)?;
            let mut shown = String::new();
            show(script, value, Some(&|_, _| None), &mut shown)?;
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
            self.call_back(script, index, Value::UNDEFINED)?;
        } else {
            // The person can still stop it.
            let rest = self.stop.map(|stop| stop - self.now);
            self.pass(rest.unwrap_or(0));
            return Ok(rest.is_some());
        }
        Ok(true)
    }

    fn call_back(&mut self, script: Values, index: usize, item: Value) -> Result<(), Fault> {
        let What::Subscription(Subscription { held: Some(held), .. }) = &self.made[index].what else { return Ok(()) };
        let mut arguments = Vec::from([script.kept(&held.itself), item]);
        if let Some(more) = script.read_as::<List>(script.kept(&held.more)) {
            arguments.extend((0..script.length(more)).map(|index| script.element(more, index)));
        }
        if let Some(callback) = script.read_as::<Function>(script.kept(&held.callback)) {
            script.call(callback, Value::UNDEFINED, &arguments);
            self.waiting.push(Waiting::Callback(index));
        }
        Ok(())
    }

    /// A list that the function gave back is what it gets the next time, if it has the same length.
    fn called_back(&mut self, script: Values, index: usize, value: Value) -> Result<(), Failed> {
        let What::Subscription(Subscription { held: Some(held), .. }) = &mut self.made[index].what else {
            return Ok(());
        };
        let length = |list: Value| script.read_as::<List>(list).map(|list| script.length(list));
        if length(value).is_some() && length(value) == length(script.kept(&held.more)) {
            let more = script.keep(value)?;
            script.release(core::mem::replace(&mut held.more, more));
        }
        Ok(())
    }
}

impl core::fmt::Display for Record {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(f, "{}= {}", self.text, self.end)?;
        self.place.iter().try_for_each(|place| writeln!(f, "at {place}"))
    }
}
