// SPDX-License-Identifier: GPL-3.0-only

//! The screens that a script makes. What is on them stays in the memory of the script, as copies that it cannot reach, and
//! is read from there each time that the display needs it.
//!
//! A copy is a list with one place for each name of [`Traits`](super::host::Traits), and not an object. So to draw a screen
//! takes no memory of the script, and it can be done whatever the script is doing. The values of a row are not copied: when
//! the script changes its list of them, the row has the new ones.

use oxiflipper_design::{Drawing, Icon, Key, Text as Written};
use oxiflipper_script::{Argument, Bytes, Fault, Kept, Kind, List, Object, OneOf, Text, Value, Values};

use super::host::{Call, Is, PICTURES, Side as Order, Sort, Thing};
use super::life::{Asked, How, Life, Reply, Source, What, refuse, room};
use super::question;
use super::texts::cut;
use crate::work::{Act, BYTES, ListOf, ListRow, Press, Refusal, Screen, Shows, Side, Small};

pub struct Gui {
    views: [Option<View>; 32],
    /// How many there were.
    made: u32,
    /// The pictures that came from the card.
    pictures: [Option<Kept>; 16],
    dispatcher: Option<Kept>,
    /// The one on the display, which stays for as long as it is there.
    current: Option<(u8, Kept)>,
    /// The page with what the script printed is over it.
    is_behind: bool,
    /// It goes up each time that something on the display is another thing.
    pub changes: u32,
    /// When the popup on the display goes away.
    pub due: Option<u64>,
    /// The key that is down was held.
    is_held: bool,
}

pub struct View {
    pub sort: Sort,
    number: u32,
    fields: Kept,
    children: Kept,
    /// The button that is selected, or the first line in sight of a text that is longer than its place.
    pub at: usize,
}

/// A picture that a script has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Image {
    /// Its place in [`PICTURES`].
    Ours(usize),
    Loaded(usize),
}

impl Image {
    const LOADED: u32 = 0x1000;

    fn number(self) -> u32 {
        match self {
            Self::Ours(at) => at as u32,
            Self::Loaded(at) => Self::LOADED | at as u32,
        }
    }

    const fn of(number: u32) -> Self {
        match number & Self::LOADED {
            0 => Self::Ours(number as usize),
            _ => Self::Loaded((number & !Self::LOADED) as usize),
        }
    }
}

/// How a `.fxbm` begins: how many bytes follow this number, and how wide and tall it is.
pub const HEAD: usize = 12;

/// The most properties that a screen has.
const PROPERTIES: usize = 6;

/// A list with these values.
fn list_of(values: &mut dyn Values, all: impl IntoIterator<Item = Value>) -> Result<List, Fault> {
    let list = values.new_list()?;
    for value in all {
        values.append(list, value)?;
    }
    Ok(list)
}

/// The same list again, with another value at this place.
fn list_with(values: &mut dyn Values, old: List, at: usize, value: Value) -> Result<List, Fault> {
    let new = values.new_list()?;
    for place in 0..values.length(old) {
        values.append(new, if place == at { value } else { values.element(old, place) })?;
    }
    Ok(new)
}

/// A place in a list as this type, if there is one.
fn read<T: Argument>(values: &dyn Values, list: List, at: usize) -> Option<T> {
    values.read_as::<Option<T>>(values.element(list, at))?
}

/// One thing on a screen, as it was copied.
#[derive(Clone, Copy)]
pub struct Child {
    names: &'static [&'static str],
    values: List,
}

impl Child {
    pub fn of<T: Argument>(self, values: &dyn Values, name: &str) -> Option<T> {
        read(values, self.values, self.names.iter().position(|one| *one == name)?)
    }
}

impl Gui {
    pub const fn new() -> Self {
        Self {
            views: [const { None }; 32],
            made: 0,
            pictures: [const { None }; 16],
            dispatcher: None,
            current: None,
            is_behind: false,
            changes: 0,
            due: None,
            is_held: false,
        }
    }

    pub fn current(&self) -> Option<u8> {
        self.current.as_ref().map(|current| current.0)
    }

    /// The one that the person sees, which is none while it is the page with what was printed.
    pub fn seen(&self) -> Option<(u8, &View)> {
        let at = self.current().filter(|_| !self.is_behind)?;
        Some((at, self.views[usize::from(at)].as_ref()?))
    }

