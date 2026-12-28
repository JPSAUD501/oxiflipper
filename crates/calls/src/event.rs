// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Edit, Key, Reached, Touch, Turn};
use oxiflipper_kit::{Battery, Clock, DateTime, End, Hours, Language, NamedBy, Naming, Order, Part, Typed, Units};

use crate::{
    hardware::Rest,
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// How long the name of a device can be. All of ours are shorter.
pub const LONGEST_NAME: usize = 32;

/// The firmware calls the app. It is all that the app gets to know at once.
#[derive(Clone, Copy, Debug)]
pub struct Called<'a> {
    /// In milliseconds, from a clock that goes round.
    pub now: u32,
    pub language: Language,
    pub units: Units,
    /// What the device is called, in at most [`LONGEST_NAME`] bytes.
    pub name: &'a str,
    pub turn: Turn,
    pub clock: Clock,
    pub battery: Battery,
    pub naming: Naming,
    /// How far into the page of its last screen the person is. The firmware draws that page, so only it knows.
    pub reached: Option<Reached>,
    pub event: Event<'a>,
}

/// Each is a method of [`App`](oxiflipper_kit::App).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event<'a> {
    /// The first one, and only once. `random` is where its [`Random`](oxiflipper_kit::Random) starts.
    Open {
        file: Option<&'a str>,
        random: u32,
    },
    Touch {
        touch: Touch,
        is_ok: bool,
    },
    Back,
    Answered(Answer<'a>),
    /// What came of the hardware, for [`App::news`](oxiflipper_kit::App::news). It has a [`Told`](crate::Told).
    News(Rest<'a>),
    Wake,
    /// Somebody set the clock.
    ClockSet,
    /// The card is another one, or there is none.
    CardChanged,
    Pause,
    /// The language is another one, or the way to hold the device. It only has to show its screen again.
    Look,
    /// The app closes, whatever it says.
    Leave,
    /// The speaker needs the next samples. The answer is not a [`Said`](crate::Said), but what
    /// [`read_samples`](crate::read_samples) reads.
    Samples,
    /// What is typed from this stroke on, and at most so many, for a [`Wish::Type`](crate::Wish::Type). The answer is what
    /// [`read_strokes`](crate::read_strokes) reads.
    Strokes {
        from: u32,
        most: u8,
    },
    /// The next pulses of the signal that the app makes with this part, at most so many. The answer is what
    /// [`read_pulses`](crate::read_pulses) reads.
    Pulses {
        part: Part,
        most: u8,
    },
    /// What is on the card in this file. The app is not open, and nothing but the file is there for it. The answer is what
    /// [`read_facts`](crate::read_facts) reads.
    Explain {
        file: &'a str,
    },
}

/// What the person answered to a [`Wish`](crate::Wish).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer<'a> {
    Text(&'a str),
    Name(&'a str),
    File(&'a str),
    /// One of several files, and how many come after it. The app may read it while it hears of it, and not later.
    OneOf {
        file: &'a str,
        left: u16,
    },
    Hex(&'a [u8]),
    Number(i32),
    Date([u16; 3]),
    Time([u8; 2]),
    Secret(&'a str),
    Typed(Typed),
    Nothing,
}

crosses_whole!(Called<'a> { now, language, units, name, turn, clock, battery, naming, reached, event });

crosses_as!(Event<'a> {
    0 => Open { file, random },
    1 => Touch { touch, is_ok },
    2 => Back,
    3 => Answered(answer),
    4 => News(news),
    5 => Wake,
    6 => ClockSet,
    7 => CardChanged,
    8 => Pause,
    9 => Look,
    10 => Leave,
    11 => Samples,
    12 => Strokes { from, most },
    13 => Pulses { part, most },
    14 => Explain { file },
});

crosses_as!(Answer<'a> {
    0 => Text(text),
    1 => Name(name),
    2 => File(file),
    3 => OneOf { file, left },
    4 => Hex(bytes),
    5 => Number(number),
    6 => Date(date),
    7 => Time(time),
    8 => Secret(secret),
    9 => Typed(typed),
    10 => Nothing,
});

crosses_whole!(Typed { end, count, left_out });

crosses_as!(End { 0 => Whole, 1 => Stopped, 2 => Lost, 3 => NotAllowed });

crosses_whole!(Clock { time, millisecond, hours, order });

crosses_as!(Hours { 0 => Day, 1 => Half { midnight } });

crosses_as!(Order { 0 => DayMonthYear, 1 => MonthDayYear, 2 => YearMonthDay });

impl Crosses<'_> for DateTime {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.seconds());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self::from_seconds)
    }
}

crosses_as!(Language { 0 => English, 1 => Portuguese });

crosses_as!(Units { 0 => Metric, 1 => Imperial });

crosses_whole!(Naming { by, is_word_first });

crosses_as!(NamedBy { 0 => Date, 1 => Words });

crosses_as!(Turn { 0 => Landscape, 1 => LeftHanded, 2 => Portrait });

crosses_as!(Key { 0 => Up, 1 => Down, 2 => Left, 3 => Right, 4 => Ok, 5 => Back });

crosses_as!(Touch {
    0 => Press(key),
    1 => Repeat(key),
    2 => Hold(key),
    3 => Release(key),
    4 => Letter(letter),
    5 => Edit(edit),
});
crosses_as!(Edit { 0 => Left, 1 => Right, 2 => Start, 3 => End, 4 => Clear, 5 => Save });

/// Nobody presses more keys than this between two pictures. Each page is a way through the whole text, so without a limit an
/// app could keep the firmware at it for hours.
const MOST_PAGES: i32 = 2;
const MOST_STEPS: i32 = 100;

impl Crosses<'_> for Reached {
    fn write(&self, to: &mut Writer<'_>) {
        // The end of what still grows is the last number there is, on either side.
        [self.at.0, self.at.1].into_iter().for_each(|at| to.put(u32::try_from(at).unwrap_or(u32::MAX)));
        to.put(self.steps.clamp(-MOST_STEPS, MOST_STEPS));
        to.put(self.pages.clamp(-MOST_PAGES, MOST_PAGES));
        to.put(self.follows);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let size = |at: u32| if at == u32::MAX { usize::MAX } else { at as usize };
        let at = (size(from.take()?), size(from.take()?));
        let (steps, pages, follows) = (from.take::<i32>()?, from.take::<i32>()?, from.take()?);
        let is_right = steps.abs_diff(0) <= MOST_STEPS as u32 && pages.abs_diff(0) <= MOST_PAGES as u32;
        if is_right { Ok(Self { at, steps, pages, follows }) } else { Err(Bad) }
    }
}
