// SPDX-License-Identifier: GPL-3.0-only

//! What is seen while something goes on, and how it ends. A screen says what goes on and never how that looks: the
//! drawing of each is here, one for each kind of thing, and all of them end in the same few ways.
//!
//! What waves, and what goes on for as long as the device is at work, follows the clock of the device. So it does not
//! begin again when more of a card was read or another remote was heard. What only shows the person what to do is done
//! three times and rests.

mod air;
mod desk;
mod ends;
mod files;
mod near;
mod power;
mod stage;

use crate::{
    Icon,
    canvas::{Area, Canvas, Motion},
    message::{Progress, Scale},
    motion::{FRAME, STEP},
};
use stage::Stage;

/// What goes on. How far it is comes from the [`Progress`] of the message that it is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    /// A remote sends light.
    SendsLight,
    /// A remote is to be pointed here.
    SeesLight,
    /// A radio sends, for this thing.
    Sends(Icon),
    /// A radio listens, and this is how strong what it hears is: from 0, for nothing, to 4, as in
    /// [`Detail::Strength`](crate::Detail::Strength).
    Listens(Icon, u8),
    /// It goes through many places or channels, and looks for something there.
    Searches,
    /// A card, a badge or a tag is to come near.
    Nears(Icon),
    /// It is there, and is read or written part by part.
    Reads(Icon),
    /// The device is the card, and a reader reads it.
    Shows(Icon),
    /// A round key is to touch its contact.
    Touches,
    /// The device is the key that touches it.
    Opens,
    /// It types on a computer.
    Types,
    /// It moves the pointer there.
    Points,
    /// A cable is to go in.
    Plugs,
    /// A computer is there, and has not answered yet.
    Computer,
    /// Bluetooth looks for a phone or a computer.
    Looks,
    /// It found this one, and the two talk.
    Links(Icon),
    /// Files go to another place, and stay where they were.
    Copies,
    /// Something new is kept.
    Saves,
    /// It goes into the trash.
    Deletes,
    /// Many files come out of one.
    Unpacks,
    /// The SD card is to go in.
    CardIn,
    /// It can be taken out.
    CardOut,
    /// The battery fills. This much is in it, from 0 to 100.
    Charges(u8),
    /// The time that the person set has come.
    Rings,
}

/// How something ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    Done,
    Failed,
    /// The person stopped it.
    Stopped,
    /// Some of it is there: a part of a card, five files out of eight.
    Half,
}

/// What the last pictures showed, so that the next one comes out of them. Each [`Frame`](crate::Frame) has it for the
/// next [`Moment`](crate::Moment): see [`Frame::past`](crate::Frame::past).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Past {
    now: Option<Act>,
    /// The scene that this came out of.
    before: Option<Scene>,
    /// When it began, by the clock of the device. The age of the screen begins again when a key goes to another row, and
    /// nobody has to see an end come twice.
    began: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Goes(Scene),
    Ended(Ending),
    /// Something was found, and the person decides what to do with it.
    Found,
}

impl Past {
    pub const NOTHING: Self = Self { now: None, before: None, began: 0 };

    /// The same after a picture with this on it. `came` is when its screen did.
    fn then(self, act: Act, now: u32, came: u32) -> Self {
        match self.now {
            Some(before) if before == act => self,
            Some(Act::Goes(scene)) => Self { now: Some(act), before: Some(scene), began: now },
            Some(_) => Self { now: Some(act), before: None, began: now },
            None => Self { now: Some(act), before: None, began: came },
        }
    }

    /// What came with this picture waits for so long, until the picture is there.
    pub(crate) const fn wait(&mut self, now: u32, time: u32) {
        if self.began == now {
            self.began = now.wrapping_add(time);
        }
    }

    /// How long ago it began. It may not have begun yet.
    const fn age(self, now: u32) -> u32 {
        let age = now.wrapping_sub(self.began);
        if age > u32::MAX / 2 { 0 } else { age }
    }
}

