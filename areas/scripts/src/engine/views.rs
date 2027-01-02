// SPDX-License-Identifier: GPL-3.0-only

//! Makes the screens of a script, and puts on them what it gives.
//!
//! It is code of its own beside what [shows](super::gui) them, because only one of the two is needed at a time.

use oxiflipper_script::{Argument, Bytes, ClassId, Fault, Kind, List, Object, Text, Value, Values};

use super::Ports;
use super::acts::Acted;
use super::devices::{Called, Device, Job, ROOM, Which};
use super::gui::{Screens, View};
use super::kinds::{Element, Is, Sort, Things, has_word, property};
use super::life::{Reply, Source, refuse, room};
use super::pictures::PICTURE;
use super::question;
use super::things::things;
use crate::work::{BYTES, Refusal};

#[derive(Clone, Copy)]
enum Call {
    Make,
    MakeWith,
    Set,
    AddChild,
    ResetChildren,
    SetChildren,
}

things! {
    Call, Which::Views.first();
    /// A module that makes screens. Its number is their [`Sort`].
    Factory { "make": Call::Make, "makeWith": Call::MakeWith, }
    View true {
        "set": Call::Set,
        "addChild": Call::AddChild,
        "resetChildren": Call::ResetChildren,
        "setChildren": Call::SetChildren,
    }
}

/// The class of a screen, for who listens to one.
pub const VIEW: ClassId = Thing::View.id();

/// What a script made with [`Screens`], for who fills them.
#[derive(Default)]
pub struct Filled(pub Acted);

/// The value as it stays with a screen, if it is what it has to be.
fn checked(values: &mut dyn Values, name: &str, is: Is, value: Value) -> Result<Value, Fault> {
    let (given, wanted) = (values.kind(value), is.kind());
    let is_kind = match is {
        Is::Picture => values.handle(value, PICTURE).is_some(),
        Is::Data => Bytes::fits(given),
        _ => given == wanted,
    };
    let word = values.read_as::<Text>(value).map_or(b"".as_slice(), |text| values.text(text));
    let why = if !is_kind {
        Refusal::WrongProperty(wanted)
    } else if is.words().is_some_and(|words| !has_word(words, word)) {
        match is {
            Is::Font => Refusal::WrongFont,
            Is::Focus => Refusal::UnknownWord,
            _ => Refusal::BadProperty,
        }
    } else if is == Is::Length && !values.read_as::<u32>(value).is_some_and(|most| (1..=BYTES as u32).contains(&most)) {
        Refusal::BadProperty
    } else if let Some(bytes) = values.read_as::<Bytes>(value).filter(|_| is == Is::Data) {
        // The script can change its own. One byte more than there is room for says that there are too many.
        let mut copy = [0; BYTES + 1];
        let count = values.bytes(bytes).len().min(copy.len());
        copy[..count].copy_from_slice(&values.bytes(bytes)[..count]);
        return values.new_buffer(&copy[..count]);
    } else {
        return Ok(value);
    };
    Err(refuse(values, why, name))
}

/// A copy of a thing with what a screen reads of it, as the script can change its own afterwards.
fn copied(values: &mut dyn Values, things: &Things, child: Value) -> Result<Value, Fault> {
    let child: Object = values.read_as(child).ok_or(Fault::BadArgument(0))?;
    let copy = values.new_list()?;
    let element = element(values, things, child)?;
    for (place, (name, is)) in things.names.all().enumerate() {
        let value = match values.field::<Option<Value>>(child, name)? {
            Some(value) => checked(values, name, is, value)?,
            None if element.needs(place) => return Err(refuse(values, Refusal::MissingProperty, name)),
            None => Value::UNDEFINED,
        };
        values.append(copy, value)?;
    }
    Ok(copy.into())
}

/// What kind of thing it is.
fn element(values: &mut dyn Values, things: &Things, child: Object) -> Result<&'static Element, Fault> {
    if let [only] = things.elements {
        return Ok(only);
    }
    let name = things.names.all().next().map_or("", |first| first.0);
    let Some(what) = values.field::<Option<Text>>(child, name)? else {
        return Err(refuse(values, Refusal::MissingProperty, name));
    };
    if let Some(element) = things.elements.iter().find(|one| one.is(values.text(what))) {
        return Ok(element);
    }
    values.blame_text(what);
    Err(Refusal::WrongElement.fault())
}

impl Screens {
    /// A new one with nothing on it, and what the script has of it.
    fn make(&mut self, values: &mut dyn Values) -> Result<(u8, Object), Fault> {
        let sort = Sort::numbered(values.this(Thing::Factory.id())?).ok_or(Fault::NotCallable)?;
        let fields = values.new_list()?;
        for _ in sort.properties() {
            values.append(fields, Value::UNDEFINED)?;
        }
        let things = values.new_list()?;
        let (fields, children) = (values.keep(fields.into())?, values.keep(things.into())?);
        let number = self.made;
        let (at, place) = room(&mut self.views)?;
        *place = Some(View { sort, number, fields, children, at: 0 });
        self.made += 1;
        let view = values.new_handle(VIEW, at.into())?;
        if let Some(name) = sort.hears() {
            let source = Source::view(at).give(values)?;
            values.set(view, name, source)?;
        }
        Ok((at, view))
    }