    fn view_mut(&mut self, at: u8) -> Option<&mut View> {
        self.views[usize::from(at)].as_mut()
    }

    /// Whether the popup on the display has to go away. It says so once.
    pub fn is_due(&mut self, time: u64) -> bool {
        self.due.take_if(|due| *due <= time).is_some()
    }

    const fn changed(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }

    /// The bytes and the values that a call may make, for those that make many.
    pub fn room_for(&self, values: &dyn Values, call: Call, asked: &Asked) -> Option<(usize, usize)> {
        let children = match call {
            Call::AddChild | Call::ResetChildren | Call::SetChildren => {
                self.count(values, values.this(Thing::View.id()).ok()? as u8)
            }
            Call::MakeWith => asked.view.map_or(0, |(at, _)| self.count(values, at)),
            _ => return None,
        };
        let given = match call {
            Call::AddChild => values.given(0),
            Call::SetChildren | Call::MakeWith => {
                let all = values.given(usize::from(matches!(call, Call::MakeWith))).and_then(|all| values.read_as(all));
                all.map(|all: List| values.element(all, asked.done))
            }
            _ => None,
        };
        let names = if given.is_some_and(|given| values.kind(given) == Kind::Object) { 17 } else { 1 };
        Some((512 + 48 * names + 8 * children, 16 + names))
    }

    pub fn call(&mut self, values: &mut dyn Values, call: Call, asked: &mut Asked, time: u64) -> Result<Reply, Fault> {
        let this = |values: &dyn Values| values.this(Thing::View.id()).map(|view| view as u8);
        match call {
            Call::Make => return Ok(self.make(values, None)?.1.into()),
            Call::MakeWith => {
                let (at, view) = match asked.view {
                    Some(made) => made,
                    None => {
                        let given = values.argument(0)?;
                        let made = self.make(values, given)?;
                        *asked.view.insert(made)
                    }
                };
                let children: Option<List> = values.argument(1)?;
                if self.adds_next(values, at, children, &mut asked.done)? {
                    return Ok(Reply::More);
                }
                return Ok(view.into());
            }
            Call::Set => {
                let (view, name): (_, Text) = (this(values)?, values.argument(0)?);
                let name: Written<32> = cut(values.text(name));
                let value = values.argument(1)?;
                self.set(values, view, name.as_str(), value)?;
                self.has_room(values, view)?;
            }
            Call::AddChild => {
                let (view, child) = (this(values)?, values.argument(0)?);
                self.add(values, view, child)?;
            }
            Call::ResetChildren => {
                let view = this(values)?;
                self.empty(values, view)?;
            }
            Call::SetChildren => {
                let (view, children) = (this(values)?, values.argument::<List>(0)?);
                if asked.done == 0 {
                    self.empty(values, view)?;
                }
                if self.adds_next(values, view, Some(children), &mut asked.done)? {
                    return Ok(Reply::More);
                }
            }
            Call::SwitchTo => {
                let view: Object = values.argument(0)?;
                self.switch(values, view.into(), time)?;
            }
            Call::SendTo => {
                let order: OneOf<Order> = values.argument(0)?;
                self.is_behind = order.0 == Order::Back;
                self.changed();
            }
            Call::GetBuiltin => {
                let name: Text = values.argument(0)?;
                let name: Written<48> = cut(values.text(name));
                let Some(at) = PICTURES.iter().position(|one| one.0 == name.as_str()) else {
                    return Err(refuse(values, Refusal::NoPicture, name.as_str()));
                };
                return Ok(values.new_handle(Thing::Picture.id(), Image::Ours(at).number())?.into());
            }
            // The others are not of a screen.
            _ => {}
        }
        Ok(Value::UNDEFINED.into())
    }

    /// The module that shows the screens.
    pub fn dispatcher(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let gui = values.new_handle(Thing::Gui.id(), 0)?;
        let dispatcher = values.new_handle(Thing::Dispatcher.id(), 0)?;
        for (name, source) in [("navigation", Source::Before), ("custom", Source::Custom)] {
            let source = source.give(values)?;
            values.set(dispatcher, name, source)?;
        }
        values.set(gui, "viewDispatcher", dispatcher.into())?;
        self.dispatcher = Some(values.keep(dispatcher.into())?);
        Ok(gui.into())
    }

