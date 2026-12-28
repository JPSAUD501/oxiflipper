// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_design::{
    Act, Action, Animation, Axis, Bytes, Canvas, Content, Detail, Details, Dial, Dialing, Drawing, Ending, Face, Fact,
    Found, Frame, Graph, HEIGHT, Hold, Icon, Journey, LINE, Label, List, Marks, Message, Moment, Name, Pad, Page,
    Picture, Portrait, Progress, Question, ROW, Reached, Reading, Row, Scene, Scroll, Side, SideDoes, Tabs, Takes,
    Text, Turn, Value, View, WIDTH, within,
};

use crate::VERSION;
use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// The most of each that a screen can have here. An app with more ends as it writes it, and says so.
const MOST_ICONS: usize = 16;
const MOST_FACTS: usize = 48;
const MOST_ACTIONS: usize = 8;
/// The last place of a dial has two words, or there is none.
const DIAL_WORDS: usize = 2;
/// As many as the device has.
const MOST_PINS: usize = 18;
/// How many rows are in sight at once, at most: in portrait, with nothing else on the display.
const MOST_ROWS: usize = WIDTH / ROW as usize;
/// All the dots of the display.
const PICTURE: usize = WIDTH * HEIGHT / 8;

/// The place of an icon here is its number, so a new one goes to the end.
pub(crate) const ICONS: [Icon; 60] = [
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
    Icon::Computer,
    Icon::Phone,
    Icon::Devices,
    Icon::Mouse,
    Icon::Dolphin,
    Icon::Dark,
    Icon::Tools,
    Icon::Program,
    Icon::File,
    Icon::Disk,
    Icon::App,
    Icon::Battery,
    Icon::Fan,
    Icon::Projector,
];
/// How many of them each version has, from the first on. An older firmware does not know an icon that came later, so it has
/// to know that the app is too new for it.
pub(crate) const ICONS_OF: [usize; VERSION as usize] = [60];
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
    9 => Level(percent),
});
crosses_as!(Progress { 0 => Known(percent), 1 => Paused(percent), 2 => Unknown, 3 => Left(percent) });
crosses_as!(Act { 0 => Cheers, 1 => Misses, 2 => Balances(icon), 3 => Celebrates, 4 => Floats });
crosses_as!(Face { 0 => Happy, 1 => Calm, 2 => Angry });
crosses_whole!(Portrait { level, face });
crosses_as!(Scene {
    0 => SendsLight,
    1 => SeesLight,
    2 => Sends(icon),
    3 => Listens(icon, strength),
    4 => Searches,
    5 => Nears(icon),
    6 => Reads(icon),
    7 => Shows(icon),
    8 => Touches,
    9 => Opens,
    10 => Types,
    11 => Points,
    12 => Plugs,
    13 => Computer,
    14 => Looks,
    15 => Links(icon),
    16 => Copies,
    17 => Saves,
    18 => Deletes,
    19 => Unpacks,
    20 => CardIn,
    21 => CardOut,
    22 => Charges(percent),
    23 => Rings,
});
crosses_as!(Ending { 0 => Done, 1 => Failed, 2 => Stopped, 3 => Half });
crosses_as!(Hold { 0 => Card, 1 => Reader, 2 => Key, 3 => KeyReader });
crosses_whole!(Journey<'a> { heading, body, percent });
crosses_whole!(Fact<'a> { name, value, sideways });
crosses_whole!(Graph<'a> { number, unit, samples, threshold, marks });
crosses_as!(Axis<'a> { 0 => Adjust(words), 1 => Pair(one, other) });
crosses_whole!(Pad<'a> { vertical, horizontal, center, pressed });

/// How far into something, or how much of it there is. Nothing on a card is longer, and the sums of a page never go over.
struct Size(usize);

const LONGEST: usize = 1 << 30;

impl Crosses<'_> for Size {
    fn write(&self, to: &mut Writer<'_>) {
        if self.0 > LONGEST {
            return to.refuse();
        }
        to.put(self.0 as u32);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Some(from.take::<u32>()? as usize).filter(|size| *size <= LONGEST).map(Self).ok_or(Bad)
    }
}

impl Crosses<'_> for Marks {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(Size(self.every));
        to.put(Size(self.since));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let (Size(every), Size(since)) = (from.take()?, from.take()?);
        Ok(Self { every, since })
    }
}

impl<'a> Crosses<'a> for (u8, &'a str) {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
        to.put(self.1);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        Ok((from.take()?, from.take()?))
    }
}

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
        Self::of(width.into(), height.into(), from.take()?).ok_or(Bad)
    }
}

