// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_design::{
    Action, Axis, Canvas, Content, Detail, Details, Dial, Dialing, Does, Drawing, Fact, Found, Frame, Graph, HEIGHT,
    Icon, Journey, Key, Label, List, Message, Moment, Name, Pad, Page, Picture, Progress, Question, ROW, Row, Scroll,
    Side, Tabs, Takes, Turn, Value, View, WIDTH, within,
};

use crate::VERSION;
use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// The most of each that a screen can have here. An app with more ends as it writes it, and says so.
const MOST_ICONS: usize = 16;
const MOST_FACTS: usize = 48;
const MOST_ACTIONS: usize = 8;
/// How many rows are in sight at once, at most: in portrait, with nothing else on the display.
const MOST_ROWS: usize = WIDTH / ROW as usize;
/// All the dots of the display.
const PICTURE: usize = WIDTH * HEIGHT / 8;

/// The place of an icon here is its number, so a new one goes to the end.
pub(crate) const ICONS: [Icon; 46] = [
    Icon::Star,
    Icon::Read,
    Icon::All,
    Icon::Gate,
    Icon::Door,
    Icon::Power,
    Icon::House,
    Icon::Car,
    Icon::Radio,
    Icon::Remote,
    Icon::Tv,
    Icon::Air,
    Icon::Light,
    Icon::Card,
    Icon::Badge,
    Icon::Fob,
    Icon::Key,
    Icon::Contact,
    Icon::Shield,
    Icon::Usb,
    Icon::Keyboard,
    Icon::Pins,
    Icon::Bluetooth,
    Icon::SdCard,
    Icon::Mod,
    Icon::Game,
    Icon::Folder,
    Icon::Settings,
    Icon::Globe,
    Icon::Clock,
    Icon::Lock,
    Icon::Turn,
    Icon::Sound,
    Icon::Mute,
    Icon::Update,
    Icon::Info,
    Icon::Warning,
    Icon::Check,
    Icon::Cross,
    Icon::Plus,
    Icon::Pencil,
    Icon::Move,
    Icon::Trash,
    Icon::Eye,
    Icon::Play,
    Icon::Stop,
];
/// How many of them each version has, from the first on. An older firmware does not know an icon that came later, so it has
/// to know that the app is too new for it.
pub(crate) const ICONS_OF: [usize; VERSION as usize] = [46];
const _: () = {
    assert!(ICONS.len() == Icon::ALL.len(), "a new icon goes to the end of `ICONS` too");
    assert!(ICONS.len() == ICONS_OF[ICONS_OF.len() - 1], "a new icon is a new version of the calls");
};

crosses_as!(Takes { 0 => Press, 1 => Hold, 2 => Down });
crosses_whole!(Action<'a> { label, takes, sends, commits });
crosses_as!(Detail<'a> {
    0 => None,
    1 => Text(text),
    2 => News(text),
    3 => Choice(text),
    4 => Switch(is_on),
    5 => Chosen(is_chosen),
    6 => More,
    7 => Carried,
    8 => Strength(level),
});
crosses_as!(Progress { 0 => Known(percent), 1 => Paused(percent), 2 => Unknown });
crosses_whole!(Journey<'a> { heading, body, percent });
crosses_whole!(Fact<'a> { name, value, sideways });
crosses_whole!(Graph<'a> { number, unit, samples, threshold });
crosses_as!(Axis<'a> { 0 => Adjust(words), 1 => Pair(one, other) });
crosses_whole!(Pad<'a> { vertical, horizontal, center, pressed });

impl Crosses<'_> for Icon {
    fn write(&self, to: &mut Writer<'_>) {
        match ICONS.iter().position(|icon| icon == self) {
            Some(at) => to.put(at as u8),
            None => to.refuse(),
        }
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        ICONS.get(usize::from(from.take::<u8>()?)).copied().ok_or(Bad)
    }
}

impl<'a> Crosses<'a> for Label<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.is_name());
        to.put(self.text());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (is_name, text) = (from.take()?, from.take()?);
        Ok(if is_name { Name(text).into() } else { text.into() })
    }
}

impl<'a> Crosses<'a> for Drawing<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        let (Ok(width), Ok(height)) = (u8::try_from(self.width()), u8::try_from(self.height())) else {
            return to.refuse();
        };
        to.put(width);
        to.put(height);
        to.put(self.bits());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (width, height) = (from.take::<u8>()?, from.take::<u8>()?);
        Self::packed(width.into(), height.into(), from.take()?).ok_or(Bad)
    }
}