    fn make(&mut self, values: &mut dyn Values, given: Option<Object>) -> Result<(u8, Object), Fault> {
        let sort = values.this(Thing::Factory.id())? as usize;
        let sort = *Sort::ALL.get(sort).ok_or(Fault::NotCallable)?;
        let mut own = [Value::UNDEFINED; PROPERTIES];
        if let Some(given) = given {
            let mut fields = values.fields(given);
            while let Some((name, value)) = values.next_field(&mut fields)? {
                let name: Written<32> = cut(values.text(name));
                let (at, value) = checked(values, sort, name.as_str(), value)?;
                if sort == Sort::Text {
                    question::check(values, name.as_str(), value, own[place_of(sort, "defaultText")])?;
                }
                own[at] = value;
            }
        }
        let (own, things) = (list_of(values, own)?, values.new_list()?);
        let (own, things) = (values.keep(own.into())?, values.keep(things.into())?);
        let number = self.made;
        let (at, place) = room(&mut self.views)?;
        *place = Some(View { sort, number, fields: own, children: things, at: 0 });
        self.made += 1;
        let view = values.new_handle(Thing::View.id(), at.into())?;
        if let Some(name) = sort.traits().hears {
            let source = Source::View(at).give(values)?;
            values.set(view, name, source)?;
        }
        self.has_room(values, at)?;
        Ok((at, view))
    }

    fn view(&self, at: u8) -> Result<&View, Fault> {
        self.views[usize::from(at)].as_ref().ok_or(Refusal::NotAScreen.fault())
    }

    fn children(&self, values: &dyn Values, at: u8) -> Option<List> {
        values.read_as(values.kept(&self.views[usize::from(at)].as_ref()?.children))
    }

    /// Gives a property another value.
    fn set(&mut self, values: &mut dyn Values, at: u8, name: &str, value: Value) -> Result<(), Fault> {
        let sort = self.view(at)?.sort;
        let (place, value) = checked(values, sort, name, value)?;
        if sort == Sort::Text {
            let starts = self.field(values, at, "defaultText").unwrap_or(Value::UNDEFINED);
            question::check(values, name, value, starts)?;
        }
        if let Some(view) = self.view_mut(at)
            && let Some(old) = values.read_as(values.kept(&view.fields))
        {
            let new = list_with(values, old, place, value)?;
            let new = values.keep(new.into())?;
            values.release(core::mem::replace(&mut view.fields, new));
        }
        self.has_changed(at);
        Ok(())
    }

    /// Whether the bytes that a screen begins with fit in it. The length may come after them, so this is asked once all
    /// that was given is there.
    fn has_room(&self, values: &mut dyn Values, at: u8) -> Result<(), Fault> {
        if self.view(at)?.sort == Sort::Bytes && self.data(values, at).is_none() {
            return Err(refuse(values, Refusal::BadProperty, "defaultData"));
        }
        Ok(())
    }

    /// Something on this one is another thing.
    fn has_changed(&mut self, at: u8) {
        if self.current() == Some(at) {
            self.changed();
        }
    }

    /// The bytes that a screen begins with, or nothing when there are more of them than it asks for.
    fn data(&self, values: &dyn Values, at: u8) -> Option<([u8; BYTES], u8)> {
        let count = self.number(values, at, "length").map_or(4, |length| length as usize).clamp(1, BYTES);
        let mut all = [0; BYTES];
        if let Some(data) = self.field::<Bytes>(values, at, "defaultData") {
            let data = values.bytes(data);
            all[..count].get_mut(..data.len())?.copy_from_slice(data);
        }
        Some((all, count as u8))
    }

