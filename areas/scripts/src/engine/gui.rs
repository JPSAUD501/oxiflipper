// SPDX-License-Identifier: GPL-3.0-only

//! The screens that a script makes. What is on them stays in the memory of the script, as copies that it cannot reach, and
//! is read from there each time that the display needs it.
//!
//! A copy is a list with one place for each name that its [kind](super::kinds) has, and not an object. So to draw a screen
//! takes no memory of the script, and it can be done whatever the script is doing. The values of a row are not copied: when
//! the script changes its list of them, the row has the new ones.
//!
//! What [fills](super::views) the screens, and what [tells](super::screens) of the one that is there, are code of their own.

use core::ops::{Deref, DerefMut};

use oxiflipper_design::{Drawing, Icon, Line, Text as Written};
use oxiflipper_script::{Argument, Bytes, ClassId, Fault, Kept, List, Object, OneOf, Text, Value, Values};

use super::Ports;
use super::acts::Acted;
use super::devices::{Called, Device, Job, State, Which};
use super::drawing::Drawn;
use super::kinds::{Side as Order, Sort, property};
use super::lends::Lends;
use super::life::{Reply, Source, What};
use super::pictures::{PICTURE, Pictured};
use super::screens::Seen;
use super::table::Table;
use super::texts::cut;
use super::things::things;
use super::views::{Filled, VIEW};
use crate::work::{BYTES, Refusal};

#[derive(Clone, Copy)]
enum Call {
    SwitchTo,
    SendTo,
    SendCustom,
    PickFile,
}

things! {
    Call, Which::Gui.first();
    Gui {}
    Dispatcher { "switchTo": Call::SwitchTo, "sendTo": Call::SendTo, "sendCustom": Call::SendCustom, }
    Picker { "pickFile": Call::PickFile, }
}

/// The person picks a file with this end, from this folder on, and a call of this waits for it.
pub struct Pick {
    pub folder: Line,
    pub files: Written<32>,
}

/// What a script shows screens with. Around what each of the others needs of them: [`Filled`], and so on.
#[derive(Default)]
pub struct Gui(pub Filled);

/// Each of them has what the one within has, down to [`Screens`].
macro_rules! around {
    ($($outer:ident $inner:ident;)*) => {$(
        impl Deref for $outer {
            type Target = $inner;

            fn deref(&self) -> &$inner {
                &self.0
            }
        }

        impl DerefMut for $outer {
            fn deref_mut(&mut self) -> &mut $inner {
                &mut self.0
            }
        }
    )*};
}

around! {
    Gui Filled;
    Filled Acted;
    Acted Seen;
    Seen Drawn;
    Drawn Pictured;
    Pictured Screens;
}

/// The screens of a script, and what is on them.
#[derive(Default)]
pub struct Screens {
    pub(super) views: Table<View, 32>,
    /// How many there were.
    pub(super) made: u32,
    /// The pictures that came from the card.
    pictures: Table<Kept, 16>,
    dispatcher: Option<Kept>,
    /// The one on the display, which stays for as long as it is there.
    current: Option<(u8, Kept)>,
    /// The page with what the script printed is over it.
    is_behind: bool,
    /// It goes up each time that something on the display is another thing.
    pub changes: u32,
    /// When the popup on the display goes away.
    due: Option<u64>,
    /// The key that is down was held.
    pub(super) is_held: bool,
    /// The one that is made with things on it, until it has them all.
    pub(super) made_last: Option<(u8, Object)>,
    /// What happened, for who listens. One key is no more than these.
    told: Table<(u8, What), 3>,
}

impl State for Gui {}

pub struct View {
    pub sort: Sort,
    pub(super) number: u32,
    pub(super) fields: Kept,
    pub(super) children: Kept,
    /// The button that is selected, or the first line in sight of a text that is longer than its place.
    pub at: usize,
}

impl View {
    /// Its number for the area, for which none of them is 0.
    pub const fn shown(&self) -> u32 {
        self.number + 1
    }
}

/// A picture that a script has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Image {
    /// One that the firmware has, in the size that the script expects.
    Ours { icon: u8, width: u8, height: u8 },
    /// Its place in [`Screens::pictures`].
    Loaded(u8),
}

impl Image {
    /// The last of the bits that the number of a thing has.
    const LOADED: u32 = 1 << 24;

    pub const fn number(self) -> u32 {
        match self {
            Self::Ours { icon, width, height } => u32::from_le_bytes([icon, width, height, 0]),
            Self::Loaded(at) => Self::LOADED | at as u32,
        }
    }

    const fn of(number: u32) -> Self {
        match number.to_le_bytes() {
            [icon, width, height, 0] => Self::Ours { icon, width, height },
            [at, ..] => Self::Loaded(at),
        }
    }
}

/// A place in a list as this type, if there is one.
pub(super) fn read<T: Argument>(values: &dyn Values, list: List, at: usize) -> Option<T> {
    values.read_as::<Option<T>>(values.element(list, at))?
}

