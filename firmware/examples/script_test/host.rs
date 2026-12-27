// SPDX-License-Identifier: GPL-3.0-only

//! A made-up device for scripts: `event_loop`, `gui` and what else `gui.js` asks for. Its time only passes when the script
//! has nothing to do.

use oxiflipper_script::{
    CallId, Class, ClassId, Classes, Code, Device, Event, Fault, Function, Kept, List, Member, Object, Part,
    ScriptDoor, Text, Value, Values,
};

const F: Member = Member::Function;

const fn class(name: &'static str, members: &'static [(&'static str, Member)]) -> Class {
    Class { name, members, is_owned: false }
}

pub static CLASSES: &[Class] = &[
    class("global", &[("print", F), ("load", F), ("require", F), ("doesSdkSupport", F)]),
    class("event_loop", &[("subscribe", F), ("run", F), ("stop", F), ("timer", F)]),
    class("contract", &[]),
    class("subscription", &[]),
    class("gui", &[]),
    class("dispatcher", &[("switchTo", F)]),
    class("factory", &[("make", F), ("makeWith", F)]),
    class("view", &[("set", F), ("setChildren", F)]),
    class("icon", &[("getBuiltin", F)]),
    class("file_picker", &[("pickFile", F)]),
    class("flipper", &[("getName", F)]),
    class("math", &[("floor", F)]),
];

/// It is always the same moment here, three hours before that in UTC.
pub static DEVICE: Device = Device { random: || 7, now: || Some(1_798_292_730_007), ahead: |_| -180 };

const EVENT_LOOP: ClassId = Classes::FIRST.plus(1);
const CONTRACT: ClassId = Classes::FIRST.plus(2);
const SUBSCRIPTION: ClassId = Classes::FIRST.plus(3);
const GUI_MODULE: ClassId = Classes::FIRST.plus(4);
const DISPATCHER: ClassId = Classes::FIRST.plus(5);
const FACTORY: ClassId = Classes::FIRST.plus(6);
const VIEW: ClassId = Classes::FIRST.plus(7);
const ICON: ClassId = Classes::FIRST.plus(8);
const FILE_PICKER: ClassId = Classes::FIRST.plus(9);
const FLIPPER: ClassId = Classes::FIRST.plus(10);
const MATH: ClassId = Classes::FIRST.plus(11);

/// What can be heard of each kind of view.
const VIEWS: &[(&str, Option<&str>)] = &[
    ("loading", None),
    ("empty_screen", None),
    ("submenu", Some("chosen")),
    ("text_input", Some("input")),
    ("byte_input", Some("input")),
    ("text_box", None),
    ("dialog", Some("input")),
    ("button_menu", Some("input")),
    ("button_panel", Some("input")),
    ("menu", Some("chosen")),
    ("number_input", Some("input")),
    ("popup", Some("timeout")),
    ("vi_list", Some("valueUpdate")),
    ("widget", Some("button")),
];

/// What is heard, by its number. The one of a view is that of the view.
const NAVIGATION: u32 = 100;
const TIMERS: u32 = 200;

/// What a person does: when, on which view, and what comes with it.
pub struct Act(u32, u32, Item);

enum Item {
    Nothing,
    Number(f64),
    Text(&'static str),
    Bytes(&'static [u8]),
    /// Two fields.
    Key(&'static str, &'static str),
    Index(f64),
}

// The views in the order in which gui.js makes them.
const LOADING: u8 = 0;
const EMPTY: u8 = 1;
const KEYBOARD: u8 = 2;
const DIALOG: u8 = 3;
const BYTES: u8 = 4;
const LONG_TEXT: u8 = 5;
const STOPWATCH: u8 = 6;
const BUTTONS: u8 = 7;
const PANEL: u8 = 8;
const MENU: u8 = 9;
const NUMBER: u8 = 10;
const POPUP: u8 = 11;
const LIST: u8 = 12;
const DEMOS: u8 = 13;

const fn act(time: u32, view: u8, item: Item) -> Act {
    Act(time, view as u32, item)
}

const fn back(time: u32) -> Act {
    Act(time, NAVIGATION, Item::Nothing)
}

const fn center(time: u32) -> Act {
    act(time, DIALOG, Item::Text("center"))
}

/// The way through its menu that `crates/script/tests/sessions/gui.session` goes too.
pub const GUI: &[Act] = &[
    act(100, DEMOS, Item::Number(0.0)),
    act(1200, DEMOS, Item::Number(1.0)),
    back(1300),
    act(1400, DEMOS, Item::Number(2.0)),
    act(1700, KEYBOARD, Item::Text("Ana")),
    act(1900, DIALOG, Item::Text("left")),
    center(2000),
    act(2100, DEMOS, Item::Number(3.0)),
    act(2300, BYTES, Item::Bytes(&[0x0A, 0x22, 0x33, 0xFC])),
    center(2400),
    act(2500, DEMOS, Item::Number(4.0)),
    back(2600),
    act(2700, DEMOS, Item::Number(5.0)),
    center(4300),
    act(4400, DEMOS, Item::Number(6.0)),
    act(7400, STOPWATCH, Item::Key("right", "press")),
    act(7450, STOPWATCH, Item::Key("right", "short")),
    act(7500, DEMOS, Item::Number(7.0)),
    act(7600, BUTTONS, Item::Index(1.0)),
    center(7700),
    act(7800, DEMOS, Item::Number(8.0)),
    act(7900, PANEL, Item::Index(0.0)),
    center(8000),
    act(8100, DEMOS, Item::Number(9.0)),
    act(8200, MENU, Item::Number(2.0)),
    center(8300),
    act(8400, DEMOS, Item::Number(10.0)),
    act(8500, NUMBER, Item::Number(137.0)),
    center(8600),
    act(8700, DEMOS, Item::Number(11.0)),
    act(10_700, POPUP, Item::Nothing),
    act(10_800, DEMOS, Item::Number(12.0)),
    act(10_900, LIST, Item::Index(1.0)),
    back(11_000),
    act(11_100, DEMOS, Item::Number(13.0)),
];

/// What is on the display after each of these.
pub const SCREENS: &[u8] = &[
    DEMOS, LOADING, DEMOS, EMPTY, DEMOS, KEYBOARD, DIALOG, DEMOS, BYTES, DIALOG, DEMOS, LONG_TEXT, DEMOS, DIALOG,
    DEMOS, STOPWATCH, DEMOS, BUTTONS, DIALOG, DEMOS, PANEL, DIALOG, DEMOS, MENU, DIALOG, DEMOS, NUMBER, DIALOG, DEMOS,
    POPUP, DEMOS, LIST, DEMOS,
];

/// Why a turn came back.
pub enum Stop {
    Paused,
    /// The script waits for this file.
    Load(&'static str, CallId),
    Needs(Part),
    NeedsCode(Code),
    Over,
    Failed,
}

struct Subscription {
    contract: u32,
    itself: Kept,
    callback: Kept,
    more: Kept,
}

#[derive(Clone, Copy)]
struct Timer {
    next: Option<u32>,
    every: Option<u32>,
}

pub struct Host {
    acts: &'static [Act],
    now: u32,
    views: u32,
    timers: [Timer; 8],
    timer_count: usize,
    subscriptions: [Option<Subscription>; 24],
    subscription_count: usize,
    dispatcher: Option<Kept>,
    /// The call that waits for the end of the loop, and whether that came.
    waiting: Option<CallId>,
    is_stopped: bool,
    /// The function that the loop called.
    running: Option<(usize, CallId)>,
    /// The file that runs because the script called this.
    loading: Option<(CallId, CallId)>,
    /// The first file came to its end. What it left to be done later comes after that.
    has_returned: bool,
    shown: [u8; 64],
    shown_count: usize,
    text: [u8; 64],
    text_length: usize,
}

impl Host {
    pub fn new(acts: &'static [Act]) -> Self {
        Self {
            acts,
            now: 0,
            views: 0,
            timers: [Timer { next: None, every: None }; _],
            timer_count: 0,
            subscriptions: [const { None }; _],
            subscription_count: 0,
            dispatcher: None,
            waiting: None,
            is_stopped: false,
            running: None,
            loading: None,
            has_returned: false,
            shown: [0; _],
            shown_count: 0,
            text: [0; _],
            text_length: 0,
        }
    }

    pub fn shown(&self) -> &[u8] {
        &self.shown[..self.shown_count]
    }

    /// What was printed last, or the last text that a view got.
    pub fn text(&self) -> &[u8] {
        &self.text[..self.text_length]
    }

    /// What this file comes to is the answer for that call.
    pub fn loads(&mut self, file: CallId, call: CallId) {
        self.loading = Some((file, call));
    }

    /// Lets the script run for so many steps, or do what it waits for.
    pub fn turn(&mut self, script: &mut dyn ScriptDoor, steps: u32) -> Stop {
        let result = match script.run(steps) {
            Event::Paused { .. } | Event::Dropped(..) | Event::Left(_) => Ok(()),
            Event::Call(call, class, item) => match self.called(script, call, class, item) {
                Ok(None) => Ok(()),
                Ok(Some(stop)) => return stop,
                Err(fault) => {
                    script.fail(call, fault);
                    Ok(())
                }
            },
            Event::Returned(call, value) => {
                if let Some((_, call)) = self.loading.take_if(|loading| loading.0 == call) {
                    script.answer(call, value);
                    Ok(())
                } else if let Some((index, _)) = self.running.take_if(|running| running.1 == call) {
                    self.called_back(script, index, value)
                } else {
                    self.has_returned = true;
                    Ok(())
                }
            }
            Event::Idle if self.has_returned => return Stop::Over,
            Event::Idle => self.next(script),
            Event::Needs(part) => return Stop::Needs(part),
            Event::NeedsCode(code) => return Stop::NeedsCode(code),
            Event::Failed(_) => return Stop::Failed,
        };
        if let Err(fault) = result {
            script.end(fault);
        }
        Stop::Paused
    }

    fn called(
        &mut self,
        script: &mut dyn ScriptDoor,
        call: CallId,
        class: ClassId,
        item: u8,
    ) -> Result<Option<Stop>, Fault> {
        make_room(script)?;
        let values = script.values().ok_or(Fault::Busy)?;
        let class = &CLASSES[Classes::FIRST.places_to(class).unwrap_or(0) as usize];
        let value = match (class.name, class.members[item as usize].0) {
            ("global", "load") => {
                let name: Text = values.argument(0)?;
                let (name, _) = crate::SCRIPTS
                    .iter()
                    .find(|(other, _)| other.as_bytes() == values.text(name))
                    .ok_or(Fault::Module(0))?;
                return Ok(Some(Stop::Load(name, call)));
            }
            ("event_loop", "run") => {
                script.park(call);
                self.waiting = Some(call);
                return Ok(None);
            }
            ("global", "print") => {
                self.text_length = 0;
                let mut index = 0;
                while let Some(value) = values.given(index) {
                    if index > 0 {
                        self.write(b" ");
                    }
                    values.show(value, &mut |bytes| self.write(bytes))?;
                    index += 1;
                }
                Value::UNDEFINED
            }
            ("global", "require") => self.require(values)?,
            ("event_loop", "subscribe") => self.subscribe(values)?,
            ("event_loop", "stop") => {
                self.is_stopped = true;
                Value::UNDEFINED
            }
            ("event_loop", "timer") => {
                let often: Text = values.argument(0)?;
                let time: u32 = values.argument(1)?;
                let every = (values.text(often) == b"periodic").then_some(time);
                let index = self.timer_count;
                *self.timers.get_mut(index).ok_or(Fault::TooLarge)? = Timer { next: Some(self.now + time), every };
                self.timer_count += 1;
                values.new_handle(CONTRACT, TIMERS + index as u32)?.into()
            }
            ("dispatcher", "switchTo") => {
                let view: Object = values.argument(0)?;
                let number = values.handle(view.into(), VIEW).ok_or(Fault::BadArgument(0))?;
                if let Some(place) = self.shown.get_mut(self.shown_count) {
                    *place = number as u8;
                    self.shown_count += 1;
                }
                let dispatcher = self.dispatcher.as_ref().and_then(|kept| values.read_as(values.kept(kept)));
                if let Some(dispatcher) = dispatcher {
                    values.set(dispatcher, "currentView", view.into())?;
                }
                Value::UNDEFINED
            }
            ("factory", _) => {
                let (_, contract) = VIEWS[values.this(FACTORY)? as usize];
                let number = self.views;
                self.views += 1;
                let view = values.new_handle(VIEW, number)?;
                if let Some(contract) = contract {
                    let heard = values.new_handle(CONTRACT, number)?;
                    values.set(view, contract, heard.into())?;
                }
                view.into()
            }
            ("view", "set") => {
                let field: Text = values.argument(0)?;
                if values.text(field) == b"text" {
                    let text: Text = values.argument(1)?;
                    self.text_length = 0;
                    self.write(values.text(text));
                }
                Value::UNDEFINED
            }
            ("icon", "getBuiltin") => values.new_handle(ICON, 0)?.into(),
            ("file_picker", "pickFile") => values.new_text(b"/ext/nfc/Office.nfc")?,
            ("flipper", "getName") => values.new_text(b"Oxi")?,
            ("math", "floor") => {
                let number: f64 = values.argument(0)?;
                values.new_number(number as i64 as f64)?
            }
            _ => Value::TRUE,
        };
        script.answer(call, value);
        Ok(None)
    }

    fn write(&mut self, bytes: &[u8]) {
        for (place, byte) in self.text[self.text_length..].iter_mut().zip(bytes) {
            *place = *byte;
            self.text_length += 1;
        }
    }

    fn require(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let name: Text = values.argument(0)?;
        Ok(match values.text(name) {
            b"event_loop" => EVENT_LOOP.into(),
            b"flipper" => FLIPPER.into(),
            b"math" => MATH.into(),
            b"gui/icon" => ICON.into(),
            b"gui/file_picker" => FILE_PICKER.into(),
            b"gui" => {
                let gui = values.new_handle(GUI_MODULE, 0)?;
                let dispatcher = values.new_handle(DISPATCHER, 0)?;
                let navigation = values.new_handle(CONTRACT, NAVIGATION)?;
                values.set(dispatcher, "navigation", navigation.into())?;
                values.set(dispatcher, "currentView", Value::NULL)?;
                values.set(gui, "viewDispatcher", dispatcher.into())?;
                self.dispatcher = Some(values.keep(dispatcher.into())?);
                gui.into()
            }
            name => {
                let kind = name
                    .strip_prefix(b"gui/")
                    .and_then(|name| VIEWS.iter().position(|view| view.0.as_bytes() == name))
                    .ok_or(Fault::Module(1))?;
                values.new_handle(FACTORY, kind as u32)?.into()
            }
        })
    }

    fn subscribe(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let contract: Object = values.argument(0)?;
        let contract = values.handle(contract.into(), CONTRACT).ok_or(Fault::BadArgument(0))?;
        let callback: Function = values.argument(1)?;
        let more = values.new_list()?;
        let mut index = 2;
        while let Some(value) = values.given(index) {
            values.append(more, value)?;
            index += 1;
        }
        let place = self.subscriptions.get_mut(self.subscription_count).ok_or(Fault::TooLarge)?;
        let itself = values.new_handle(SUBSCRIPTION, self.subscription_count as u32)?;
        *place = Some(Subscription {
            contract,
            itself: values.keep(itself.into())?,
            callback: values.keep(callback.into())?,
            more: values.keep(more.into())?,
        });
        self.subscription_count += 1;
        Ok(itself.into())
    }

    /// Nothing runs: lets the next thing happen, which is a timer or what the person does.
    fn next(&mut self, script: &mut dyn ScriptDoor) -> Result<(), Fault> {
        if self.is_stopped {
            self.is_stopped = false;
            if let Some(call) = self.waiting.take() {
                script.answer(call, Value::UNDEFINED);
            }
            return Ok(());
        }
        make_room(script)?;
        let values = script.values().ok_or(Fault::Busy)?;
        let timers = self.timers.iter().enumerate();
        let timer = timers.filter_map(|(index, timer)| timer.next.map(|next| (next, index))).min();
        let act = self.acts.first().filter(|act| timer.is_none_or(|timer| act.0 <= timer.0));
        let (heard, item) = match (act, timer) {
            (Some(Act(time, contract, item)), _) => {
                self.acts = &self.acts[1..];
                self.now = *time;
                (*contract, item.value(values)?)
            }
            (None, Some((time, index))) => {
                self.now = time;
                let timer = &mut self.timers[index];
                timer.next = timer.every.map(|every| time + every);
                (TIMERS + index as u32, Value::UNDEFINED)
            }
            // Nothing will ever happen.
            (None, None) => return Err(Fault::Busy),
        };
        let mut subscriptions = self.subscriptions.iter().enumerate();
        let found = subscriptions.find_map(|(index, subscription)| {
            subscription.as_ref().filter(|subscription| subscription.contract == heard).map(|found| (index, found))
        });
        let Some((index, subscription)) = found else { return Ok(()) };
        let mut arguments = [Value::UNDEFINED; 8];
        arguments[0] = values.kept(&subscription.itself);
        arguments[1] = item;
        let mut count = 2;
        if let Some(more) = values.read_as::<List>(values.kept(&subscription.more)) {
            for (place, index) in arguments[2..].iter_mut().zip(0..values.length(more)) {
                *place = values.element(more, index);
                count += 1;
            }
        }
        if let Some(callback) = values.read_as::<Function>(values.kept(&subscription.callback)) {
            let call = script.call(callback, Value::UNDEFINED, &arguments[..count])?;
            self.running = Some((index, call));
        }
        Ok(())
    }

    /// A list that the function gave back is what it gets the next time.
    fn called_back(&mut self, script: &mut dyn ScriptDoor, index: usize, value: Value) -> Result<(), Fault> {
        make_room(script)?;
        let values = script.values().ok_or(Fault::Busy)?;
        if values.read_as::<List>(value).is_some()
            && let Some(subscription) = &mut self.subscriptions[index]
        {
            let more = values.keep(value)?;
            values.release(core::mem::replace(&mut subscription.more, more));
        }
        Ok(())
    }
}

impl Item {
    fn value(&self, values: &mut dyn Values) -> Result<Value, Fault> {
        Ok(match self {
            Self::Nothing => Value::UNDEFINED,
            Self::Number(number) => values.new_number(*number)?,
            Self::Text(text) => values.new_text(text.as_bytes())?,
            Self::Bytes(bytes) => values.new_buffer(bytes)?,
            Self::Key(key, kind) => {
                let object = values.new_object()?;
                for (name, text) in [("key", key), ("type", kind)] {
                    let text = values.new_text(text.as_bytes())?;
                    values.set(object, name, text)?;
                }
                object.into()
            }
            Self::Index(index) => {
                let object = values.new_object()?;
                let index = values.new_number(*index)?;
                values.set(object, "index", index)?;
                object.into()
            }
        })
    }
}

/// What this makes at most for one call.
fn make_room(script: &mut dyn ScriptDoor) -> Result<(), Fault> {
    while !script.room_for(256, 12)? {
        if let Event::Failed(fault) = script.run(50) {
            return Err(fault);
        }
    }
    Ok(())
}