/// How long the hands of a person need to see what to do, and how often they are shown it.
const GESTURE: u32 = 1_800;
const TIMES: u32 = 3;
/// With less motion a scene goes on in steps this long, and a third as fast. It has to go on: what stands still while
/// the device is at work looks like one that hangs.
const SLOW: u32 = 3 * STEP;
/// By now all is there that comes once.
const LATE: u32 = 60_000;

/// The time as a scene sees it.
#[derive(Clone, Copy)]
struct Time {
    /// Since the screen came, for what begins with it.
    age: u32,
    /// Of the device, for what only goes on.
    now: u32,
}

impl Time {
    /// The same picture each time that somebody looks.
    const REST: Self = Self { age: LATE, now: 0 };

    fn of(canvas: &Canvas<'_>) -> Self {
        let moment = canvas.moment();
        match moment.motion {
            // Whoever reads all at once is a program.
            _ if moment.reads_all => Self::REST,
            Motion::Full => Self { age: moment.age, now: moment.now },
            Motion::Less => Self { age: LATE, now: moment.now / SLOW * STEP },
        }
    }

    const fn rests(self) -> bool {
        self.age >= LATE
    }

    /// The same for something that is over at its end.
    fn since(canvas: &Canvas<'_>, seen: Past) -> u32 {
        let time = Self::of(canvas);
        if time.rests() { LATE } else { seen.age(time.now) }
    }

    /// Where a gesture is that shows the person what to do, from 0 to [`GESTURE`], and nothing once they saw it often
    /// enough.
    fn gesture(self) -> Option<u32> {
        (self.age < TIMES * GESTURE).then_some(self.age % GESTURE)
    }

    /// The same for what the device waits for by itself, so it goes on.
    fn beckons(self) -> Option<u32> {
        (!self.rests()).then_some(self.age % GESTURE)
    }
}

impl Scene {
    /// What goes on when a screen only says that something goes out from the device.
    pub(crate) const fn sent_by(icon: Icon) -> Self {
        match icon {
            Icon::Remote | Icon::Tv | Icon::Air | Icon::Light => Self::SendsLight,
            Icon::Card | Icon::Badge | Icon::Fob => Self::Shows(icon),
            Icon::Key | Icon::Contact => Self::Opens,
            Icon::Keyboard => Self::Types,
            Icon::Mouse => Self::Points,
            _ => Self::Sends(icon),
        }
    }

    /// The same when it listens, or waits for something to come.
    pub(crate) const fn heard_by(icon: Icon) -> Self {
        /// The screen does not say how strong it hears.
        const HEARD: u8 = 2;
        match icon {
            Icon::Remote | Icon::Tv | Icon::Air | Icon::Light => Self::SeesLight,
            Icon::Card | Icon::Badge | Icon::Fob => Self::Nears(icon),
            Icon::Key | Icon::Contact => Self::Touches,
            Icon::Usb => Self::Plugs,
            Icon::Computer => Self::Computer,
            Icon::Bluetooth | Icon::Phone | Icon::Devices => Self::Looks,
            Icon::Read | Icon::Eye => Self::Searches,
            Icon::SdCard => Self::CardIn,
            _ => Self::Listens(icon, HEARD),
        }
    }

    /// The same when there is work, and the screen only says on what.
    pub(crate) const fn worked_on(icon: Icon) -> Option<Self> {
        match icon {
            Icon::Card | Icon::Badge | Icon::Fob => Some(Self::Reads(icon)),
            Icon::File | Icon::Folder => Some(Self::Copies),
            Icon::Trash => Some(Self::Deletes),
            Icon::Bluetooth => Some(Self::Looks),
            Icon::Computer => Some(Self::Computer),
            _ => None,
        }
    }