impl Screens {
    pub fn current(&self) -> Option<u8> {
        self.current.as_ref().map(|current| current.0)
    }

    /// The one that the person sees, which is none while it is the page with what was printed.
    pub fn seen(&self) -> Option<(u8, &View)> {
        let at = self.current().filter(|_| !self.is_behind)?;
        Some((at, self.views[usize::from(at)].as_ref()?))
    }

    /// The code that tells what is on it.
    pub fn teller(&self) -> Option<Which> {
        let (_, view) = self.seen()?;
        Some(if matches!(view.sort, Sort::Widget | Sort::Panel) { Which::Drawing } else { Which::Screens })
    }

    pub(super) fn view_mut(&mut self, at: u8) -> Option<&mut View> {
        self.views.get_mut(usize::from(at))?.as_mut()
    }

    const fn changed(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }

    /// The module that shows the screens.
    fn dispatcher(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let gui = values.new_handle(Thing::Gui.id(), 0)?;
        let dispatcher = values.new_handle(Thing::Dispatcher.id(), 0)?;
        for (name, source) in [("navigation", Source::BEFORE), ("custom", Source::CUSTOM)] {
            let source = source.give(values)?;
            values.set(dispatcher, name, source)?;
        }
        values.set(gui, "viewDispatcher", dispatcher.into())?;
        self.dispatcher = Some(values.keep(dispatcher.into())?);
        Ok(gui.into())
    }

    pub(super) fn view(&self, at: u8) -> Result<&View, Fault> {
        self.views.get(usize::from(at)).and_then(Option::as_ref).ok_or(Refusal::NotAScreen.fault())
    }

    /// The things on a screen.
    pub(super) fn children(&self, values: &dyn Values, at: u8) -> Option<List> {
        values.read_as(values.kept(&self.view(at).ok()?.children))
    }

    fn fields(&self, values: &dyn Values, at: u8) -> Option<List> {
        values.read_as(values.kept(&self.view(at).ok()?.fields))
    }

    /// Gives the property at this place a value that is right for it.
    pub(super) fn put(&mut self, values: &mut dyn Values, at: u8, place: usize, value: Value) {
        if let Some(fields) = self.fields(values, at) {
            values.replace(fields, place, value);
        }
        self.has_changed(at);
    }

    /// How many bytes a screen asks for, and those that it begins with.
    pub(super) fn data<'v>(&self, values: &'v dyn Values, at: u8) -> (usize, &'v [u8]) {
        let count = self.field::<u32>(values, at, property!(Bytes.length));
        let data = self.field::<Bytes>(values, at, property!(Bytes.defaultData));
        (count.map_or(4, |count| count as usize).clamp(1, BYTES), data.map_or(&[], |data| values.bytes(data)))
    }

    /// Something on this one is another thing.
    pub(super) fn has_changed(&mut self, at: u8) {
        if self.current() == Some(at) {
            self.changed();
        }
    }

    fn switch(&mut self, values: &mut dyn Values, view: Value, time: u64) -> Result<(), Fault> {
        let at = values.handle(view, VIEW).ok_or(Refusal::NotAScreen.fault())? as u8;
        let kept = values.keep(view)?;
        if let Some((_, old)) = self.current.replace((at, kept)) {
            values.release(old);
        }
        let dispatcher = self.dispatcher.as_ref().and_then(|kept| values.read_as(values.kept(kept)));
        if let Some(dispatcher) = dispatcher {
            values.set(dispatcher, "currentView", view)?;
        }
        let is_popup = self.view(at)?.sort == Sort::Popup;
        let timeout =
            if is_popup { self.number(values, at, property!(Popup.timeout)).filter(|time| *time > 0.0) } else { None };
        self.due = timeout.map(|timeout| time + timeout as u64);
        self.is_held = false;
        self.changed();
        Ok(())
    }

    /// Has a picture from now on, whose bytes are in this buffer: one for each of its sizes, and its dots.
    pub fn loaded(&mut self, values: &mut dyn Values, picture: Value) -> Result<Value, Fault> {
        let (at, place) = self.pictures.room()?;
        *place = Some(values.keep(picture)?);
        values.new_handle(PICTURE, Image::Loaded(at).number()).map(Value::from)
    }

    // What the display needs.

    /// The property at this place.
    pub(super) fn field<T: Argument>(&self, values: &dyn Values, at: u8, place: usize) -> Option<T> {
        read(values, self.fields(values, at)?, place)
    }

    pub(super) fn number(&self, values: &dyn Values, at: u8, place: usize) -> Option<f64> {
        self.field(values, at, place)
    }

    pub(super) fn text<'v>(&self, values: &'v dyn Values, at: u8, place: usize) -> &'v [u8] {
        self.field::<Text>(values, at, place).map_or(b"", |text| values.text(text))
    }

    pub(super) fn written<const MOST: usize>(&self, values: &dyn Values, at: u8, place: usize) -> Written<MOST> {
        cut(self.text(values, at, place))
    }

    /// How many things there are on a screen.
    pub fn count(&self, values: &dyn Values, at: u8) -> usize {
        self.children(values, at).map_or(0, |children| values.length(children))
    }

    /// A thing that is more than a text, as the list of what it has.
    pub fn child(&self, values: &dyn Values, at: u8, row: usize) -> Option<List> {
        values.read_as(values.element(self.children(values, at)?, row))
    }

    pub fn size(&self, values: &dyn Values, image: Image) -> (i32, i32) {
        match image {
            Image::Ours { width, height, .. } => (width.into(), height.into()),
            Image::Loaded(at) => self.drawing(values, at).map_or((0, 0), |drawing| (drawing.width(), drawing.height())),
        }
    }

    fn drawing<'v>(&self, values: &'v dyn Values, at: u8) -> Option<Drawing<'v>> {
        let kept = self.pictures.get(usize::from(at))?.as_ref()?;
        let bytes = values.bytes(values.read_as(values.kept(kept))?);
        let [width, height, bits @ ..] = bytes else { return None };
        Drawing::of((*width).into(), (*height).into(), bits)
    }

    /// Gives each dark dot of a picture.
    pub fn dots(&self, values: &dyn Values, image: Image, lends: &Lends, dot: &mut dyn FnMut(i32, i32)) {
        match image {
            Image::Loaded(at) => {
                self.drawing(values, at).iter().flat_map(Drawing::dots).for_each(|(x, y)| dot(x, y));
            }
            Image::Ours { icon, width, height } => {
                let (width, height) = (i32::from(width), i32::from(height));
                // As large as whole dots make it, in the middle.
                let scale = (width.min(height) / Icon::SIZE).max(1);
                let (left, top) = ((width - scale * Icon::SIZE) / 2, (height - scale * Icon::SIZE) / 2);
                for (x, y) in (lends.icon)(icon).dots() {
                    for (right, down) in (0..scale * scale).map(|at| (at % scale, at / scale)) {
                        dot(left + scale * x + right, top + scale * y + down);
                    }
                }
            }
        }
    }

    /// The first line in sight, when there was not as much text as the person went down.
    pub fn stay(&mut self, at: u8, to: usize) {
        if let Some(view) = self.view_mut(at) {
            view.at = to;
        }
    }

    pub(super) fn go(&mut self, at: u8, to: usize) {
        self.stay(at, to);
        self.changed();
    }
}