    /// Takes all the things of a screen away.
    fn empty(&mut self, values: &mut dyn Values, at: u8) -> Result<(), Fault> {
        if self.view(at)?.sort.traits().children.is_none() {
            return Err(Refusal::NoRows.fault());
        }
        let new = values.new_list()?;
        let new = values.keep(new.into())?;
        if let Some(view) = self.view_mut(at) {
            values.release(core::mem::replace(&mut view.children, new));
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
        done: &mut usize,
    ) -> Result<bool, Fault> {
        let Some(children) = children.filter(|children| *done < values.length(*children)) else { return Ok(false) };
        let child = values.element(children, *done);
        self.add(values, at, child)?;
        *done += 1;
        Ok(true)
    }

    /// Puts one more thing on a screen.
    fn add(&mut self, values: &mut dyn Values, at: u8, child: Value) -> Result<(), Fault> {
        let sort = self.view(at)?.sort;
        let child = match sort.traits().children {
            None => return Err(Refusal::NoRows.fault()),
            Some([]) => values.read_as::<Text>(child).ok_or(Fault::BadArgument(0))?.into(),
            Some(names) => copied(values, sort, names, child)?,
        };
        if let Some(children) = self.children(values, at) {
            values.append(children, child)?;
        }
        self.has_changed(at);
        Ok(())
    }

    fn switch(&mut self, values: &mut dyn Values, view: Value, time: u64) -> Result<(), Fault> {
        let at = values.handle(view, Thing::View.id()).ok_or(Refusal::NotAScreen.fault())? as u8;
        let kept = values.keep(view)?;
        if let Some((_, old)) = self.current.replace((at, kept)) {
            values.release(old);
        }
        let dispatcher = self.dispatcher.as_ref().and_then(|kept| values.read_as(values.kept(kept)));
        if let Some(dispatcher) = dispatcher {
            values.set(dispatcher, "currentView", view)?;
        }
        let is_popup = self.view(at)?.sort == Sort::Popup;
        let timeout = if is_popup { self.number(values, at, "timeout").filter(|time| *time > 0.0) } else { None };
        self.due = timeout.map(|timeout| time + timeout as u64);
        self.is_held = false;
        self.changed();
        Ok(())
    }

    pub fn view_gone(&mut self, values: &mut dyn Values, number: u32) {
        if let Some(view) = self.views.get_mut(number as usize).and_then(Option::take) {
            values.release(view.fields);
            values.release(view.children);
        }
    }

    pub fn picture_gone(&mut self, values: &mut dyn Values, number: u32) {
        if let Image::Loaded(at) = Image::of(number)
            && let Some(picture) = self.pictures.get_mut(at).and_then(Option::take)
        {
            values.release(picture);
        }
    }

    /// Makes a picture of what its file has.
    pub fn loaded(&mut self, values: &mut dyn Values, file: &[u8]) -> Result<Value, Fault> {
        let number = |at: usize| file.get(at..at + 4)?.try_into().ok().map(|bytes| u32::from_le_bytes(bytes) as usize);
        let sizes = number(0).zip(number(4)).zip(number(8));
        let bits = file.get(HEAD..).unwrap_or_default();
        let sizes = sizes.filter(|((length, width), height)| {
            let is_seen = (1..=128).contains(width) && (1..=128).contains(height);
            is_seen && *length >= 8 + width.div_ceil(8) * height && bits.len() >= width.div_ceil(8) * height
        });
        let Some(((_, width), height)) = sizes else { return Err(Refusal::BadPicture.fault()) };
        // What stays is one byte for each of its sizes, and its dots.
        let mut head = [0; 2 + 16 * 128];
        let count = width.div_ceil(8) * height;
        (head[0], head[1]) = (width as u8, height as u8);
        head[2..2 + count].copy_from_slice(&bits[..count]);
        let (at, place) = room(&mut self.pictures)?;
        let picture = values.new_buffer(&head[..2 + count])?;
        *place = Some(values.keep(picture)?);
        values.new_handle(Thing::Picture.id(), Image::Loaded(at.into()).number()).map(Value::from)
    }

    // What the display needs.

    fn field<T: Argument>(&self, values: &dyn Values, at: u8, name: &str) -> Option<T> {
        let view = self.views[usize::from(at)].as_ref()?;
        let place = view.sort.traits().properties.iter().position(|one| one.0 == name)?;
        read(values, values.read_as(values.kept(&view.fields))?, place)
    }

    fn number(&self, values: &dyn Values, at: u8, name: &str) -> Option<f64> {
        self.field(values, at, name)
    }

    fn written<const MOST: usize>(&self, values: &dyn Values, at: u8, name: &str) -> Written<MOST> {
        self.field::<Text>(values, at, name).map_or_else(Written::default, |text| cut(values.text(text)))
    }

    /// How many things there are on a screen.
    pub fn count(&self, values: &dyn Values, at: u8) -> usize {
        self.children(values, at).map_or(0, |children| values.length(children))
    }

    pub fn child(&self, values: &dyn Values, at: u8, row: usize) -> Option<Child> {
        let names = self.view(at).ok()?.sort.traits().children?;
        Some(Child { names, values: values.read_as(values.element(self.children(values, at)?, row))? })
    }

    /// The long text of a screen.
    pub fn text<'v>(&self, values: &'v dyn Values, at: u8) -> &'v [u8] {
        self.field::<Text>(values, at, "text").map_or(b"", |text| values.text(text))
    }

    /// The screen that is on the display, as the area has to show it.
    pub fn shows(&self, values: &dyn Values) -> Shows {
        let Some((at, view)) = self.seen() else { return crate::printed() };
        let rows = |of| Screen::List(of, self.count(values, at) as u32);
        let what = match view.sort {
            Sort::Loading => Screen::Wait,
            Sort::Empty => Screen::Empty,
            Sort::Submenu => rows(ListOf::Rows),
            Sort::Menu => rows(ListOf::Menu),
            Sort::Buttons => rows(ListOf::Buttons),
            Sort::Values => rows(ListOf::Values),
            Sort::Popup => Screen::Message,
            Sort::Widget => Screen::Drawing,
            Sort::Panel => Screen::Panel,
            Sort::Question => Screen::Question(["left", "center", "right"].map(|name| self.written(values, at, name))),
            Sort::Page => {
                let is = |name, wanted: &[u8]| {
                    self.field::<Text>(values, at, name).is_some_and(|text| values.text(text) == wanted)
                };
                Screen::Page { is_even: is("font", b"hex"), at_end: is("focus", b"end") }
            }
            Sort::Text => {
                let lengths = ["minLength", "maxLength"].map(|name| self.number(values, at, name));
                let is = |name| self.field(values, at, name).unwrap_or(false);
                let starts = self.written(values, at, "defaultText");
                question::screen(starts, lengths, is("defaultTextClear"), is("illegalSymbols"))
            }
            Sort::Bytes => {
                let (starts, count) = self.data(values, at).unwrap_or(([0; BYTES], 1));
                Screen::Bytes { starts, count }
            }
            Sort::Number => {
                let number = |name, or| self.number(values, at, name).map_or(or, |number| number as i32);
                let (least, most) = (number("minValue", 0), number("maxValue", 100));
                let most = most.max(least);
                Screen::Number { starts: number("defaultValue", least).clamp(least, most), least, most }
            }
        };
        Shows { view: view.number + 1, title: self.written(values, at, "header"), what }
    }

    /// A row of the list on the display.
    pub fn row(&self, values: &dyn Values, at: u8, row: usize) -> ListRow {
        let element = self.children(values, at).map_or(Value::UNDEFINED, |all| values.element(all, row));
        if let Some(text) = values.read_as::<Text>(element) {
            return ListRow { name: cut(values.text(text)), ..ListRow::default() };
        }
        let Some(child) = self.child(values, at, row) else { return ListRow::default() };
        let name = child.of::<Text>(values, "label").map_or_else(Written::default, |name| cut(values.text(name)));
        let icon = child.of::<Value>(values, "icon").and_then(|icon| image(values, icon));
        let icon = icon.map(|image| self.small(values, image));
        let Some(variants) = child.of::<List>(values, "variants") else {
            let before = row.checked_sub(1).and_then(|before| self.child(values, at, before));
            let is_apart = before.is_some_and(|before| is_control(values, before) != is_control(values, child));
            return ListRow { name, icon, is_apart, ..ListRow::default() };
        };
        let count = values.length(variants) as u32;
        let at = child.of::<u32>(values, "defaultSelected").unwrap_or(0).min(count.saturating_sub(1));
        let variant = values.element(variants, at as usize);
        let mut value = Written::default();
        // One that has no text has none.
        _ = values.show(variant, &mut |bytes| {
            super::texts::utf8(bytes).chars().for_each(|letter| _ = value.push(letter));
        });
        ListRow { name, value, at, values: count, icon, is_apart: false }
    }

    pub fn size(&self, values: &dyn Values, image: Image) -> (i32, i32) {
        match image {
            Image::Ours(at) => PICTURES.get(at).map_or((0, 0), |one| (one.2.into(), one.3.into())),
            Image::Loaded(at) => self.drawing(values, at).map_or((0, 0), |drawing| (drawing.width(), drawing.height())),
        }
    }

    fn drawing<'v>(&self, values: &'v dyn Values, at: usize) -> Option<Drawing<'v>> {
        let kept = self.pictures.get(at)?.as_ref()?;
        let bytes = values.bytes(values.read_as(values.kept(kept))?);
        let [width, height, bits @ ..] = bytes else { return None };
        Drawing::of((*width).into(), (*height).into(), bits)
    }

    /// Gives each dark dot of a picture.
    pub fn dots(&self, values: &dyn Values, image: Image, dot: &mut dyn FnMut(i32, i32)) {
        match image {
            Image::Loaded(at) => {
                self.drawing(values, at).iter().flat_map(Drawing::dots).for_each(|(x, y)| dot(x, y));
            }
            Image::Ours(at) => {
                let Some((_, icon, width, height)) = PICTURES.get(at) else { return };
                let (width, height) = (i32::from(*width), i32::from(*height));
                // As large as whole dots make it, in the middle.
                let scale = (width.min(height) / Icon::SIZE).max(1);
                let (left, top) = ((width - scale * Icon::SIZE) / 2, (height - scale * Icon::SIZE) / 2);
                for (x, y) in icon.drawing().dots() {
                    for (right, down) in (0..scale * scale).map(|at| (at % scale, at / scale)) {
                        dot(left + scale * x + right, top + scale * y + down);
                    }
                }
            }
        }
    }

    /// A picture in the size that a row has room for.
    fn small(&self, values: &dyn Values, image: Image) -> Small {
        let most = Small::MOST as i32;
        let (width, height) = self.size(values, image);
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        let mut small = Small { width: width as u8, height: height as u8, bits: [0; _] };
        let stride = (width as usize).div_ceil(8);
        self.dots(values, image, &mut |x, y| {
            if (0..width).contains(&x) && (0..height).contains(&y) {
                small.bits[y as usize * stride + x as usize / 8] |= 1 << (x % 8);
            }
        });
        small
    }

    /// Another one of its values is the one of this row now.
    fn select(&mut self, values: &mut dyn Values, at: u8, row: usize, value: u32) -> Result<(), Fault> {
        let place = |child: &Child| child.names.iter().position(|name| *name == "defaultSelected");
        if let Some(child) = self.child(values, at, row)
            && let Some(place) = place(&child)
            && let Some(children) = self.children(values, at)
        {
            let value = values.new_number(value.into())?;
            let child = list_with(values, child.values, place, value)?;
            let new = list_with(values, children, row, child.into())?;
            let new = values.keep(new.into())?;
            if let Some(view) = self.view_mut(at) {
                values.release(core::mem::replace(&mut view.children, new));
            }
        }
        self.changed();
        Ok(())
    }

    /// The first line in sight, when there was not as much text as the person went down.
    pub fn stay(&mut self, at: u8, to: usize) {
        if let Some(view) = self.view_mut(at) {
            view.at = to;
        }
    }

    fn go(&mut self, at: u8, to: usize) {
        self.stay(at, to);
        self.changed();
    }
}