impl<'a> Crosses<'a> for Side<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put::<u8>(match self.does() {
            Does::Sends => 0,
            Does::Repeats => 1,
            Does::Shows => 2,
        });
        to.put(self.words());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let side = match from.take::<u8>()? {
            0 => Self::once,
            1 => Self::repeated,
            2 => Self::shows,
            _ => return Err(Bad),
        };
        Ok(side(from.take()?))
    }
}

impl<'a> Crosses<'a> for Row<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.is_action());
        to.put(self.name);
        to.put(self.action);
        to.put(self.icon);
        to.put(self.detail);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (is_action, name, action) = (from.take()?, from.take::<Label<'_>>()?, from.take()?);
        let mut row = match action {
            Some(action) if is_action => Self::of(action),
            Some(action) => Self::new(name, action),
            None => Self::fact(name, ""),
        };
        (row.name, row.icon, row.detail) = (name, from.take()?, from.take()?);
        Ok(row)
    }
}

/// A [`Message`]. A large picture is lent to it, so that needs a place of its own while the message is drawn.
struct Told<'a> {
    picture: Shown<'a>,
    heading: &'a str,
    body: &'a str,
    progress: Option<Progress>,
}

/// A [`Picture`].
#[derive(Clone, Copy)]
enum Shown<'a> {
    Icon(Icon),
    Emitting(Icon),
    Receiving(Icon),
    Dolphin,
    Large(Drawing<'a>),
}

crosses_as!(Shown<'a> { 0 => Icon(icon), 1 => Emitting(icon), 2 => Receiving(icon), 3 => Dolphin, 4 => Large(drawing) });

crosses_whole!(Told<'a> { picture, heading, body, progress });

impl<'a> From<Message<'a>> for Told<'a> {
    fn from(Message { picture, heading, body, progress }: Message<'a>) -> Self {
        let picture = match picture {
            Picture::Icon(icon) => Shown::Icon(icon),
            Picture::Emitting(icon) => Shown::Emitting(icon),
            Picture::Receiving(icon) => Shown::Receiving(icon),
            Picture::Dolphin => Shown::Dolphin,
            Picture::Large(drawing) => Shown::Large(*drawing),
        };
        Self { picture, heading, body, progress }
    }
}

impl Told<'_> {
    fn message(&self) -> Message<'_> {
        let picture = match &self.picture {
            Shown::Icon(icon) => Picture::Icon(*icon),
            Shown::Emitting(icon) => Picture::Emitting(*icon),
            Shown::Receiving(icon) => Picture::Receiving(*icon),
            Shown::Dolphin => Picture::Dolphin,
            Shown::Large(drawing) => Picture::Large(drawing),
        };
        Message { picture, heading: self.heading, body: self.body, progress: self.progress }
    }
}

/// The rows that a picture could show, whatever room they have and whichever way the device is held. The others stay with
/// the app: it says its screen again whenever another row is selected.
fn in_sight(selected: usize, count: usize) -> Range<usize> {
    let places = (1..=MOST_ROWS).map(|rows| {
        // As a list does when it is drawn.
        let first = within(selected, count).saturating_sub(rows / 2).min(count.saturating_sub(rows));
        first..count.min(first + rows)
    });
    places.reduce(|all, place| all.start.min(place.start)..all.end.max(place.end)).unwrap_or(0..0)
}

fn put_count(to: &mut Writer<'_>, count: usize) {
    match u16::try_from(count) {
        Ok(count) => to.put(count),
        Err(_) => to.refuse(),
    }
}

fn take_count(from: &mut Reader<'_>) -> Result<usize, Bad> {
    Ok(from.take::<u16>()?.into())
}

