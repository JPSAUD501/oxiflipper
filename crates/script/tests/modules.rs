// SPDX-License-Identifier: GPL-3.0-only

//! A sketch of `event_loop`, `gui` and `serial` on the door of the engine, with a made-up device behind it. It runs
//! Momentum's own examples as they are. The real modules are not here: this is the proof that they fit.

use std::collections::{BTreeMap, VecDeque};

use oxiflipper_script::{
    Bytes, CallId, Choice, Class, ClassId, Classes, Event, Fault, File, Function, JavaScript, Kept, Kind, List, Member,
    Object, OneOf, PAGE, Reading, Script, Text, Value, Values,
};

const fn class(name: &'static str, members: &'static [(&'static str, Member)]) -> Class {
    Class { name, members, is_owned: false }
}

static CLASSES: &[Class] = &[
    class(
        "global",
        &[
            ("print", Member::Function),
            ("require", Member::Function),
            ("checkSdkCompatibility", Member::Function),
            ("doesSdkSupport", Member::Function),
        ],
    ),
    class(
        "event_loop",
        &[
            ("timer", Member::Function),
            ("subscribe", Member::Function),
            ("run", Member::Function),
            ("stop", Member::Function),
        ],
    ),
    class("subscription", &[("cancel", Member::Function)]),
    class("contract", &[]),
    class("gui", &[]),
    class("dispatcher", &[("switchTo", Member::Function)]),
    // `gui/submenu` and its kind. The number of the object says which one.
    class("factory", &[("make", Member::Function), ("makeWith", Member::Function)]),
    Class { name: "view", members: &[("set", Member::Function), ("setChildren", Member::Function)], is_owned: true },
    class("icons", &[("getBuiltin", Member::Function)]),
    class("icon", &[]),
    class("file_picker", &[("pickFile", Member::Function)]),
    class("flipper", &[("getName", Member::Function)]),
    class("math", &[("floor", Member::Function), ("PI", Member::Number(core::f64::consts::PI))]),
    class("serial", &[("setup", Member::Function), ("write", Member::Function), ("readBytes", Member::Function)]),
];

/// The number of a class.
fn id(name: &str) -> ClassId {
    let place = CLASSES.iter().position(|class| class.name == name).expect("there is such a class");
    Classes::FIRST.plus(place as u8)
}

// What went wrong in a module, by its number.
const NO_MODULE: Fault = Fault::Module(0);
const WRONG_SDK: Fault = Fault::Module(1);
const NO_PORT: Fault = Fault::Module(2);

/// The modules in `gui/`, and what a person can do in the view of each one.
const VIEWS: &[(&str, &[&str])] = &[
    ("gui/loading", &[]),
    ("gui/submenu", &["chosen"]),
    ("gui/empty_screen", &[]),
    ("gui/text_input", &["input"]),
    ("gui/byte_input", &["input"]),
    ("gui/text_box", &[]),
    ("gui/dialog", &["input"]),
    ("gui/button_menu", &["input"]),
    ("gui/button_panel", &["input"]),
    ("gui/menu", &["chosen"]),
    ("gui/number_input", &["input"]),
    ("gui/popup", &["timeout"]),
    ("gui/vi_list", &["valueUpdate"]),
    ("gui/widget", &["button"]),
];

#[derive(Clone, Copy)]
struct Often;

impl Choice for Often {
    const CHOICES: &'static [(&'static str, Self)] = &[("periodic", Self)];
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Parity {
    None,
    Even,
    Odd,
}

impl Choice for Parity {
    const CHOICES: &'static [(&'static str, Self)] = &[("none", Self::None), ("even", Self::Even), ("odd", Self::Odd)];
}

