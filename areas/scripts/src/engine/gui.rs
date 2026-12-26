// SPDX-License-Identifier: GPL-3.0-only

//! The screens that a script makes. What is on them stays in the memory of the script, as copies that it cannot reach, and
//! is read from there each time that the display needs it.

use oxiflipper_design::{Drawing, Icon, Key, Text as Written};
use oxiflipper_script::{Argument, Bytes, Failure, Fault, Kept, Kind, List, Object, OneOf, Text, Value};

use super::host::{Call, Is, PICTURES, Side as Order, Sort, Thing};
use super::life::{Fails, How, Life, Reply, Source, Wants, What, room};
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

impl Life<'_> {
    pub(super) fn call_gui(&mut self, function: Call) -> Reply {
        let view = |life: &Self| life.script.this(Thing::View).map(|view| view as u8);
        let done = Ok(Some(Value::UNDEFINED));
        match function {
            Call::Make => self.make(None, None),
            Call::MakeWith => self.make(self.script.argument(0)?, self.script.argument(1)?),
            Call::Set => {
                let (view, name): (_, Text) = (view(self)?, self.script.argument(0)?);
                let name: Written<32> = cut(self.script.text(name));
                self.set(view, name.as_str(), self.script.argument(1)?)?;
                self.has_room(view)?;
                done
            }
            Call::AddChild => {
                let (view, child) = (view(self)?, self.script.argument(0)?);
                self.add(view, child)?;
                done
            }
            Call::ResetChildren | Call::SetChildren => {
                let view = view(self)?;
                let children = match function {
                    Call::SetChildren => Some(self.script.argument(0)?),
                    _ => None,
                };
                self.put(view, children)?;
                done
            }
            Call::SwitchTo => {
                let view: Object = self.script.argument(0)?;
                self.switch(view.into())?;
                done
            }
            Call::SendTo => {
                let order: OneOf<Order> = self.script.argument(0)?;
                self.gui.is_behind = order.0 == Order::Back;
                self.gui.changed();
                done
            }
            Call::SendCustom => {
                let number: f64 = self.script.argument(0)?;
                Ok(Some(Value::bool(self.push(Source::Custom, What::Number(number)))))
            }
            Call::PickFile => self.pick(),
            Call::GetBuiltin => {
                let name: Text = self.script.argument(0)?;
                let name: Written<48> = cut(self.script.text(name));
                let Some(at) = PICTURES.iter().position(|one| one.0 == name.as_str()) else {
                    return Err(self.refuse(Refusal::NoPicture, name.as_str().as_bytes()));
                };
                Ok(Some(self.script.new_handle(Thing::Picture, Image::Ours(at).number())?.into()))
            }
            Call::LoadPicture => {
                self.wants = Some(Wants::Picture(self.path(0)?));
                Ok(None)
            }
            // The others are not of a screen.
            _ => done,
        }
    }

    /// The module that shows the screens.
    pub(super) fn dispatcher(&mut self) -> Result<Value, Fails> {
        let gui = self.script.new_handle(Thing::Gui, 0)?;
        let dispatcher = self.script.new_handle(Thing::Dispatcher, 0)?;
        for (name, source) in [("navigation", Source::Before), ("custom", Source::Custom)] {
            let source = self.source(source)?;
            self.script.set(dispatcher, name, source)?;
        }
        self.script.set(gui, "viewDispatcher", dispatcher.into())?;
        self.gui.dispatcher = Some(self.script.keep(dispatcher.into())?);
        Ok(gui.into())
    }

    fn make(&mut self, fields: Option<Object>, children: Option<List>) -> Reply {
        let sort = self.script.this(Thing::Factory)? as usize;
        let sort = *Sort::ALL.get(sort).ok_or(Fault::NotCallable)?;
        let (own, things) = (self.script.new_object()?, self.script.new_list()?);
        let (own, things) = (self.script.keep(own.into())?, self.script.keep(things.into())?);
        let number = self.gui.made;
        let (at, place) = room(&mut self.gui.views)?;
        *place = Some(View { sort, number, fields: own, children: things, at: 0 });
        self.gui.made += 1;
        let view = self.script.new_handle(Thing::View, at.into())?;
        if let Some(name) = sort.traits().hears {
            let source = self.source(Source::View(at))?;
            self.script.set(view, name, source)?;
        }
        if let Some(fields) = fields {
            let mut fields = self.script.fields(fields);
            while let Some((name, value)) = self.script.next_field(&mut fields)? {
                let name: Written<32> = cut(self.script.text(name));
                self.set(at, name.as_str(), value)?;
            }
        }
        self.has_room(at)?;
        if let Some(children) = children {
            self.put(at, Some(children))?;
        }
        Ok(Some(view.into()))
    }

    fn view(&self, at: u8) -> Result<&View, Fails> {
        self.gui.views[usize::from(at)].as_ref().ok_or(Failure::Module(Refusal::NotAScreen))
    }

    fn fields(&self, at: u8) -> Option<Object> {
        self.script.read_as(self.script.kept(&self.gui.views[usize::from(at)].as_ref()?.fields))
    }

    fn children(&self, at: u8) -> Option<List> {
        self.script.read_as(self.script.kept(&self.gui.views[usize::from(at)].as_ref()?.children))
    }

    /// Gives a property another value.
    fn set(&mut self, at: u8, name: &str, value: Value) -> Result<(), Fails> {
        let sort = self.view(at)?.sort;
        let Some((name, is)) = sort.traits().properties.iter().find(|one| one.0 == name) else {
            return Err(self.refuse(Refusal::NoProperty, name.as_bytes()));
        };
        let value = self.checked(name, *is, value)?;
        if let Some(fields) = self.fields(at) {
            self.script.set(fields, name, value)?;
        }
        self.changed(at);
        Ok(())
    }

    /// Whether the bytes that a screen begins with fit in it. The length may come after them, so this is asked once all
    /// that was given is there.
    fn has_room(&mut self, at: u8) -> Result<(), Fails> {
        if self.view(at)?.sort == Sort::Bytes && self.data(at).is_none() {
            return Err(self.refuse(Refusal::BadProperty, b"defaultData"));
        }
        Ok(())
    }

    /// Something on this one is another thing.
    fn changed(&mut self, at: u8) {
        if self.gui.current() == Some(at) {
            self.gui.changed();
        }
    }

    /// The value as it stays with the screen, if it is what it has to be.
    fn checked(&mut self, name: &str, is: Is, value: Value) -> Result<Value, Fails> {
        let kind = self.script.kind(value);
        let wrong = |wanted| Refusal::WrongProperty(wanted);
        let refusal = match is {
            Is::Text if Text::fits(kind) => return Ok(value),
            Is::Text => wrong(Kind::Text),
            Is::Number if f64::fits(kind) => return Ok(value),
            Is::Number | Is::Length if !f64::fits(kind) => wrong(Kind::Number),
            Is::Flag if bool::fits(kind) => return Ok(value),
            Is::Flag => wrong(Kind::Boolean),
            Is::Length => match self.script.read_as::<u32>(value) {
                Some(length) if (1..=BYTES as u32).contains(&length) => return Ok(value),
                _ => Refusal::BadProperty,
            },
            Is::Number => Refusal::BadProperty,
            Is::Font | Is::Focus => match self.script.read_as::<Text>(value).map(|text| self.script.text(text)) {
                None => wrong(Kind::Text),
                Some(b"text" | b"hex") if is == Is::Font => return Ok(value),
                Some(b"start" | b"end") if is == Is::Focus => return Ok(value),
                Some(_) if is == Is::Focus => Refusal::UnknownWord,
                Some(_) => Refusal::BadProperty,
            },
            Is::Data => {
                let mut copy = [0; BYTES + 1];
                match self.script.read_as::<Bytes>(value).map(|bytes| self.script.bytes(bytes)) {
                    None => wrong(Kind::Buffer),
                    Some(bytes) => {
                        let count = bytes.len().min(copy.len());
                        copy[..count].copy_from_slice(&bytes[..count]);
                        return Ok(self.script.new_buffer(&copy[..count])?);
                    }
                }
            }
        };
        Err(self.refuse(refusal, name.as_bytes()))
    }

    /// The bytes that a screen begins with, or nothing when there are more of them than it asks for.
    fn data(&mut self, at: u8) -> Option<([u8; BYTES], u8)> {
        let count = self.number(at, "length").map_or(4, |length| length as usize).clamp(1, BYTES);
        let mut all = [0; BYTES];
        if let Some(data) = self.field::<Bytes>(at, "defaultData") {
            let data = self.script.bytes(data);
            all[..count].get_mut(..data.len())?.copy_from_slice(data);
        }
        Some((all, count as u8))
    }

    /// Takes all the things of a screen away, and puts these there.
    fn put(&mut self, at: u8, children: Option<List>) -> Result<(), Fails> {
        if self.view(at)?.sort.traits().children.is_none() {
            return Err(Failure::Module(Refusal::NoRows));
        }
        let new = self.script.new_list()?;
        let new = self.script.keep(new.into())?;
        if let Some(view) = self.gui.view_mut(at) {
            self.script.release(core::mem::replace(&mut view.children, new));
        }
        self.changed(at);
        if let Some(children) = children {
            for place in 0..self.script.length(children) {
                self.add(at, self.script.element(children, place))?;
            }
        }
        Ok(())
    }

    /// Puts one more thing on a screen.
    fn add(&mut self, at: u8, child: Value) -> Result<(), Fails> {
        let sort = self.view(at)?.sort;
        let child = match sort.traits().children {
            None => return Err(Failure::Module(Refusal::NoRows)),
            Some([]) => self.script.read_as::<Text>(child).ok_or(Fault::BadArgument(0))?.into(),
            Some(names) => self.copied(sort, names, child)?,
        };
        if let Some(children) = self.children(at) {
            self.script.append(children, child)?;
        }
        self.changed(at);
        Ok(())
    }

    /// A copy of a thing with what a screen reads of it, as the script can change its own afterwards.
    fn copied(&mut self, sort: Sort, names: &'static [&'static str], child: Value) -> Result<Value, Fails> {
        let child: Object = self.script.read_as(child).ok_or(Fault::BadArgument(0))?;
        let copy = self.script.new_object()?;
        let needed = self.needed(sort, names, child)?;
        for name in names {
            let Some(value) = self.script.field::<Option<Value>>(child, name)? else {
                if needed.contains(name) {
                    return Err(self.refuse(Refusal::MissingProperty, name.as_bytes()));
                }
                continue;
            };
            let wanted = match *name {
                "label" | "type" | "element" | "text" | "align" | "font" | "button" => Kind::Text,
                "icon" | "iconData" | "iconSelected" => Kind::Object,
                "fill" | "stripToDots" => Kind::Boolean,
                "variants" => Kind::Array,
                _ => Kind::Number,
            };
            let is_picture = || self.script.handle(value, Thing::Picture).is_some();
            let is_right = if wanted == Kind::Object { is_picture() } else { self.script.kind(value) == wanted };
            if !is_right {
                return Err(self.refuse(Refusal::WrongProperty(wanted), name.as_bytes()));
            }
            let is_known = match self.script.read_as::<Text>(value).map(|text| self.script.text(text)) {
                Some(text) if *name == "align" => super::drawing::placed(text).is_some(),
                Some(text) if *name == "font" => super::drawing::Font::of(text).is_some(),
                Some(text) if *name == "button" => matches!(text, b"left" | b"center" | b"right"),
                _ => true,
            };
            if !is_known {
                return Err(self.refuse(Refusal::BadProperty, name.as_bytes()));
            }
            let value = match self.script.read_as::<List>(value) {
                Some(list) => self.copied_list(list)?,
                None => value,
            };
            self.script.set(copy, name, value)?;
        }
        Ok(copy.into())
    }

    fn copied_list(&mut self, list: List) -> Result<Value, Fails> {
        let copy = self.script.new_list()?;
        for at in 0..self.script.length(list) {
            self.script.append(copy, self.script.element(list, at))?;
        }
        Ok(copy.into())
    }

    /// The names that a thing cannot do without. What it is may say it.
    fn needed(
        &mut self,
        sort: Sort,
        names: &'static [&'static str],
        child: Object,
    ) -> Result<&'static [&'static str], Fails> {
        let name = match sort {
            Sort::Widget => "element",
            Sort::Panel | Sort::Buttons => "type",
            Sort::Values => return Ok(&["label", "variants"]),
            _ => return Ok(names),
        };
        let Some(what) = self.script.field::<Option<Text>>(child, name)? else {
            return Err(self.refuse(Refusal::MissingProperty, name.as_bytes()));
        };
        let what: Written<32> = cut(self.script.text(what));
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
            (_, what) => return Err(self.refuse(Refusal::WrongElement, what.as_bytes())),
        })
    }

    fn switch(&mut self, view: Value) -> Result<(), Fails> {
        let at = self.script.handle(view, Thing::View).ok_or(Failure::Module(Refusal::NotAScreen))? as u8;
        let kept = self.script.keep(view)?;
        if let Some((_, old)) = self.gui.current.replace((at, kept)) {
            self.script.release(old);
        }
        let dispatcher = self.gui.dispatcher.as_ref().and_then(|kept| self.script.read_as(self.script.kept(kept)));
        if let Some(dispatcher) = dispatcher {
            self.script.set(dispatcher, "currentView", view)?;
        }
        let is_popup = self.view(at)?.sort == Sort::Popup;
        let timeout = if is_popup { self.number(at, "timeout").filter(|time| *time > 0.0) } else { None };
        self.gui.due = timeout.map(|timeout| self.time + timeout as u64);
        self.gui.is_held = false;
        self.gui.changed();
        Ok(())
    }

    pub(super) fn view_gone(&mut self, number: u32) {
        if let Some(view) = self.gui.views.get_mut(number as usize).and_then(Option::take) {
            self.script.release(view.fields);
            self.script.release(view.children);
        }
    }

    pub(super) fn picture_gone(&mut self, number: u32) {
        if let Image::Loaded(at) = Image::of(number)
            && let Some(picture) = self.gui.pictures.get_mut(at).and_then(Option::take)
        {
            self.script.release(picture);
        }
    }

    /// A picture came from the card, as its file has it. The script goes on with it, or ends.
    pub fn loaded(&mut self, file: &[u8]) -> Result<(), Fails> {
        let number = |at: usize| file.get(at..at + 4)?.try_into().ok().map(|bytes| u32::from_le_bytes(bytes) as usize);
        let sizes = number(0).zip(number(4)).zip(number(8));
        let bits = file.get(HEAD..).unwrap_or_default();
        let sizes = sizes.filter(|((length, width), height)| {
            let is_seen = (1..=128).contains(width) && (1..=128).contains(height);
            is_seen && *length >= 8 + width.div_ceil(8) * height && bits.len() >= width.div_ceil(8) * height
        });
        let Some(((_, width), height)) = sizes else { return Err(Failure::Module(Refusal::BadPicture)) };
        // What stays is one byte for each of its sizes, and its dots.
        let mut head = [0; 2 + 16 * 128];
        let count = width.div_ceil(8) * height;
        (head[0], head[1]) = (width as u8, height as u8);
        head[2..2 + count].copy_from_slice(&bits[..count]);
        let picture = self.script.new_buffer(&head[..2 + count])?;
        let picture = self.script.keep(picture)?;
        let (at, place) = room(&mut self.gui.pictures)?;
        *place = Some(picture);
        let handle = self.script.new_handle(Thing::Picture, Image::Loaded(at.into()).number())?;
        self.script.answer(handle);
        Ok(())
    }

    // What the display needs.

    pub(super) fn field<T: Argument>(&mut self, at: u8, name: &'static str) -> Option<T> {
        let fields = self.fields(at)?;
        self.script.field::<Option<T>>(fields, name).ok()?
    }

    fn number(&mut self, at: u8, name: &'static str) -> Option<f64> {
        self.field(at, name)
    }

    fn written<const MOST: usize>(&mut self, at: u8, name: &'static str) -> Written<MOST> {
        self.field::<Text>(at, name).map_or_else(Written::default, |text| cut(self.script.text(text)))
    }

    pub(super) fn count(&self, at: u8) -> usize {
        self.children(at).map_or(0, |children| self.script.length(children))
    }

    pub(super) fn child(&self, at: u8, row: usize) -> Option<Object> {
        self.script.read_as(self.script.element(self.children(at)?, row))
    }

    pub(super) fn of<T: Argument>(&mut self, child: Object, name: &'static str) -> Option<T> {
        self.script.field::<Option<T>>(child, name).ok()?
    }

    /// The long text of a screen.
    pub fn text(&mut self, at: u8) -> &[u8] {
        match self.field::<Text>(at, "text") {
            Some(text) => self.script.text(text),
            None => b"",
        }
    }

    /// The screen that is on the display, as the area has to show it.
    pub fn shows(&mut self) -> Shows {
        let Some((at, view)) = self.gui.seen() else { return crate::printed() };
        let (sort, number) = (view.sort, view.number);
        let rows = |of| Screen::List(of, self.count(at) as u32);
        let what = match sort {
            Sort::Loading => Screen::Wait,
            Sort::Empty => Screen::Empty,
            Sort::Submenu => rows(ListOf::Rows),
            Sort::Menu => rows(ListOf::Menu),
            Sort::Buttons => rows(ListOf::Buttons),
            Sort::Values => rows(ListOf::Values),
            Sort::Popup => Screen::Message,
            Sort::Widget => Screen::Drawing,
            Sort::Panel => Screen::Panel,
            Sort::Question => Screen::Question(["left", "center", "right"].map(|name| self.written(at, name))),
            Sort::Page => {
                let mut is = |name, wanted| {
                    let text = self.field::<Text>(at, name);
                    text.is_some_and(|text| self.script.text(text) == wanted)
                };
                Screen::Page { is_even: is("font", b"hex"), at_end: is("focus", b"end") }
            }
            Sort::Text => {
                let most = self.number(at, "maxLength").map_or(32, |most| (most as u8).clamp(1, 64));
                Screen::Text {
                    starts: self.written(at, "defaultText"),
                    least: self.number(at, "minLength").map_or(0, |least| (least as u8).min(most)),
                    most,
                    clears: self.field(at, "defaultTextClear").unwrap_or(false),
                    is_free: self.field(at, "illegalSymbols").unwrap_or(false),
                }
            }
            Sort::Bytes => {
                let (starts, count) = self.data(at).unwrap_or(([0; BYTES], 1));
                Screen::Bytes { starts, count }
            }
            Sort::Number => {
                let mut number = |name, or| self.number(at, name).map_or(or, |number| number as i32);
                let (least, most) = (number("minValue", 0), number("maxValue", 100));
                let most = most.max(least);
                Screen::Number { starts: number("defaultValue", least).clamp(least, most), least, most }
            }
        };
        Shows { view: number + 1, title: self.written(at, "header"), what }
    }

    /// A row of the list on the display.
    pub fn row(&mut self, at: u8, row: usize) -> ListRow {
        let element = self.children(at).map_or(Value::UNDEFINED, |children| self.script.element(children, row));
        if let Some(text) = self.script.read_as::<Text>(element) {
            return ListRow { name: cut(self.script.text(text)), ..ListRow::default() };
        }
        let Some(child) = self.script.read_as::<Object>(element) else { return ListRow::default() };
        let name = self.of::<Text>(child, "label").map_or_else(Written::default, |name| cut(self.script.text(name)));
        let icon = self.of::<Value>(child, "icon").and_then(|icon| self.image(icon)).map(|image| self.small(image));
        let Some(variants) = self.of::<List>(child, "variants") else {
            return ListRow { name, icon, ..ListRow::default() };
        };
        let values = self.script.length(variants) as u32;
        let at = self.of::<u32>(child, "defaultSelected").unwrap_or(0).min(values.saturating_sub(1));
        let variant = self.script.element(variants, at as usize);
        let mut value = Written::default();
        // One that has no text has none.
        _ = self.script.show(variant, &mut |bytes| {
            super::texts::utf8(bytes).chars().for_each(|letter| _ = value.push(letter));
        });
        ListRow { name, value, at, values, icon }
    }

    pub(super) fn image(&self, value: Value) -> Option<Image> {
        self.script.handle(value, Thing::Picture).map(Image::of)
    }

    pub(super) fn size(&self, image: Image) -> (i32, i32) {
        match image {
            Image::Ours(at) => PICTURES.get(at).map_or((0, 0), |one| (one.2.into(), one.3.into())),
            Image::Loaded(at) => self.drawing(at).map_or((0, 0), |drawing| (drawing.width(), drawing.height())),
        }
    }

    fn drawing(&self, at: usize) -> Option<Drawing<'_>> {
        let kept = self.gui.pictures.get(at)?.as_ref()?;
        let bytes = self.script.bytes(self.script.read_as(self.script.kept(kept))?);
        let [width, height, bits @ ..] = bytes else { return None };
        Drawing::of((*width).into(), (*height).into(), bits)
    }

    /// Gives each dark dot of a picture.
    pub(super) fn dots(&self, image: Image, dot: &mut dyn FnMut(i32, i32)) {
        match image {
            Image::Loaded(at) => {
                self.drawing(at).iter().flat_map(Drawing::dots).for_each(|(x, y)| dot(x, y));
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
    fn small(&self, image: Image) -> Small {
        let most = Small::MOST as i32;
        let (width, height) = self.size(image);
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        let mut small = Small { width: width as u8, height: height as u8, bits: [0; _] };
        let stride = (width as usize).div_ceil(8);
        self.dots(image, &mut |x, y| {
            if (0..width).contains(&x) && (0..height).contains(&y) {
                small.bits[y as usize * stride + x as usize / 8] |= 1 << (x % 8);
            }
        });
        small
    }

    // What the person does.

    /// The person did something on the screen that they see.
    pub(super) fn hear_view(&mut self, act: Act) {
        let Some((at, view)) = self.gui.seen() else { return };
        let (sort, selected) = (view.sort, view.at);
        let source = Source::View(at);
        let what = match (sort, act) {
            (Sort::Submenu | Sort::Menu, Act::Row(row, _)) => What::Number(row.into()),
            (Sort::Buttons, Act::Row(row, press)) => {
                let child = self.child(at, row as usize);
                let of = child.and_then(|child| self.of::<Text>(child, "type"));
                let is_control = of.is_some_and(|of| self.script.text(of) == b"control");
                // One hears the key go down and up, and the other only that it was used.
                let how = match (is_control, press) {
                    (true, Press::Up | Press::Tap) => How::Short,
                    (true, _) | (false, Press::Hold | Press::Repeat) => return,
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
                if let Some(child) = self.child(at, row as usize)
                    && let Ok(number) = self.script.new_number(value.into())
                {
                    // It has room already when it was given, and else it is where it was the next time.
                    _ = self.script.set(child, "defaultSelected", number);
                }
                self.gui.changed();
                What::Value { item: row, value }
            }
            (Sort::Text, Act::Typed) => {
                // It is there the next time.
                if let Some(fields) = self.fields(at)
                    && let Ok(typed) = self.script.new_text(self.typed.as_str().as_bytes())
                {
                    _ = self.script.set(fields, "defaultText", typed);
                }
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
                if self.has_button(at, key) {
                    self.press(press, |life, how| _ = life.push(source, What::Key { key, how }));
                }
                return;
            }
            (Sort::Widget, Act::Key(key @ (Key::Up | Key::Down), Press::Down | Press::Repeat)) => {
                // There are as many lines as there are, and the picture stops at the last one.
                let line = if key == Key::Up { selected.saturating_sub(1) } else { selected + 1 };
                self.go(at, line);
                return;
            }
            (Sort::Panel, Act::Key(Key::Ok, press)) => {
                if let Some(index) = self.button(at, selected) {
                    self.press(press, |life, how| _ = life.push(source, What::Input { index, how }));
                }
                return;
            }
            (Sort::Panel, Act::Key(key, press @ (Press::Down | Press::Repeat))) => {
                let selected = self.beside(at, selected, key, press == Press::Down);
                self.go(at, selected);
                return;
            }
            _ => return,
        };
        _ = self.push(source, what);
    }

    /// How many rows there are.
    pub fn rows(&self, at: u8) -> usize {
        self.count(at)
    }

    /// The first line in sight, when there was not as much text as the person went down.
    pub(super) fn stay(&mut self, at: u8, to: usize) {
        if let Some(view) = self.gui.view_mut(at) {
            view.at = to;
        }
    }

    fn go(&mut self, at: u8, to: usize) {
        if let Some(view) = self.gui.view_mut(at) {
            view.at = to;
            self.gui.changed();
        }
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