fn put_list(to: &mut Writer<'_>, list: &List<'_>) {
    put_count(to, list.count);
    put_count(to, list.selected);
    to.put(list.empty.map(Told::from));
    let rows = in_sight(list.selected, list.count);
    put_count(to, rows.start);
    put_count(to, rows.len());
    for at in rows {
        let mut count = 0;
        (list.row)(at, &mut |row| {
            row.write(to);
            count += 1;
        });
        if count != 1 {
            to.refuse();
        }
    }
}

/// How far into this screen the person is, when it is longer than the display.
pub(crate) const fn scroll_of<'a>(view: &View<'a>) -> Option<&'a Scroll> {
    match view.content {
        Content::Details(Details { scroll, .. }) | Content::Page(Page { scroll, .. }) => Some(scroll),
        _ => None,
    }
}

/// Writes a screen as it is now. The bar with the time and the keyboard are the firmware's, so a view with one of them does
/// not cross.
pub(crate) fn put_view(to: &mut Writer<'_>, view: &View<'_>, turn: Turn, now: u32) {
    if view.status.is_some() {
        to.refuse();
    }
    to.put(view.title);
    to.put(view.tabs.is_some());
    if let Some(tabs) = view.tabs {
        to.many(tabs.icons, MOST_ICONS);
        put_count(to, tabs.selected);
    }
    to.put(view.action);
    to.put(view.back);
    to.put(view.more);
    to.put(view.right);
    let kind: u8 = match view.content {
        Content::List(_) => 0,
        Content::Menu(_) => 1,
        Content::Message(_) => 2,
        Content::Invite(_) => 3,
        Content::Journey(_) => 4,
        Content::Loading(_) => 5,
        Content::Question(_) => 6,
        Content::Found(_) => 7,
        Content::Pad(_) => 8,
        Content::Value(_) => 9,
        Content::Dial(_) => 10,
        Content::Details(_) => 11,
        Content::Page(_) => 12,
        Content::Graph(_) => 13,
        Content::Drawing(_) => 14,
        Content::Keyboard { .. } => return to.refuse(),
    };
    to.put(kind);
    match view.content {
        Content::List(list) | Content::Menu(list) => put_list(to, &list),
        Content::Message(message) | Content::Invite(message) => to.put(Told::from(message)),
        Content::Journey(journey) => to.put(journey),
        Content::Loading(words) => to.put(words),
        Content::Question(Question { icon, thing, answers: actions, selected })
        | Content::Found(Found { icon, thing, actions, selected }) => {
            to.put(icon);
            to.put(thing.0);
            put_count(to, selected);
            to.many(actions, MOST_ACTIONS);
        }
        Content::Pad(pad) => to.put(pad),
        Content::Value(Value { number, facts, state, sends, pressed }) => {
            to.put(number);
            to.put(state);
            to.put(sends);
            to.put(pressed);
            to.many(facts, MOST_FACTS);
        }
        Content::Dial(Dialing { dial, unit, note }) => {
            to.put(dial.text());
            put_count(to, dial.at());
            to.put(unit);
            to.put(note);
        }
        Content::Details(Details { facts, .. }) => to.many(facts, MOST_FACTS),
        Content::Page(Page { text, .. }) => to.put(text),
        Content::Graph(graph) => to.put(graph),
        Content::Drawing(draw) => {
            let mut frame = Frame::new();
            draw(&mut Canvas::new(&mut frame, turn, Moment { now, ..Moment::default() }));
            frame.strips().for_each(|strip| to.raw(strip));
        }
        Content::Keyboard { .. } => {}
    }
}

