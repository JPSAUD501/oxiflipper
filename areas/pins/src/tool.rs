// SPDX-License-Identifier: GPL-3.0-only

//! What each tool of the area is, and what several of them show in the same way.

use oxiflipper_design::{Action, Content, Key, Line, Message, Picture, Progress, Text, Touch, Turn};
use oxiflipper_ui::{Around, CardTrouble, Change, Decimal, Language, Nature, Shown, Sight, Told, words::common};

use crate::{
    options::Options,
    words,
    work::{Does, Fault, Found, Keep, Pin},
};

pub(crate) type Near<'a, 'b> = Around<'a, 'b, Options>;

/// One row of the first list, and all that is behind it.
pub(crate) trait Tool {
    fn nature(&self) -> Nature;

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>);

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went;

    fn end(&mut self) -> Change {
        Change::Stay
    }

    /// As [`Area::stop`](oxiflipper_ui::Area::stop).
    fn stop(&mut self) -> Went;

    /// The person wants what could not begin to begin after all.
    fn again(&mut self) {}

    fn does(&self) -> Option<Does>;

    fn begins(&mut self, _: &Does) {}

    fn heard(&mut self, _: &Does, _: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        Change::Stay.into()
    }
}

/// Where a tool goes after something happened.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard or the name in")]
pub(crate) enum Went {
    Here(Change),
    /// Back from its first screen.
    Back,
    Open(Place),
    /// The 5 V that this tool wants did not start, or it went away.
    NoPower(Fault),
    /// To the screen of another area.
    Go(&'static str),
    Card(CardTrouble),
    /// The person wants to save this, and it could have this name.
    Save(Keep, Line),
}

/// The tools.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// It begins at once.
    Serial,
    Control,
    Chips,
    Header,
    Monitor,
    Door,
    Sfp,
    Modules,
    /// One pin, from the list of all of them.
    Pin(Pin),
}

impl From<Change> for Went {
    fn from(change: Change) -> Self {
        Self::Here(change)
    }
}

pub(crate) const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture, heading, body, progress: None })
}

/// The holes that wires go to, by their numbers, and what is printed beside them on the thing that is wired.
pub(crate) type Wires<'a> = &'a [(u8, &'a str)];

/// Power, data and clock, for whatever is on the two wires of I2C.
pub(crate) const TWO_WIRES: Wires<'static> = &[(9, "3V3"), (15, "SDA"), (16, "SCL"), (18, "GND")];

pub(crate) fn is_upright(sight: &Sight<'_, Options>) -> bool {
    sight.settings.turn == Turn::Portrait
}

/// Where the wires go, while a tool looks for what is on them. When the display lies down there is no room for more, so
/// there the title says that it looks.
pub(crate) fn wires<'a>(wires: Wires<'a>, is_looking: bool, sight: &Sight<'a, Options>) -> Message<'a> {
    let heading = if is_looking && is_upright(sight) { sight.say(words::LOOKING) } else { "" };
    let progress = is_looking.then_some(Progress::Unknown);
    Message { picture: Picture::Pins(wires), heading, body: "", progress }
}

pub(crate) fn change<'a>(sight: &Sight<'a, Options>, sends: bool) -> Action<'a> {
    guarded(Action::press(sight.say(common::CHANGE)), sends)
}

/// While a tool sends, only what sends goes on with it, so each key that changes how it does says so.
pub(crate) const fn guarded(action: Action<'_>, sends: bool) -> Action<'_> {
    if sends { action.sends() } else { action }
}

/// Which way Left, Right or OK turns the setting of a row. A switch turns once for each press.
pub(crate) fn turn(touch: Touch, is_ok: bool) -> Option<isize> {
    match touch {
        _ if is_ok => Some(1),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some(1),
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some(-1),
        _ => None,
    }
}

pub(crate) fn is_back(touch: Touch) -> bool {
    touch == Touch::Press(Key::Back)
}

/// Whether the touch goes through a list.
pub(crate) fn is_move(touch: Touch) -> bool {
    matches!(touch, Touch::Press(key) | Touch::Repeat(key) if !matches!(key, Key::Ok | Key::Back))
}

/// `999 B`, `1.2 KB`, `3.4 MB`: never more than six letters.
pub(crate) fn size(bytes: u32, language: Language) -> Text<12> {
    let (unit, whole) = match bytes {
        0..1000 => return Text::from_format(format_args!("{bytes} B")),
        1000..1_000_000 => ("KB", 1000),
        1_000_000..1_000_000_000 => ("MB", 1_000_000),
        _ => ("GB", 1_000_000_000),
    };
    let tenths = bytes / (whole / 10);
    let digits = u32::from(tenths < 1000);
    let many = Decimal::new(if digits == 0 { bytes / whole } else { tenths }, digits, language);
    Text::from_format(format_args!("{many} {unit}"))
}