impl<'a> Crosses<'a> for Animation<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        let (Ok(width), Ok(height)) = (u8::try_from(self.width()), u8::try_from(self.height())) else {
            return to.refuse();
        };
        to.put(self.every());
        to.put(width);
        to.put(height);
        to.put(self.bits());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (every, width, height) = (from.take()?, from.take::<u8>()?, from.take::<u8>()?);
        Self::of(width.into(), height.into(), from.take()?, every).ok_or(Bad)
    }
}

/// What is in the place of the icon of a [`Row`], when it is not one of ours.
#[derive(Clone, Copy)]
enum Beside<'a> {
    Nothing,
    Still(Drawing<'a>),
    Moving(Animation<'a>),
}

crosses_as!(Beside<'a> { 0 => Nothing, 1 => Still(drawing), 2 => Moving(animation) });

impl<'a> Crosses<'a> for Side<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put::<u8>(match self.does() {
            SideDoes::Sends => 0,
            SideDoes::Repeats => 1,
            SideDoes::Shows => 2,
            SideDoes::Holds => 3,
        });
        to.put(self.is_bare());
        to.put(self.words());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let side = match from.take::<u8>()? {
            0 => Self::once,
            1 => Self::repeated,
            2 => Self::shows,
            3 => Self::held,
            _ => return Err(Bad),
        };
        let (is_bare, words) = (from.take()?, from.take()?);
        Ok(if is_bare { side(words).bare() } else { side(words) })
    }
}

fn put_row(to: &mut Writer<'_>, row: &Row<'_>) {
    to.put(row.is_action());
    to.put(row.name);
    to.put(row.action);
    to.put(row.held);
    to.put(row.icon);
    let moving = row.own_animation().map(Beside::Moving);
    to.put(moving.or(row.own_picture().copied().map(Beside::Still)).unwrap_or(Beside::Nothing));
    to.put(row.detail);
}

/// A [`Row`]. A picture is only lent to it, so that has a place of its own while the row is drawn.
struct Lined<'a> {
    row: Row<'a>,
    beside: Beside<'a>,
}

impl<'a> Lined<'a> {
    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (is_action, name, action) = (from.take()?, from.take::<Label<'_>>()?, from.take()?);
        let mut row = match action {
            Some(action) if is_action => Row::of(action),
            Some(action) => Row::new(name, action),
            None => Row::fact(name, ""),
        };
        (row.name, row.held, row.icon) = (name, from.take()?, from.take()?);
        let beside = from.take()?;
        Ok(Self { row: row.detail(from.take()?), beside })
    }

    fn row(&self) -> Row<'_> {
        match &self.beside {
            Beside::Nothing => self.row,
            Beside::Still(drawing) => self.row.picture(drawing),
            Beside::Moving(animation) => self.row.animation(*animation),
        }
    }
}