/// Gives the screen that these bytes are to whoever draws it. All of them are looked at first, so when it is no screen
/// nothing is given.
///
/// `scroll` is how far into a page or into details the person is: see [`Said::reached`](crate::Said::reached).
pub fn show(bytes: &[u8], scroll: &Scroll, show: &mut dyn FnMut(&View<'_>)) -> Result<(), Bad> {
    let mut from = Reader::new(bytes);
    let from = &mut from;
    let title: Label<'_> = from.take()?;
    let mut icons = [Icon::Star; MOST_ICONS];
    let tabs = if from.take()? {
        let icons = from.many(&mut icons)?;
        Some(Tabs { icons, selected: take_count(from)? })
    } else {
        None
    };
    let (action, back, more, right) = (from.take()?, from.take()?, from.take()?, from.take()?);
    let mut show = |from: &Reader<'_>, content| {
        from.clone().finish()?;
        show(&View { title, tabs, status: None, content, action, back, more, right });
        Ok(())
    };
    match from.take::<u8>()? {
        kind @ (0 | 1) => {
            let listed = Listed::read(from)?;
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| show(listed.row(at));
            let empty = listed.empty.as_ref().map(Told::message);
            let list = List { count: listed.count, selected: listed.selected, row: &row, empty };
            show(from, if kind == 0 { Content::List(list) } else { Content::Menu(list) })
        }
        kind @ (2 | 3) => {
            let told: Told<'_> = from.take()?;
            let message = told.message();
            show(from, if kind == 2 { Content::Message(message) } else { Content::Invite(message) })
        }
        4 => {
            let journey = from.take()?;
            show(from, Content::Journey(journey))
        }
        5 => {
            let words = from.take()?;
            show(from, Content::Loading(words))
        }
        kind @ (6 | 7) => {
            let (icon, thing, selected) = (from.take()?, Name(from.take()?), take_count(from)?);
            let mut actions = [Action::press(""); MOST_ACTIONS];
            let actions = from.many(&mut actions)?;
            let content = if kind == 6 {
                Content::Question(Question { icon, thing, answers: actions, selected })
            } else {
                Content::Found(Found { icon, thing, actions, selected })
            };
            show(from, content)
        }
        8 => {
            let pad = from.take()?;
            show(from, Content::Pad(pad))
        }
        9 => {
            let (number, state, sends, pressed) = (from.take()?, from.take()?, from.take()?, from.take()?);
            let mut facts = [Fact::new("", ""); MOST_FACTS];
            let facts = from.many(&mut facts)?;
            show(from, Content::Value(Value { number, facts, state, sends, pressed }))
        }
        10 => {
            let mut dial = Dial::new(from.take()?);
            let at = take_count(from)?;
            while dial.at() < at {
                let before = dial.at();
                dial.press(Key::Right);
                if dial.at() == before {
                    return Err(Bad);
                }
            }
            let (unit, note) = (from.take()?, from.take()?);
            show(from, Content::Dial(Dialing { dial: &dial, unit, note }))
        }
        11 => {
            let mut facts = [Fact::new("", ""); MOST_FACTS];
            let facts = from.many(&mut facts)?;
            show(from, Content::Details(Details { facts, scroll }))
        }
        12 => {
            let text = from.take()?;
            show(from, Content::Page(Page { text, scroll }))
        }
        13 => {
            let graph = from.take()?;
            show(from, Content::Graph(graph))
        }
        14 => {
            let dots: &[u8; PICTURE] = from.raw(PICTURE)?.try_into().map_err(|_| Bad)?;
            show(from, Content::Drawing(&|canvas| canvas.copy(dots)))
        }
        _ => Err(Bad),
    }
}

/// A [`List`], with the rows that are in sight.
struct Listed<'a> {
    count: usize,
    selected: usize,
    empty: Option<Told<'a>>,
    first: usize,
    rows: Reader<'a>,
}

impl<'a> Listed<'a> {
    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (count, selected, empty) = (take_count(from)?, take_count(from)?, from.take()?);
        let (first, given) = (take_count(from)?, take_count(from)?);
        if in_sight(selected, count) != (first..first.saturating_add(given)) {
            return Err(Bad);
        }
        let rows = from.clone();
        for _ in 0..given {
            from.take::<Row<'_>>()?;
        }
        Ok(Self { count, selected, empty, first, rows })
    }

    fn row(&self, at: usize) -> Row<'_> {
        let mut rows = self.rows.clone();
        let mut row = Row::fact("", "");
        for _ in self.first..=at {
            // All of them were read before, and only those that are in sight are asked for.
            row = rows.take().unwrap_or(row);
        }
        row
    }
}