    fn draw(self, stage: &mut Stage<'_>, time: Time, progress: Option<Progress>) {
        match self {
            Self::SendsLight => air::sends_light(stage, time),
            Self::SeesLight => air::sees_light(stage, time),
            Self::Sends(icon) => air::sends(stage, time, icon),
            Self::Listens(icon, strength) => air::listens(stage, time, icon, strength),
            Self::Searches => air::searches(stage, time),
            Self::Nears(icon) => near::nears(stage, time, icon),
            Self::Reads(icon) => near::reads(stage, time, icon, progress),
            Self::Shows(icon) => near::shows(stage, time, icon),
            Self::Touches => near::touches(stage, time),
            Self::Opens => near::opens(stage, time),
            Self::Types => desk::types(stage, time),
            Self::Points => desk::points(stage, time),
            Self::Plugs => desk::plugs(stage, time),
            Self::Computer => desk::computer(stage, time),
            Self::Looks => air::looks(stage, time),
            Self::Links(icon) => air::links(stage, time, icon),
            Self::Copies => files::copies(stage, time),
            Self::Saves => files::saves(stage, time),
            Self::Deletes => files::deletes(stage, time),
            Self::Unpacks => files::unpacks(stage, time),
            Self::CardIn => power::card_in(stage, time),
            Self::CardOut => power::card_out(stage, time),
            Self::Charges(percent) => power::charges(stage, time, percent),
            Self::Rings => power::rings(stage, time),
        }
    }

    /// Whether it is over in a moment, so that nobody saw it before its end: that shows it first.
    const fn is_a_deed(self) -> bool {
        matches!(self, Self::Saves | Self::Deletes | Self::Links(_) | Self::Plugs | Self::CardIn | Self::CardOut)
    }

    /// Whether the person is shown what to do, and nothing goes on in the device.
    const fn is_for_hands(self) -> bool {
        matches!(self, Self::Plugs | Self::CardIn | Self::CardOut)
    }
}

/// Draws what goes on in this place, with its middle in the row `middle`.
pub(crate) fn play(canvas: &mut Canvas<'_>, place: Area, middle: i32, scene: Scene, progress: Option<Progress>) {
    canvas.show(Act::Goes(scene));
    canvas.hold_scene(place);
    // What the person stopped stands still.
    let is_paused = matches!(progress, Some(Progress::Paused(_)));
    let time = if is_paused { Time::REST } else { Time::of(canvas) };
    if !is_paused && !(scene.is_for_hands() && time.gesture().is_none()) {
        canvas.moves(if canvas.frame.moment.motion == Motion::Full {
            FRAME
        } else {
            SLOW - canvas.frame.moment.now % SLOW
        });
    }
    scene.draw(&mut Stage::new(canvas, place, middle), time, progress);
}

/// Draws how it ended. `of` is for a screen that says what ended there. Without it, it comes out of what the picture
/// before showed.
pub(crate) fn end(canvas: &mut Canvas<'_>, scale: Scale, place: Area, middle: i32, ending: Ending, of: Option<Scene>) {
    let seen = canvas.show(Act::Ended(ending));
    canvas.hold_scene(place);
    let age = Time::since(canvas, seen);
    let deed = of.filter(|scene| scene.is_a_deed() && seen.before != Some(*scene));
    let of = seen.before.or(of);
    if age < ends::length(deed.is_some()) {
        canvas.moves(FRAME);
    }
    ends::draw(&mut Stage::new(canvas, place, middle), scale, age, ending, deed, of);
}

/// How far aside the digits of an alarm are that rings.
pub(crate) fn shake(canvas: &mut Canvas<'_>) -> i32 {
    let time = Time::of(canvas);
    if !time.rests() {
        canvas.moves(FRAME);
    }
    power::shake(time)
}

/// Something was found: it shines as it comes out of the search or the reading. The icon is drawn already.
pub(crate) fn shine(canvas: &mut Canvas<'_>, scale: Scale, place: Area, middle: i32) {
    let seen = canvas.show(Act::Found);
    let age = Time::since(canvas, seen);
    if seen.before.is_some() && age < ends::SHINE {
        canvas.moves(FRAME);
        ends::shine(&mut Stage::new(canvas, place, middle), scale, age);
    }
}