pub fn image(values: &dyn Values, value: Value) -> Option<Image> {
    values.handle(value, Thing::Picture.id()).map(Image::of)
}

/// Whether a button is of the kind that is about the list itself.
fn is_control(values: &dyn Values, button: Child) -> bool {
    button.of::<Text>(values, "type").is_some_and(|of| values.text(of) == b"control")
}

fn place_of(sort: Sort, name: &str) -> usize {
    sort.traits().properties.iter().position(|one| one.0 == name).unwrap_or(0)
}

/// The place of a property, and the value as it stays with the screen, if it is what it has to be.
fn checked(values: &mut dyn Values, sort: Sort, name: &str, value: Value) -> Result<(usize, Value), Fault> {
    let properties = sort.traits().properties;
    let Some(at) = properties.iter().position(|one| one.0 == name) else {
        return Err(refuse(values, Refusal::NoProperty, name));
    };
    let is = properties[at].1;
    let kind = values.kind(value);
    let wrong = Refusal::WrongProperty;
    let refusal = match is {
        Is::Text if Text::fits(kind) => return Ok((at, value)),
        Is::Text => wrong(Kind::Text),
        Is::Number if f64::fits(kind) => return Ok((at, value)),
        Is::Number | Is::Length if !f64::fits(kind) => wrong(Kind::Number),
        Is::Flag if bool::fits(kind) => return Ok((at, value)),
        Is::Flag => wrong(Kind::Boolean),
        Is::Length => match values.read_as::<u32>(value) {
            Some(length) if (1..=BYTES as u32).contains(&length) => return Ok((at, value)),
            _ => Refusal::BadProperty,
        },
        Is::Number => Refusal::BadProperty,
        Is::Font | Is::Focus => match values.read_as::<Text>(value).map(|text| values.text(text)) {
            None => wrong(Kind::Text),
            Some(b"text" | b"hex") if is == Is::Font => return Ok((at, value)),
            Some(b"start" | b"end") if is == Is::Focus => return Ok((at, value)),
            Some(_) if is == Is::Focus => Refusal::UnknownWord,
            Some(_) => Refusal::WrongFont,
        },
        Is::Data => {
            let mut copy = [0; BYTES + 1];
            match values.read_as::<Bytes>(value).map(|bytes| values.bytes(bytes)) {
                None => wrong(Kind::Buffer),
                Some(bytes) => {
                    let count = bytes.len().min(copy.len());
                    copy[..count].copy_from_slice(&bytes[..count]);
                    return Ok((at, values.new_buffer(&copy[..count])?));
                }
            }
        }
    };
    Err(refuse(values, refusal, name))
}