pub fn image(values: &dyn Values, value: Value) -> Option<Image> {
    values.handle(value, PICTURE).map(Image::of)
}

/// What goes on while no code of the screens is there.
impl Screens {
    /// The next thing that the person did, for who listens to that screen.
    pub fn happened(&mut self) -> Option<(u8, What)> {
        let first = self.told[0].take()?;
        self.told.rotate_left(1);
        Some(first)
    }

    /// Takes a popup away whose time has come, and gives the time of the one that is there.
    pub fn passes(&mut self, now: u64) -> Option<u64> {
        if self.due.take_if(|due| *due <= now).is_some()
            && let Some(at) = self.current()
        {
            self.tell(at, What::Nothing);
        }
        self.due
    }

    /// No script reaches this screen or this picture any more.
    pub fn gone(&mut self, values: &mut dyn Values, class: ClassId, number: u32) {
        if class == VIEW {
            if let Some(view) = self.views.get_mut(number as usize).and_then(Option::take) {
                values.release(view.fields);
                values.release(view.children);
            }
        } else if class == PICTURE
            && let Image::Loaded(at) = Image::of(number)
            && let Some(picture) = self.pictures.get_mut(usize::from(at)).and_then(Option::take)
        {
            values.release(picture);
        }
    }

    /// Says that this happened on a screen, if there is room for it.
    pub(super) fn tell(&mut self, at: u8, what: What) -> bool {
        let place = self.told.iter_mut().find(|one| one.is_none());
        place.is_some_and(|place| place.replace((at, what)).is_none())
    }
}

impl Device for Gui {
    fn module(&mut self, name: &str, values: &mut dyn Values) -> Result<Value, Fault> {
        if name.is_empty() { self.dispatcher(values) } else { Ok(Thing::Picker.id().into()) }
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        job: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        match called.does(find)? {
            Call::SwitchTo => {
                let view: Object = values.argument(0)?;
                self.switch(values, view.into(), called.now)?;
            }
            Call::SendTo => {
                let order: OneOf<Order> = values.argument(0)?;
                self.is_behind = order.0 == Order::Back;
                self.changed();
            }
            Call::SendCustom => {
                let number: f64 = values.argument(0)?;
                let has_room = !called.is_full && self.tell(Source::CUSTOM.at, What::Number(number));
                return Ok(Value::bool(has_room).into());
            }
            Call::PickFile => {
                let (folder, files): (Text, Text) = (values.argument(0)?, values.argument(1)?);
                let (folder, files) = (cut(values.text(folder)), cut(values.text(files)));
                *job = Some(Job::Gui(Pick { folder, files }));
                return Ok(Reply::Later);
            }
        }
        Ok(Value::UNDEFINED.into())
    }
}