impl Canvas<'_> {
    /// Notes what this picture shows, for the next one, and gives what came before it.
    fn show(&mut self, act: Act) -> Past {
        let moment = self.moment();
        let seen = moment.past.then(act, moment.now, moment.now.wrapping_sub(moment.age));
        self.frame.said.past = seen;
        seen
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use super::*;
    use crate::{Content, Frame, Message, Moment, Picture, Turn, View};

    const CARD: Scene = Scene::Reads(Icon::Card);
    const ENDINGS: [(Ending, Icon); 3] =
        [(Ending::Done, Icon::Check), (Ending::Failed, Icon::Warning), (Ending::Stopped, Icon::Stop)];

    fn draw(turn: Turn, picture: Picture<'_>, moment: Moment) -> Frame {
        let mut frame = Frame::new();
        let content = Content::Message(Message { picture, heading: "Read", body: "", progress: None });
        View::new("Card", content).draw(&mut Canvas::new(&mut frame, turn, moment));
        frame
    }

    /// One picture after the other, as a device shows them, each at this time and this old.
    fn show(pictures: &[(Picture<'_>, u32, u32)], motion: Motion) -> Vec<Frame> {
        let mut past = Past::NOTHING;
        let next = |(picture, now, age): &(Picture<'_>, u32, u32)| {
            let moment = Moment { now: *now, age: *age, motion, past, ..Moment::default() };
            let frame = draw(Turn::Landscape, *picture, moment);
            past = frame.past();
            frame
        };
        pictures.iter().map(next).collect()
    }

    /// Whoever saves power on what a picture says of itself must not miss anything.
    #[test]
    fn what_says_that_it_rests_does() {
        for (ending, icon) in ENDINGS {
            for picture in [Picture::Icon(icon), Picture::Ended(ending, Scene::Deletes), Picture::Goes(Scene::Plugs)] {
                let steps: Vec<_> = (0..300).map(|step| (picture, 7_000 + 33 * step, 33 * step)).collect();
                let frames = show(&steps, Motion::Full);
                let rests = frames.iter().position(|frame| frame.next_in().is_none()).expect("it ends");
                assert!(rests > 2 && frames[rests..].windows(2).all(|pair| pair[0] == pair[1]), "{ending:?}");
            }
        }
    }

    #[test]
    fn an_end_comes_out_of_what_went_on() {
        for (ending, icon) in ENDINGS {
            let end = Picture::Icon(icon);
            let frames = show(&[(Picture::Goes(CARD), 4_000, 4_000), (end, 4_033, 0)], Motion::Full);
            let alone = show(&[(end, 4_033, 0)], Motion::Full);
            assert!(!is_alike(&frames[1], &alone[0]), "{ending:?}");
        }
    }

    /// A key that begins the age of a screen again is no news about how something ended.
    #[test]
    fn an_end_is_seen_once() {
        let end = Picture::Icon(Icon::Check);
        let frames = show(&[(end, 5_000, 0), (end, 7_000, 2_000), (end, 7_033, 0)], Motion::Full);
        assert!(frames[1].next_in().is_none() && is_alike(&frames[1], &frames[2]));
    }

    #[test]
    fn with_less_motion_an_end_is_there_at_once() {
        for (ending, _) in ENDINGS {
            let end = Picture::Ended(ending, Scene::Saves);
            let frames = show(&[(Picture::Goes(CARD), 900, 900), (end, 933, 0), (end, 9_000, 8_067)], Motion::Less);
            assert!(frames[1] == frames[2] && frames[1].next_in().is_none(), "{ending:?}");
        }
    }

    /// An agent compares what it sees with what it saw.
    #[test]
    fn a_program_always_sees_the_same_picture() {
        for turn in Turn::ALL {
            for picture in [Picture::Goes(CARD), Picture::Emitting(Icon::Gate), Picture::Goes(Scene::Rings)] {
                let [one, other] = [(0, 0), (77_777, 1_234)]
                    .map(|(now, age)| draw(turn, picture, Moment { now, age, reads_all: true, ..Moment::default() }));
                assert!(is_alike(&one, &other), "{turn:?}");
            }
        }
    }

    fn is_alike(one: &Frame, other: &Frame) -> bool {
        one.strips().eq(other.strips())
    }
}