/// What a person or a wire does.
#[derive(Clone, Debug)]
enum Act {
    Number(&'static str, f64),
    Text(&'static str, &'static str),
    Back,
    Pick(&'static str),
    Receive(&'static [u8]),
}

enum Contract {
    Timer { every: Option<u32>, next: u32 },
    View(usize, &'static str),
    Navigation,
}

struct Subscription {
    contract: u32,
    itself: Kept,
    callback: Kept,
    arguments: Kept,
}

#[derive(Default)]
struct View {
    kind: usize,
    fields: BTreeMap<String, String>,
}

/// What the script waits for.
enum Waiting {
    Loop(CallId),
    File(CallId),
    Bytes { call: CallId, count: usize, until: Option<u32> },
}

impl Waiting {
    fn call(&self) -> CallId {
        match self {
            Self::Loop(call) | Self::File(call) | Self::Bytes { call, .. } => *call,
        }
    }
}

struct Bench<'m> {
    script: Script<'m>,
    now: u32,
    /// What happens later, and when.
    acts: VecDeque<(u32, Act)>,
    printed: Vec<String>,
    modules: Vec<(String, Kept)>,
    contracts: Vec<Contract>,
    subscriptions: Vec<Option<Subscription>>,
    /// The subscription whose function runs.
    running: Option<usize>,
    /// Its functions run while it waits for the loop, and can wait for something else.
    waiting: Vec<Waiting>,
    is_stopped: bool,
    views: Vec<View>,
    /// Every view that was on the display, with its text.
    shown: Vec<String>,
    speed: u32,
    parity: Option<Parity>,
    received: VecDeque<u8>,
    sent: Vec<u8>,
}

type Answer = Result<Option<Value>, Fault>;

const DONE: Answer = Ok(Some(Value::UNDEFINED));

impl<'m> Bench<'m> {
    fn new(script: Script<'m>, acts: &[(u32, Act)]) -> Self {
        Self {
            script,
            now: 0,
            acts: acts.iter().cloned().collect(),
            printed: Vec::new(),
            modules: Vec::new(),
            contracts: Vec::new(),
            subscriptions: Vec::new(),
            running: None,
            waiting: Vec::new(),
            is_stopped: false,
            views: Vec::new(),
            shown: Vec::new(),
            speed: 0,
            parity: None,
            received: VecDeque::new(),
            sent: Vec::new(),
        }
    }

    /// Runs the script until it ends, or until the given time.
    fn run(&mut self, until: u32) -> Event {
        while self.now < until {
            match self.script.run(50) {
                Event::Paused { .. } => {}
                Event::Call(call, class, item) => {
                    self.make_room();
                    let class = &CLASSES[Classes::FIRST.places_to(class).expect("a class") as usize];
                    match self.call(call, class.name, class.members[item as usize].0) {
                        Ok(Some(value)) => self.answer(call, value),
                        Ok(None) => {}
                        Err(fault) => {
                            self.script.fail(call, fault);
                        }
                    }
                }
                Event::Dropped(_, view) => self.shown.push(format!("view {view} is gone")),
                Event::Returned(call, value) => match self.running.take() {
                    None => return Event::Returned(call, value),
                    Some(subscription) => self.called_back(subscription, value),
                },
                Event::Idle => {
                    self.make_room();
                    self.wait();
                }
                // The function that the loop had called, or what the script waited for.
                Event::Left(call) => match self.waiting.iter().position(|waiting| waiting.call() == call) {
                    Some(index) => drop(self.waiting.remove(index)),
                    None => self.running = None,
                },
                event @ (Event::Failed(_) | Event::Needs(_)) => return event,
            }
        }
        Event::Idle
    }

    fn values(&mut self) -> &mut (dyn Values + 'm) {
        self.script.values().expect("it is at rest")
    }

    fn answer(&mut self, call: CallId, value: Value) {
        assert!(self.script.answer(call, value), "nobody waits for it");
    }

    /// None of these modules makes more than this for one call.
    fn make_room(&mut self) {
        while !self.script.room_for(1024, 32).expect("there is memory") {
            self.keep_running();
        }
    }

    /// Only the collector has something to do.
    fn keep_running(&mut self) {
        match self.script.run(50) {
            Event::Paused { .. } => {}
            Event::Dropped(_, view) => self.shown.push(format!("view {view} is gone")),
            event => panic!("{event:?}"),
        }
    }

    /// Nothing runs: lets the next thing happen.
    fn wait(&mut self) {
        if let Some(&Waiting::Loop(call)) = self.waiting.last()
            && std::mem::take(&mut self.is_stopped)
        {
            self.waiting.pop();
            return self.answer(call, Value::UNDEFINED);
        }
        if let Some(&Waiting::Bytes { call, count, until }) = self.waiting.last() {
            if self.received.len() >= count {
                let bytes: Vec<u8> = self.received.drain(..count).collect();
                let bytes = self.values().new_buffer(&bytes).expect("there is memory");
                self.waiting.pop();
                return self.answer(call, bytes);
            }
            if until.is_some_and(|until| self.now >= until) {
                self.waiting.pop();
                return self.answer(call, Value::UNDEFINED);
            }
        }
        if self.acts.front().is_some_and(|act| act.0 <= self.now)
            && let Some((_, act)) = self.acts.pop_front()
        {
            return self.act(act);
        }
        // Only the loop hears a timer. A function that waits for a file is not called again in the middle.
        let now = self.now;
        let is_due = |contract: &Contract| matches!(contract, Contract::Timer { next, .. } if *next <= now);
        if let Some(Waiting::Loop(_)) = self.waiting.last()
            && let Some(due) = self.contracts.iter().position(is_due)
        {
            if let Contract::Timer { every, next } = &mut self.contracts[due] {
                *next = every.map_or(u32::MAX, |every| *next + every);
            }
            return self.fire(due as u32, Value::UNDEFINED);
        }
        self.now += 1;
    }

    fn act(&mut self, act: Act) {
        let (name, item) = match act {
            Act::Number(name, number) => (name, self.values().new_number(number).expect("there is memory")),
            Act::Text(name, text) => (name, self.values().new_text(text.as_bytes()).expect("there is memory")),
            Act::Back => ("", Value::UNDEFINED),
            Act::Pick(path) => {
                let Some(Waiting::File(call)) = self.waiting.pop() else { panic!("nobody asked for a file") };
                let path = self.values().new_text(path.as_bytes()).expect("there is memory");
                return self.answer(call, path);
            }
            Act::Receive(bytes) => return self.received.extend(bytes),
        };
        let current =
            self.shown.len().checked_sub(1).and_then(|last| self.shown[last].split(':').next()).map(str::to_owned);
        let contract = self.contracts.iter().position(|contract| match contract {
            Contract::View(view, other) => {
                *other == name && Some(VIEWS[self.views[*view].kind].0) == current.as_deref()
            }
            Contract::Navigation => name.is_empty(),
            Contract::Timer { .. } => false,
        });
        self.fire(contract.expect("the view on the display has this") as u32, item);
    }

    /// Calls the function that is subscribed to something.
    fn fire(&mut self, contract: u32, item: Value) {
        let found = self.subscriptions.iter().enumerate().find_map(|(index, subscription)| {
            subscription.as_ref().filter(|subscription| subscription.contract == contract).map(|found| (index, found))
        });
        let Some((index, subscription)) = found else { return };
        let values = self.script.values().expect("it is at rest");
        let mut arguments = vec![values.kept(&subscription.itself), item];
        let more: List = values.read_as(values.kept(&subscription.arguments)).expect("it is a list");
        arguments.extend((0..values.length(more)).map(|index| values.element(more, index)));
        let callback: Function = values.read_as(values.kept(&subscription.callback)).expect("it is a function");
        self.running = Some(index);
        self.script.call(callback, Value::UNDEFINED, &arguments).expect("there is memory");
    }

    /// A list that the function gave back is what it gets the next time.
    fn called_back(&mut self, index: usize, value: Value) {
        self.make_room();
        let values = self.script.values().expect("it is at rest");
        if values.kind(value) == Kind::Array
            && let Some(subscription) = &mut self.subscriptions[index]
        {
            let new = values.keep(value).expect("there is memory");
            values.release(std::mem::replace(&mut subscription.arguments, new));
        }
    }

    fn text(&mut self, index: u8) -> Result<String, Fault> {
        let values = self.values();
        let text: Text = values.argument(index)?;
        Ok(String::from_utf8_lossy(values.text(text)).into_owned())
    }

    fn contract(&mut self, contract: Contract) -> Result<Value, Fault> {
        self.contracts.push(contract);
        let number = self.contracts.len() as u32 - 1;
        Ok(self.values().new_handle(id("contract"), number)?.into())
    }

    fn call(&mut self, call: CallId, class: &str, member: &str) -> Answer {
        let now = self.now;
        let values = self.script.values().expect("it is at rest");
        match (class, member) {
            (_, "print") => {
                let mut line = Vec::new();
                for value in (0..).map_while(|index| values.given(index)) {
                    values.show(value, &mut |bytes| line.extend_from_slice(bytes))?;
                    line.push(b' ');
                }
                self.printed.push(String::from_utf8_lossy(&line).trim_end().to_owned());
                DONE
            }
            (_, "require") => self.require().map(Some),
            (_, "checkSdkCompatibility") => {
                let wanted: (u32, u32) = (values.argument(0)?, values.argument(1)?);
                if wanted == (1, 0) { DONE } else { Err(WRONG_SDK) }
            }
            (_, "doesSdkSupport") => {
                let names: List = values.argument(0)?;
                let is_known = |name: Text| values.text(name) == b"gui-textinput-illegalsymbols";
                let mut names = (0..values.length(names)).map(|index| values.element(names, index));
                Ok(Some(Value::bool(names.all(|name| values.read_as(name).is_some_and(is_known)))))
            }
            ("math", "floor") => {
                let number: f64 = values.argument(0)?;
                values.new_number(number.floor()).map(Some)
            }
            ("flipper", "getName") => values.new_text(b"Oxi").map(Some),
            ("event_loop", "timer") => {
                let often: Option<OneOf<Often>> = values.argument(0).unwrap_or(None);
                let time: u32 = values.argument(1)?;
                self.contract(Contract::Timer { every: often.map(|_| time), next: now + time }).map(Some)
            }
            ("event_loop", "subscribe") => self.subscribe().map(Some),
            ("event_loop", "run") => {
                self.waiting.push(Waiting::Loop(call));
                self.script.park(call);
                Ok(None)
            }
            ("event_loop", "stop") => {
                self.is_stopped = true;
                DONE
            }
            ("subscription", "cancel") => {
                let index = values.this(id("subscription"))?;
                if let Some(gone) = self.subscriptions[index as usize].take() {
                    values.release(gone.itself);
                    values.release(gone.callback);
                    values.release(gone.arguments);
                }
                DONE
            }
            ("icons", "getBuiltin") => {
                values.argument::<Text>(0)?;
                Ok(Some(values.new_handle(id("icon"), 0)?.into()))
            }
            ("file_picker", "pickFile") => {
                let folder = self.text(0)?;
                self.shown.push(format!("files in {folder}"));
                self.waiting.push(Waiting::File(call));
                Ok(None)
            }
            ("factory", "make") => self.make(None).map(Some),
            ("factory", "makeWith") => {
                let fields = values.argument(0)?;
                self.make(fields).map(Some)
            }
            ("view", "set") => {
                let view = values.this(id("view"))?;
                let value = values.argument(1)?;
                let name = self.text(0)?;
                self.set(view, name, value)?;
                DONE
            }
            ("view", "setChildren") => {
                let view = values.this(id("view"))?;
                let children: List = values.argument(0)?;
                let first: Object = values.read_as(values.element(children, 0)).ok_or(Fault::BadArgument(0))?;
                let text: Value = values.field(first, "text")?;
                self.set(view, "text".to_owned(), text)?;
                DONE
            }
            ("dispatcher", "switchTo") => {
                let view: Object = values.argument(0)?;
                let number = values.handle(view.into(), id("view")).ok_or(Fault::BadArgument(0))?;
                let dispatcher = self.module("viewDispatcher").expect("the script has it from there");
                let values = self.values();
                let dispatcher: Object = values.read_as(dispatcher).expect("it is an object");
                values.set(dispatcher, "currentView", view.into())?;
                let View { kind, fields } = &self.views[number as usize];
                let text = fields.get("text").or(fields.get("header")).map_or("", String::as_str);
                self.shown.push(format!("{}: {text}", VIEWS[*kind].0));
                DONE
            }
            ("serial", "setup") => {
                values.argument::<Text>(0)?;
                self.speed = values.argument(1)?;
                if let Some(options) = values.argument::<Option<Object>>(2)? {
                    self.parity = values.field::<Option<OneOf<Parity>>>(options, "parity")?.map(|parity| parity.0);
                }
                DONE
            }
            ("serial", "write") => {
                let bytes: Bytes = values.argument(0)?;
                self.sent.extend_from_slice(values.bytes(bytes));
                DONE
            }
            ("serial", "readBytes") => {
                if self.speed == 0 {
                    return Err(NO_PORT);
                }
                let count = values.argument::<u32>(0)? as usize;
                let until = values.argument::<Option<u32>>(1)?.map(|time| now + time);
                self.waiting.push(Waiting::Bytes { call, count, until });
                Ok(None)
            }
            function => panic!("nobody has {function:?}"),
        }
    }

    fn module(&mut self, name: &str) -> Option<Value> {
        let values = self.script.values().expect("it is at rest");
        self.modules.iter().find(|module| module.0 == name).map(|module| values.kept(&module.1))
    }

    fn require(&mut self) -> Result<Value, Fault> {
        let name = self.text(0)?;
        let name = name.strip_prefix("@flipperdevices/fz-sdk/").unwrap_or(&name);
        if let Some(module) = self.module(name) {
            return Ok(module);
        }
        let values = self.values();
        let module: Value = match name {
            "event_loop" => id("event_loop").into(),
            "gui/icon" => id("icons").into(),
            "gui/file_picker" => id("file_picker").into(),
            "flipper" => id("flipper").into(),
            "math" => id("math").into(),
            "serial" => id("serial").into(),
            "gui" => {
                let gui = values.new_handle(id("gui"), 0)?;
                let dispatcher = values.new_handle(id("dispatcher"), 0)?;
                values.set(gui, "viewDispatcher", dispatcher.into())?;
                let navigation = self.contract(Contract::Navigation)?;
                let values = self.values();
                values.set(dispatcher, "navigation", navigation)?;
                let dispatcher = values.keep(dispatcher.into())?;
                self.modules.push(("viewDispatcher".to_owned(), dispatcher));
                gui.into()
            }
            _ => match VIEWS.iter().position(|view| view.0 == name) {
                Some(kind) => values.new_handle(id("factory"), kind as u32)?.into(),
                None => return Err(NO_MODULE),
            },
        };
        let kept = self.values().keep(module)?;
        self.modules.push((name.to_owned(), kept));
        Ok(module)
    }

    fn subscribe(&mut self) -> Result<Value, Fault> {
        let number = self.subscriptions.len() as u32;
        let values = self.values();
        let contract: Object = values.argument(0)?;
        let contract = values.handle(contract.into(), id("contract")).ok_or(Fault::BadArgument(0))?;
        let callback: Function = values.argument(1)?;
        let arguments = values.new_list()?;
        for value in (2..).map_while(|index| values.given(index)).collect::<Vec<_>>() {
            values.append(arguments, value)?;
        }
        let itself = values.new_handle(id("subscription"), number)?;
        let subscription = Subscription {
            contract,
            itself: values.keep(itself.into())?,
            callback: values.keep(callback.into())?,
            arguments: values.keep(arguments.into())?,
        };
        self.subscriptions.push(Some(subscription));
        Ok(itself.into())
    }

    fn make(&mut self, fields: Option<Object>) -> Result<Value, Fault> {
        let kind = self.values().this(id("factory"))? as usize;
        let number = self.views.len();
        self.views.push(View { kind, fields: BTreeMap::new() });
        let view = self.values().new_handle(id("view"), number as u32)?;
        for name in VIEWS[kind].1 {
            let contract = self.contract(Contract::View(number, name))?;
            self.values().set(view, name, contract)?;
        }
        if let Some(fields) = fields {
            let values = self.values();
            let mut all = Vec::new();
            let mut fields = values.fields(fields);
            while let Some((name, value)) = values.next_field(&mut fields)? {
                all.push((String::from_utf8_lossy(values.text(name)).into_owned(), value));
            }
            for (name, value) in all {
                self.set(number as u32, name, value)?;
            }
        }
        Ok(view.into())
    }

    fn set(&mut self, view: u32, name: String, value: Value) -> Result<(), Fault> {
        let mut text = Vec::new();
        self.values().show(value, &mut |bytes| text.extend_from_slice(bytes))?;
        self.views[view as usize].fields.insert(name, String::from_utf8_lossy(&text).into_owned());
        Ok(())
    }
}

/// Reads a file, which runs next.
fn read<'m>(mut script: Script<'m>, classes: &'m Classes, source: &[u8]) -> Script<'m> {
    while !script.ready_to_read() {
        script.run(50);
    }
    let mut scratch = [0; 4096];
    let mut file = File::<JavaScript>::open(script.pause(), b"test.js", &mut scratch, None).expect("there is a script");
    loop {
        match file.read(50) {
            Reading::Paused => {}
            Reading::Page(at) => {
                let rest = &source[at as usize..];
                file.give(&rest[..rest.len().min(PAGE)]);
            }
            Reading::Done => break,
        }
    }
    let mut script = Script::resume(file.close(), classes).expect("there is a script");
    script.start();
    script
}

fn example(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/scripts/modules/{name}", env!("CARGO_MANIFEST_DIR"))).expect("the example is there")
}

/// Runs a script until the given time, and gives what it left behind.
fn on_bench<T>(source: &[u8], acts: &[(u32, Act)], until: u32, look: impl FnOnce(&mut Bench, Event) -> T) -> T {
    let mut memory = vec![0; 48 * 1024];
    let classes = Classes::new(CLASSES);
    let script = Script::new(&mut memory, &classes).expect("there is memory");
    let mut bench = Bench::new(read(script, &classes, source), acts);
    let end = bench.run(until);
    look(&mut bench, end)
}

#[test]
fn the_event_loop_example_counts_with_two_timers() {
    on_bench(&example("event_loop.js"), &[], 10_000, |bench, end| {
        assert!(matches!(end, Event::Returned(..)), "{end:?}");
        assert_eq!(bench.printed.iter().filter(|line| line.starts_with("Counter one:")).count(), 16);
        assert_eq!(bench.printed.iter().filter(|line| line.starts_with("Counter two:")).count(), 6);
        assert_eq!(bench.printed.last().map(String::as_str), Some("Counter one: 15"));
        assert_eq!(bench.printed.iter().position(|line| line == "Hi after 1337 ms"), Some(19));
        assert_eq!(bench.now, 1600);
    });
}

#[test]
fn the_gui_example_goes_through_its_screens() {
    let acts = [
        (100, Act::Number("chosen", 2.0)),
        (200, Act::Text("input", "Ana")),
        (300, Act::Text("input", "center")),
        (400, Act::Number("chosen", 5.0)),
        (2500, Act::Pick("/ext/nfc/Office.nfc")),
        (2600, Act::Back),
        (2700, Act::Number("chosen", 0.0)),
        (5000, Act::Number("chosen", 6.0)),
        (5100, Act::Back),
        (5200, Act::Back),
    ];
    on_bench(&example("gui.js"), &acts, 10_000, |bench, end| {
        assert!(matches!(end, Event::Returned(..)), "{end:?} {:?}", bench.script.place(0));
        let shown: Vec<&str> = bench.shown.iter().map(String::as_str).collect();
        assert_eq!(
            shown,
            [
                "gui/submenu: Choose a demo",
                "gui/text_input: Enter your name",
                "gui/dialog: Hi Ana! :)",
                "gui/submenu: Choose a demo",
                "files in /ext",
                "gui/dialog: You selected:\n/ext/nfc/Office.nfc",
                "gui/submenu: Choose a demo",
                "gui/loading: ",
                "gui/submenu: Choose a demo",
                "gui/widget: 00:04",
                "gui/submenu: Choose a demo",
            ]
        );
    });
}

/// An app can be open for hours. What the modules hand to it, or make for nobody, does not pile up.
#[test]
fn a_loop_takes_no_more_memory_after_many_events() {
    for (view, act, is_heard) in [
        ("submenu", Act::Number("chosen", 1.0), true),
        ("submenu", Act::Number("chosen", 0.5), true),
        ("submenu", Act::Number("chosen", 0.5), false),
        ("text_input", Act::Text("input", "a name that a person typed"), true),
    ] {
        let subscribe = if is_heard {
            "loop.subscribe(view.chosen || view.input, function(_, item) { last = item; });"
        } else {
            ""
        };
        let source = format!(
            "let loop = require('event_loop'); let view = require('gui/{view}').make(); let last;
             {subscribe} require('gui').viewDispatcher.switchTo(view); loop.run('still ' + 'here');"
        );
        let room = |events| {
            on_bench(source.as_bytes(), &vec![(0, act.clone()); events], 10, |bench, end| {
                assert_eq!(end, Event::Idle, "{act:?} {events} times");
                assert!(bench.acts.is_empty());
                assert_eq!(bench.text(0).as_deref(), Ok("still here"));
                bench.script.collect();
                while bench.script.values().is_none() {
                    bench.keep_running();
                }
                bench.values().room()
            })
        };
        // The table ends at its last block in use, and how far that is depends on when the last collection was.
        assert!(room(10).abs_diff(room(100_000)) < 256, "{act:?}");
    }
}

/// The template of Momentum's SDK, in TypeScript, as its tools make a script of it: once as it is, and once minified. Then
/// the one that `oxi script new` begins with, as it is in TypeScript.
#[test]
fn an_app_made_with_the_sdk_ends_with_its_button_and_with_back() {
    let theirs = "gui/dialog: Check out index.ts and\nchange something :)";
    let ours = "gui/dialog: Change its file here,\nand start it again";
    for (name, source, shows) in [
        ("template.js", example("template.js"), theirs),
        ("template.min.js", example("template.min.js"), theirs),
        ("template.ts", include_bytes!("../../../tools/oxi/src/script/template.ts").to_vec(), ours),
    ] {
        for act in [Act::Text("input", "center"), Act::Back] {
            on_bench(&source, &[(100, act)], 1000, |bench, end| {
                assert!(matches!(end, Event::Returned(..)), "{name}: {end:?}");
                assert_eq!(bench.shown, [shows], "{name}");
                assert_eq!(bench.now, 100, "{name}");
            });
        }
    }
}

#[test]
fn the_serial_example_sends_back_what_it_hears() {
    let acts = [(10, Act::Receive(b"\x01")), (3000, Act::Receive(b"\xff\x20"))];
    on_bench(&example("uart_echo_8e1.js"), &acts, 5000, |bench, end| {
        assert!(matches!(end, Event::Idle), "{end:?}");
        assert_eq!((bench.speed, bench.parity), (230_400, Some(Parity::Even)));
        assert_eq!(bench.sent, b"\x01\xff\x20");
        assert_eq!(bench.printed, ["0x1", "0xff", "0x20"]);
    });
}

/// A function that the loop calls can catch its own errors. Then whoever is around the loop can. Then nobody does.
#[test]
fn an_error_in_a_callback_goes_to_whoever_is_nearest() {
    let ends = |inside: &str, around: &str, wanted: &[&str], end: Option<(Fault, &[u32])>| {
        let source = format!(
            "let loop = require('event_loop'); let serial = require('serial'); let count = 0;
             loop.subscribe(loop.timer('periodic', 100), function() {{ count++;
             {inside}
             }});
             {around}
             print('end');"
        );
        on_bench(source.as_bytes(), &[], 1000, |bench, event| {
            assert_eq!(bench.printed, wanted, "{source}: {event:?}");
            let Some((fault, lines)) = end else {
                return assert!(matches!(event, Event::Returned(..)), "{source}: {event:?}");
            };
            assert_eq!(event, Event::Failed(fault), "{source}");
            let places = (0..).map_while(|index| bench.script.place(index)).map(|place| place.line);
            assert_eq!(places.collect::<Vec<_>>(), lines, "{source}");
        });
    };
    ends(
        "try { if (count < 3) { throw 'no'; } loop.stop(); } catch (error) { print(error, count); }",
        "loop.run();",
        &["no 1", "no 2", "end"],
        None,
    );
    ends(
        "let failing = function() { throw new Error('no'); }; failing();",
        "for (let i = 0; i < 2; i++) { try { loop.run(); print('not here'); } catch (error) { print(error, count); } }",
        &["Error: no 1", "Error: no 2", "end"],
        None,
    );
    ends("serial.readBytes(1);", "try { loop.run(); } catch (error) { print(error.name); }", &["Error", "end"], None);
    ends("throw 'no';", "try { loop.run(); } finally { print('off'); }", &["off"], Some((Fault::Thrown, &[3, 5])));
    ends("serial.readBytes(1);", "loop.run();", &[], Some((NO_PORT, &[3, 5])));
}

#[test]
fn a_module_says_what_is_wrong_with_a_call() {
    let fails = |source: &str, wanted: Fault, about: &str| {
        on_bench(source.as_bytes(), &[], 100, |bench, end| {
            assert_eq!(end, Event::Failed(wanted), "{source}");
            assert_eq!(bench.script.place(0).map(|place| place.line), Some(2), "{source}");
            assert_eq!(String::from_utf8_lossy(bench.script.subject()), about, "{source}");
        });
    };
    let serial = |call: &str| format!("let serial = require('serial');\nserial.{call};");
    let number = |index| Fault::WrongArgument { index, wanted: Kind::Number, given: Kind::Text };
    fails(&serial("setup('usart', 'fast')"), number(1), "");
    fails(&serial("setup('usart')"), Fault::MissingArgument(1), "");
    fails(&serial("setup('usart', -5)"), Fault::BadArgument(1), "");
    fails(&serial("setup('usart', 9600, {parity: 'strange'})"), Fault::BadField, "parity");
    let given = Fault::WrongField { wanted: Kind::Text, given: Kind::Number };
    fails(&serial("setup('usart', 9600, {parity: 1})"), given, "parity");
    fails(&serial("readBytes(1)"), NO_PORT, "");
    fails(&serial("nothing()"), Fault::NotCallable, "nothing");
    fails("let list = [1, 2];\nlist.map(function(x) { return x.y; });", Fault::NotCallable, "map");
    fails("let text = 'a,b';\ntext.split(',');", Fault::NotCallable, "split");
    let view = "let make = require('gui/dialog').make;\nmake();";
    fails(view, Fault::WrongThis { wanted: Kind::Object, given: Kind::Undefined }, "");
}

#[test]
fn a_module_hears_when_nobody_has_its_object_any_more() {
    let source = "let dialog = require('gui/dialog'); let kept = dialog.make();
        for (let i = 0; i < 3; i++) { dialog.make(); } let waste = ''; while (waste.length < 9000) { waste += 'a lot'; }";
    on_bench(source.as_bytes(), &[], 100, |bench, _| {
        let mut gone = bench.shown.clone();
        gone.sort();
        assert_eq!(gone, ["view 1 is gone", "view 2 is gone", "view 3 is gone"]);
    });
}