    /// Gives a property another value.
    fn set(&mut self, values: &mut dyn Values, at: u8, name: Text, value: Value) -> Result<(), Fault> {
        let sort = self.view(at)?.sort;
        let found = sort.properties().enumerate().find(|one| one.1.0.as_bytes() == values.text(name));
        let Some((place, (name, is))) = found else {
            values.blame_text(name);
            return Err(Refusal::NoProperty.fault());
        };
        let value = checked(values, name, is, value)?;
        if sort == Sort::Text {
            let starts = self.field(values, at, property!(Text.defaultText));
            question::check(values, name, value, starts.unwrap_or(Value::UNDEFINED))?;
        }
        self.put(values, at, place, value);
        Ok(())
    }

    /// Whether the bytes that a screen begins with fit in it. The length may come after them, so this is asked once all
    /// that was given is there.
    fn has_room(&self, values: &mut dyn Values, at: u8) -> Result<(), Fault> {
        let (most, data) = self.data(values, at);
        if self.view(at)?.sort == Sort::Bytes && data.len() > most {
            return Err(refuse(values, Refusal::BadProperty, "defaultData"));
        }
        Ok(())
    }

    /// Takes all the things of a screen away.
    fn empty(&mut self, values: &mut dyn Values, at: u8) -> Result<(), Fault> {
        if self.view(at)?.sort.traits().things.is_none() {
            return Err(Refusal::NoRows.fault());
        }
        let things = values.new_list()?;
        let things = values.keep(things.into())?;
        if let Some(view) = self.view_mut(at) {
            values.release(core::mem::replace(&mut view.children, things));
        }
        self.has_changed(at);
        Ok(())
    }

    /// Puts the next of these on a screen. Says whether there was one: a script can give more than there is time for in one
    /// go.
    fn adds_next(
        &mut self,
        values: &mut dyn Values,
        at: u8,
        children: Option<List>,
        done: usize,
    ) -> Result<Reply, Fault> {
        let Some(children) = children.filter(|children| done < values.length(*children)) else {
            return Ok(Value::UNDEFINED.into());
        };
        let child = values.element(children, done);
        self.add(values, at, child)?;
        Ok(Reply::More)
    }

    /// Puts one more thing on a screen.
    fn add(&mut self, values: &mut dyn Values, at: u8, child: Value) -> Result<(), Fault> {
        let things = self.view(at)?.sort.traits().things.ok_or(Refusal::NoRows.fault())?;
        let child = if things.elements.is_empty() {
            values.read_as::<Text>(child).ok_or(Fault::BadArgument(0))?.into()
        } else {
            copied(values, things, child)?
        };
        if let Some(children) = self.children(values, at) {
            values.append(children, child)?;
        }
        self.has_changed(at);
        Ok(())
    }
}

impl Device for Filled {
    fn module(&mut self, name: &str, values: &mut dyn Values) -> Result<Value, Fault> {
        let sort = Sort::named(name).ok_or(Refusal::NoModule.fault())?;
        Ok(values.new_handle(Thing::Factory.id(), sort as u32)?.into())
    }

    fn room(&self, values: &dyn Values, called: &Called<'_>) -> (usize, usize) {
        let this = || values.this(VIEW).ok().map(|view| view as u8);
        let all = |at| values.given(at).and_then(|all| Some(values.element(values.read_as(all)?, called.done)));
        let (view, given) = match called.does(find) {
            Ok(Call::AddChild) => (this(), values.given(0)),
            Ok(Call::ResetChildren) => (this(), None),
            Ok(Call::SetChildren) => (this(), all(0)),
            Ok(Call::MakeWith) => (self.made_last.filter(|_| called.done > 0).map(|made| made.0), all(1)),
            _ => return ROOM,
        };
        let children = view.map_or(0, |at| self.count(values, at));
        let names = if given.is_some_and(|given| values.kind(given) == Kind::Object) { 17 } else { 1 };
        (512 + 48 * names + 8 * children, 16 + names)
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        _: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let (call, screens): (_, &mut Screens) = (called.does(find)?, self);
        if matches!(call, Call::Make | Call::MakeWith) {
            let made = match screens.made_last.filter(|_| called.done > 0) {
                Some(made) => made,
                None => screens.make(values)?,
            };
            screens.made_last = Some(made);
            if matches!(call, Call::MakeWith) {
                let given: Option<Object> = values.argument(0)?;
                if let Some(given) = given.filter(|_| called.done == 0) {
                    let mut fields = values.fields(given);
                    while let Some((name, value)) = values.next_field(&mut fields)? {
                        screens.set(values, made.0, name, value)?;
                    }
                    screens.has_room(values, made.0)?;
                }
                let children = values.argument(1)?;
                if matches!(screens.adds_next(values, made.0, children, called.done)?, Reply::More) {
                    return Ok(Reply::More);
                }
            }
            screens.made_last = None;
            return Ok(made.1.into());
        }
        let view = values.this(VIEW)? as u8;
        match call {
            Call::Set => {
                let (name, value) = (values.argument(0)?, values.argument(1)?);
                screens.set(values, view, name, value)?;
                screens.has_room(values, view)?;
            }
            Call::AddChild => {
                let child = values.argument(0)?;
                screens.add(values, view, child)?;
            }
            Call::SetChildren => {
                let children = values.argument(0)?;
                if called.done == 0 {
                    screens.empty(values, view)?;
                }
                return screens.adds_next(values, view, Some(children), called.done);
            }
            _ => screens.empty(values, view)?,
        }
        Ok(Value::UNDEFINED.into())
    }
}