/// A copy of a thing with what a screen reads of it, as the script can change its own afterwards.
fn copied(values: &mut dyn Values, sort: Sort, names: &'static [&'static str], child: Value) -> Result<Value, Fault> {
    let child: Object = values.read_as(child).ok_or(Fault::BadArgument(0))?;
    let copy = values.new_list()?;
    let needed = needed(values, sort, names, child)?;
    for name in names {
        let Some(value) = values.field::<Option<Value>>(child, name)? else {
            if needed.contains(name) {
                return Err(refuse(values, Refusal::MissingProperty, name));
            }
            values.append(copy, Value::UNDEFINED)?;
            continue;
        };
        let wanted = match *name {
            "label" | "type" | "element" | "text" | "align" | "font" | "button" => Kind::Text,
            "icon" | "iconData" | "iconSelected" => Kind::Object,
            "fill" | "stripToDots" => Kind::Boolean,
            "variants" => Kind::Array,
            _ => Kind::Number,
        };
        let is_right = if wanted == Kind::Object {
            values.handle(value, Thing::Picture.id()).is_some()
        } else {
            values.kind(value) == wanted
        };
        if !is_right {
            return Err(refuse(values, Refusal::WrongProperty(wanted), name));
        }
        let is_known = match values.read_as::<Text>(value).map(|text| values.text(text)) {
            Some(text) if *name == "align" => super::drawing::placed(text).is_some(),
            Some(text) if *name == "font" => super::drawing::Font::of(text).is_some(),
            Some(text) if *name == "button" => matches!(text, b"left" | b"center" | b"right"),
            _ => true,
        };
        if !is_known {
            return Err(refuse(values, Refusal::BadProperty, name));
        }
        values.append(copy, value)?;
    }
    Ok(copy.into())
}