fn put_message(to: &mut Writer<'_>, message: &Message<'_>) {
    let mut put_icon = |kind: u8, icon: Icon| {
        to.put(kind);
        to.put(icon);
    };
    match message.picture {
        Picture::Icon(icon) => put_icon(0, icon),
        Picture::Emitting(icon) => put_icon(1, icon),
        Picture::Receiving(icon) => put_icon(2, icon),
        Picture::Dolphin => to.put::<u8>(3),
        Picture::Large(drawing) => {
            to.put::<u8>(4);
            to.put(*drawing);
        }
        Picture::Number(number) => {
            to.put::<u8>(5);
            to.put(number);
        }
        Picture::Pins(pins) => {
            to.put::<u8>(6);
            to.many(pins, MOST_PINS);
        }
        Picture::Moving(animation) => {
            to.put::<u8>(7);
            to.put(animation);
        }
        Picture::Portrait(portrait) => {
            to.put::<u8>(8);
            to.put(portrait);
        }
        Picture::Goes(scene) => {
            to.put::<u8>(9);
            to.put(scene);
        }
        Picture::Ended(ending, scene) => {
            to.put::<u8>(10);
            to.put(ending);
            to.put(scene);
        }
        Picture::Rings(time) => {
            to.put::<u8>(11);
            to.put(time);
        }
        Picture::Act(act) => {
            to.put::<u8>(12);
            to.put(act);
        }
        Picture::Hold(hold) => {
            to.put::<u8>(13);
            to.put(hold);
        }
        Picture::Holding(hold) => {
            to.put::<u8>(14);
            to.put(hold);
        }
    }
    to.put(message.heading);
    to.put(message.body);
    to.put(message.progress);
}