/// The names that a thing cannot do without. What it is may say it.
fn needed(
    values: &mut dyn Values,
    sort: Sort,
    names: &'static [&'static str],
    child: Object,
) -> Result<&'static [&'static str], Fault> {
    let name = match sort {
        Sort::Widget => "element",
        Sort::Panel | Sort::Buttons => "type",
        Sort::Values => return Ok(&["label", "variants"]),
        _ => return Ok(names),
    };
    let Some(what) = values.field::<Option<Text>>(child, name)? else {
        return Err(refuse(values, Refusal::MissingProperty, name));
    };
    let what: Written<32> = cut(values.text(what));
    Ok(match (sort, what.as_str()) {
        (Sort::Widget, "string" | "string_multiline") => &["x", "y", "align", "font", "text"],
        (Sort::Widget, "text_box") => &["x", "y", "w", "h", "align", "text"],
        (Sort::Widget, "text_scroll") => &["x", "y", "w", "h", "text"],
        (Sort::Widget, "button") => &["button", "text"],
        (Sort::Widget, "icon") => &["x", "y", "iconData"],
        (Sort::Widget, "rect") => &["x", "y", "w", "h", "radius", "fill"],
        (Sort::Widget, "circle") => &["x", "y", "radius", "fill"],
        (Sort::Widget, "line") => &["x1", "y1", "x2", "y2"],
        (Sort::Panel, "button") => &["x", "y", "matrixX", "matrixY", "icon", "iconSelected"],
        (Sort::Panel, "label") => &["x", "y", "font", "text"],
        (Sort::Panel, "icon") => &["x", "y", "icon"],
        (Sort::Buttons, "common" | "control") => &["label"],
        (_, what) => return Err(refuse(values, Refusal::WrongElement, what)),
    })
}

/// What the person does.
impl Life {
    /// The person did something on the screen that they see.
    pub(super) fn hear_view(&mut self, values: &mut dyn Values, act: Act) -> Result<(), Fault> {
        let Some((at, view)) = self.gui.seen() else { return Ok(()) };
        let (sort, selected) = (view.sort, view.at);
        let source = Source::View(at);
        let what = match (sort, act) {
            (Sort::Submenu | Sort::Menu, Act::Row(row, _)) => What::Number(row.into()),
            (Sort::Buttons, Act::Row(row, press)) => {
                let child = self.gui.child(values, at, row as usize);
                let is_control = child.is_some_and(|child| is_control(values, child));
                let was_held = self.gui.is_held;
                self.gui.is_held = press == Press::Hold;
                // One hears the key go down and up, and the other only that it was used. Both hear that it is held.
                let how = match (is_control, press) {
                    (_, Press::Hold) => How::Long,
                    (true, Press::Up) if was_held => return Ok(()),
                    (true, Press::Up | Press::Tap) => How::Short,
                    (true, Press::Down) | (_, Press::Repeat) => return Ok(()),
                    (false, Press::Down) => How::Press,
                    (false, Press::Up) => How::Release,
                    (false, Press::Tap) => {
                        _ = self.push(source, What::Input { index: row, how: How::Press });
                        How::Release
                    }
                };
                What::Input { index: row, how }
            }
            (Sort::Values, Act::Value(row, value)) => {
                self.gui.select(values, at, row as usize, value)?;
                What::Value { item: row, value }
            }
            (Sort::Text, Act::Typed) => {
                // It is there the next time.
                let typed = values.new_text(self.typed.as_str().as_bytes())?;
                self.gui.set(values, at, "defaultText", typed)?;
                What::Typed
            }
            (Sort::Bytes, Act::Typed) => What::TypedBytes,
            (Sort::Number, Act::Number(number)) => What::Number(number.into()),
            (Sort::Question, Act::Answer(side)) => What::Word(match side {
                Side::Left => "left",
                Side::Center => "center",
                Side::Right => "right",
            }),
            (Sort::Widget, Act::Key(key @ (Key::Left | Key::Ok | Key::Right), press)) => {
                let key = match key {
                    Key::Left => "left",
                    Key::Right => "right",
                    _ => "center",
                };
                if self.gui.has_button(values, at, key) {
                    self.press(press, |life, how| _ = life.push(source, What::Key { key, how }));
                }
                return Ok(());
            }
            (Sort::Widget, Act::Key(key @ (Key::Up | Key::Down), Press::Down | Press::Repeat)) => {
                // There are as many lines as there are, and the picture stops at the last one.
                let line = if key == Key::Up { selected.saturating_sub(1) } else { selected + 1 };
                self.gui.go(at, line);
                return Ok(());
            }
            (Sort::Panel, Act::Key(Key::Ok, press)) => {
                if let Some(index) = self.gui.button(values, at, selected) {
                    self.press(press, |life, how| _ = life.push(source, What::Input { index, how }));
                }
                return Ok(());
            }
            (Sort::Panel, Act::Key(key, press @ (Press::Down | Press::Repeat))) => {
                let selected = self.gui.beside(values, at, selected, key, press == Press::Down);
                self.gui.go(at, selected);
                return Ok(());
            }
            _ => return Ok(()),
        };
        _ = self.push(source, what);
        Ok(())
    }

    /// A key as Momentum tells of one: down, then that it was short or long, and up.
    fn press(&mut self, press: Press, mut say: impl FnMut(&mut Self, How)) {
        match press {
            Press::Down => {
                self.gui.is_held = false;
                say(self, How::Press);
            }
            Press::Hold => {
                self.gui.is_held = true;
                say(self, How::Long);
            }
            Press::Repeat => say(self, How::Repeat),
            Press::Tap | Press::Up => {
                if press == Press::Tap {
                    say(self, How::Press);
                }
                if !core::mem::take(&mut self.gui.is_held) {
                    say(self, How::Short);
                }
                say(self, How::Release);
            }
        }
    }
}