/// A [`Message`]. What is only lent to it has a place of its own while the message is drawn.
struct Told<'a> {
    picture: Shown<'a>,
    pins: [(u8, &'a str); MOST_PINS],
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
    Number(&'a str),
    /// So many of the pins beside it.
    Pins(usize),
    Moving(Animation<'a>),
    Portrait(Portrait),
    Goes(Scene),
    Ended(Ending, Scene),
    Rings(&'a str),
    Act(Act),
    Hold(Hold),
    Holding(Hold),
}

impl<'a> Told<'a> {
    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut pins = [(0, ""); MOST_PINS];
        let picture = match from.take::<u8>()? {
            0 => Shown::Icon(from.take()?),
            1 => Shown::Emitting(from.take()?),
            2 => Shown::Receiving(from.take()?),
            3 => Shown::Dolphin,
            4 => Shown::Large(from.take()?),
            5 => Shown::Number(from.take()?),
            6 => Shown::Pins(from.many(&mut pins)?.len()),
            7 => Shown::Moving(from.take()?),
            8 => Shown::Portrait(from.take()?),
            9 => Shown::Goes(from.take()?),
            10 => Shown::Ended(from.take()?, from.take()?),
            11 => Shown::Rings(from.take()?),
            12 => Shown::Act(from.take()?),
            13 => Shown::Hold(from.take()?),
            14 => Shown::Holding(from.take()?),
            _ => return Err(Bad),
        };
        Ok(Self { picture, pins, heading: from.take()?, body: from.take()?, progress: from.take()? })
    }

    fn message(&self) -> Message<'_> {
        let picture = match &self.picture {
            Shown::Icon(icon) => Picture::Icon(*icon),
            Shown::Emitting(icon) => Picture::Emitting(*icon),
            Shown::Receiving(icon) => Picture::Receiving(*icon),
            Shown::Dolphin => Picture::Dolphin,
            Shown::Large(drawing) => Picture::Large(drawing),
            Shown::Number(number) => Picture::Number(number),
            Shown::Pins(count) => Picture::Pins(&self.pins[..*count]),
            Shown::Moving(animation) => Picture::Moving(*animation),
            Shown::Portrait(portrait) => Picture::Portrait(*portrait),
            Shown::Goes(scene) => Picture::Goes(*scene),
            Shown::Ended(ending, scene) => Picture::Ended(*ending, *scene),
            Shown::Rings(time) => Picture::Rings(time),
            Shown::Act(act) => Picture::Act(*act),
            Shown::Hold(hold) => Picture::Hold(*hold),
            Shown::Holding(hold) => Picture::Holding(*hold),
        };
        Message { picture, heading: self.heading, body: self.body, progress: self.progress }
    }
}

/// The bytes of a [`Reading::Bytes`] that a picture could show, once what the person pressed counts and whichever way the
/// device is held. The others stay with the app, as the rows of a list do.
fn bytes_near(count: usize, reached: Reached) -> Range<usize> {
    /// The most lines of a page, the most bytes of one, and the most bytes in sight.
    const LINES: usize = WIDTH / LINE as usize;
    const ACROSS: usize = 8;
    const SIGHT: usize = WIDTH * HEIGHT / (LINE * LINE) as usize;
    let place = if reached.at.0 == 0 { 0 } else { reached.at.1.min(count) };
    let goes = |way: i32| {
        let lines = |by: i32| usize::try_from(by.saturating_mul(way)).unwrap_or(0);
        (lines(reached.steps) + lines(reached.pages) * LINES) * ACROSS
    };
    let start = place.saturating_sub(SIGHT + goes(-1)) / ACROSS * ACROSS;
    start..count.min(place + SIGHT + ACROSS + goes(1))
}

/// How many bytes are on a line, which is what has a name.
const fn across(turn: Turn) -> usize {
    if let Turn::Portrait = turn { 4 } else { 8 }
}

fn put_bytes(to: &mut Writer<'_>, bytes: &Bytes<'_>, scroll: &Scroll, turn: Turn) {
    let near = bytes_near(bytes.count, scroll.reached());
    to.put(Size(bytes.count));
    to.put(Size(near.start));
    put_count(to, near.len());
    for at in near.clone() {
        to.put((bytes.byte)(at).unwrap_or(0));
    }
    for start in near.clone().step_by(8) {
        let is_known = |at: &usize| near.contains(&(start + at)) && (bytes.byte)(start + at).is_some();
        to.put((0..8).filter(is_known).fold(0_u8, |known, at| known | 1 << at));
    }
    to.put(bytes.name.is_some());
    if let Some(name) = bytes.name {
        let across = across(turn);
        to.put(across as u8);
        near.step_by(across).for_each(|from| to.put(name(from).as_str()));
    }
}

/// [`Bytes`], as far as they are here.
struct Near<'a> {
    count: usize,
    first: usize,
    bytes: &'a [u8],
    /// A bit for each, and one that was not read has none.
    known: &'a [u8],
    /// How many bytes each name is for, and all of them.
    names: Option<(usize, Reader<'a>)>,
}

impl<'a> Near<'a> {
    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let (Size(count), Size(first), here) = (from.take()?, from.take()?, take_count(from)?);
        let (bytes, known) = (from.raw(here)?, from.raw(here.div_ceil(8))?);
        let names = if from.take()? {
            let across = usize::from(from.take::<u8>()?);
            if !matches!(across, 4 | 8) {
                return Err(Bad);
            }
            let names = from.clone();
            for _ in 0..here.div_ceil(across) {
                from.take::<&str>()?;
            }
            Some((across, names))
        } else {
            None
        };
        Ok(Self { count, first, bytes, known, names })
    }

    fn byte(&self, at: usize) -> Option<u8> {
        let at = at.checked_sub(self.first)?;
        let is_known = self.known.get(at / 8)? & 1 << (at % 8) != 0;
        self.bytes.get(at).copied().filter(|_| is_known)
    }

    /// The device was turned, and the app did not say its screen again yet: such a line has no name for a moment.
    fn name(&self, from: usize) -> Text<8> {
        let name = self.names.as_ref().and_then(|(across, names)| {
            let at = from.checked_sub(self.first)?;
            if at >= self.bytes.len() || at % across != 0 {
                return None;
            }
            let mut names = names.clone();
            (0..=at / across).fold(None, |_, _| names.take::<&str>().ok())
        });
        Text::from_format(format_args!("{}", name.unwrap_or("")))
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
    to.put(list.empty.is_some());
    if let Some(message) = &list.empty {
        put_message(to, message);
    }
    let rows = in_sight(list.selected, list.count);
    put_count(to, rows.start);
    put_count(to, rows.len());
    for at in rows {
        let mut count = 0;
        (list.row)(at, &mut |row| {
            put_row(to, &row);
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

/// Writes a screen as it is now. The bar with the time and the keyboards are the firmware's, so a view with one of them does
/// not cross. Nor does one with a note, which these bytes have no place for.
pub(crate) fn put_view(to: &mut Writer<'_>, view: &View<'_>, turn: Turn, now: u32) {
    if view.status.is_some() || view.note.is_some() {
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
    to.put(view.left);
    to.put(view.held);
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
        Content::Keyboard { .. } | Content::Typewriter { .. } => return to.refuse(),
    };
    to.put(kind);
    match view.content {
        Content::List(list) | Content::Menu(list) => put_list(to, &list),
        Content::Message(message) | Content::Invite(message) => put_message(to, &message),
        Content::Journey(journey) => to.put(journey),
        Content::Loading(words) => to.put(words),
        Content::Question(Question { icon, thing, words, by, answers, selected }) => {
            to.put(icon);
            to.put(thing.0);
            to.put(words);
            to.put(by);
            put_count(to, selected);
            to.many(answers, MOST_ACTIONS);
        }
        Content::Found(Found { icon, thing, actions, selected }) => {
            to.put(icon);
            to.put(thing.0);
            put_count(to, selected);
            to.many(actions, MOST_ACTIONS);
        }
        Content::Pad(pad) => to.put(pad),
        Content::Value(Value { number, facts, state, is_off, sends, pressed }) => {
            to.put(number);
            to.put(state);
            to.put(is_off);
            to.put(sends);
            to.put(pressed);
            to.many(facts, MOST_FACTS);
        }
        Content::Dial(Dialing { dial, unit, note }) => {
            to.put(dial.text());
            to.many(dial.words().as_ref().map_or(&[][..], |words| words), DIAL_WORDS);
            put_count(to, dial.selected());
            put_count(to, dial.at());
            to.put(unit);
            to.put(note);
        }
        Content::Details(Details { facts, .. }) => to.many(facts, MOST_FACTS),
        Content::Page(Page { reading, scroll, notes, before, after, mark, state }) => {
            to.put(notes);
            to.put(Size(before));
            to.put(Size(after));
            to.put(mark.map(Size));
            to.put(state);
            match reading {
                Reading::Words(text) => {
                    to.put::<u8>(0);
                    to.put(text);
                }
                Reading::Columns(text) => {
                    to.put::<u8>(1);
                    to.put(text);
                }
                Reading::Bytes(bytes) => {
                    to.put::<u8>(2);
                    put_bytes(to, &bytes, scroll, turn);
                }
            }
        }
        Content::Graph(graph) => to.put(graph),
        Content::Drawing(draw) => {
            let mut frame = Frame::new();
            draw(&mut Canvas::new(&mut frame, turn, Moment { now, ..Moment::default() }));
            frame.strips().for_each(|strip| to.raw(strip));
            to.raw(&frame.kept());
        }
        Content::Keyboard { .. } | Content::Typewriter { .. } => {}
    }
}

/// Does this in a call of its own. The stack is small, and the compiler would give one function the room of all kinds of
/// screens at once.
#[inline(never)]
fn apart<T>(work: impl FnOnce() -> T) -> T {
    work()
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
    let (action, back, more) = (from.take()?, from.take()?, from.take()?);
    let (right, left, held) = (from.take()?, from.take()?, from.take()?);
    let mut show = |from: &Reader<'_>, content: Content<'_>| {
        from.clone().finish()?;
        show(&View { tabs, action, back, more, right, left, held, ..View::new(title, content) });
        Ok(())
    };
    match from.take::<u8>()? {
        kind @ (0 | 1) => apart(|| {
            let listed = Listed::read(from)?;
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| listed.show(at, show);
            let empty = listed.empty.as_ref().map(Told::message);
            let list = List { count: listed.count, selected: listed.selected, row: &row, empty };
            show(from, if kind == 0 { Content::List(list) } else { Content::Menu(list) })
        }),
        kind @ (2 | 3) => apart(|| {
            let told = Told::read(from)?;
            let message = told.message();
            show(from, if kind == 2 { Content::Message(message) } else { Content::Invite(message) })
        }),
        4 => {
            let journey = from.take()?;
            show(from, Content::Journey(journey))
        }
        5 => {
            let words = from.take()?;
            show(from, Content::Loading(words))
        }
        6 => apart(|| {
            let (icon, thing, words, by) = (from.take()?, Name(from.take()?), from.take()?, from.take()?);
            let (selected, mut answers) = (take_count(from)?, [Action::press(""); MOST_ACTIONS]);
            let answers = from.many(&mut answers)?;
            show(from, Content::Question(Question { icon, thing, words, by, answers, selected }))
        }),
        7 => apart(|| {
            let (icon, thing) = (from.take()?, Name(from.take()?));
            let (selected, mut actions) = (take_count(from)?, [Action::press(""); MOST_ACTIONS]);
            let actions = from.many(&mut actions)?;
            show(from, Content::Found(Found { icon, thing, actions, selected }))
        }),
        8 => {
            let pad = from.take()?;
            show(from, Content::Pad(pad))
        }
        9 => apart(|| {
            let (number, state, is_off) = (from.take()?, from.take()?, from.take()?);
            let (sends, pressed) = (from.take()?, from.take()?);
            let mut facts = [Fact::new("", ""); MOST_FACTS];
            let facts = from.many(&mut facts)?;
            show(from, Content::Value(Value { number, facts, state, is_off, sends, pressed }))
        }),
        10 => apart(|| {
            let (text, mut words) = (from.take()?, [""; DIAL_WORDS]);
            let words = from.many(&mut words)?;
            let (selected, at) = (take_count(from)?, take_count(from)?);
            let dial = match words {
                [] => Dial::new(text),
                [one, other] => Dial::new(text).with_words(&[one, other], selected),
                [_] | [_, _, _, ..] => return Err(Bad),
            };
            let dial = dial.on(at).ok_or(Bad)?;
            let (unit, note) = (from.take()?, from.take()?);
            show(from, Content::Dial(Dialing { dial: &dial, unit, note }))
        }),
        11 => apart(|| {
            let mut facts = [Fact::new("", ""); MOST_FACTS];
            let facts = from.many(&mut facts)?;
            show(from, Content::Details(Details { facts, scroll }))
        }),
        12 => apart(|| {
            let (notes, Size(before), Size(after)) = (from.take()?, from.take()?, from.take()?);
            let (mark, state) = (from.take::<Option<Size>>()?.map(|Size(mark)| mark), from.take()?);
            let (near, byte, name);
            let reading = match from.take::<u8>()? {
                0 => Reading::Words(from.take()?),
                1 => Reading::Columns(from.take()?),
                2 => {
                    near = Near::read(from)?;
                    byte = |at: usize| near.byte(at);
                    name = |from: usize| near.name(from);
                    let name = near.names.is_some().then_some(&name as &dyn Fn(usize) -> Text<8>);
                    Reading::Bytes(Bytes { count: near.count, byte: &byte, name })
                }
                _ => return Err(Bad),
            };
            show(from, Content::Page(Page { reading, scroll, notes, before, after, mark, state }))
        }),
        13 => {
            let graph = from.take()?;
            show(from, Content::Graph(graph))
        }
        14 => {
            let dots: &[u8; PICTURE] = from.raw(PICTURE)?.try_into().map_err(|_| Bad)?;
            let kept = from.raw(4)?.try_into().map_err(|_| Bad)?;
            show(from, Content::Drawing(&|canvas| canvas.copy(dots, kept)))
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
        let (count, selected, empty) = (take_count(from)?, take_count(from)?, from.take::<bool>()?);
        let empty = empty.then(|| Told::read(from)).transpose()?;
        let (first, given) = (take_count(from)?, take_count(from)?);
        if in_sight(selected, count) != (first..first.saturating_add(given)) {
            return Err(Bad);
        }
        let rows = from.clone();
        for _ in 0..given {
            Lined::read(from)?;
        }
        Ok(Self { count, selected, empty, first, rows })
    }

    /// All of them were read before, and only those that are in sight are asked for.
    fn show(&self, at: usize, show: &mut dyn FnMut(Row<'_>)) {
        let mut rows = self.rows.clone();
        let lined = (self.first..=at).fold(None, |_, _| Lined::read(&mut rows).ok());
        show(lined.as_ref().map_or(Row::fact("", ""), Lined::row));
    }
}
