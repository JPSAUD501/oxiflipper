// SPDX-License-Identifier: GPL-3.0-only

//! What one screen of this area is, or a few that belong together. Each is made when the person gets there, and is gone
//! when they leave.

use core::fmt;

use oxiflipper_design::{Icon, Key, Message, Picture, Signal, Text, Touch};
use oxiflipper_protocol::oxi::JobFound;
use oxiflipper_ui::{Around, Both, Change, Choice, Ending, Language, Nature, Route, Says, Shown, Sight};

use crate::{Options, Place, What, work::Found};

/// What came of a touch or of the time.
#[allow(clippy::large_enum_variant, reason = "it is followed at once, and there is no heap to put the way in")]
pub(crate) enum Then {
    Here(Change),
    /// To the screen that this one was opened from.
    Back,
    To(Place),
    /// The same, and there it begins at once, because the picture said so here.
    Use(Place),
    Go(Route),
}

pub(crate) const STAY: Then = Then::Here(Change::Stay);
pub(crate) const MOVED: Then = Then::Here(Change::Moved);

pub(crate) trait Page {
    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>);

    /// Back and a Back that is held never come here unless [`takes_back`](Self::takes_back) says so.
    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then;

    /// Whether Back does something else than leave this screen.
    fn takes_back(&self) -> bool {
        false
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Then {
        STAY
    }

    fn stop(&mut self) -> Change {
        Change::Stay
    }

    fn what(&self) -> Option<What> {
        None
    }

    /// After how long that ends by itself, in milliseconds.
    fn longest(&self) -> Option<u32> {
        None
    }

    fn found(&mut self, _: Found, _: &mut Around<'_, '_, Options>) -> Change {
        Change::Stay
    }

    fn progress(&mut self, _: u32, _: u32) -> Change {
        Change::Stay
    }

    /// The work ended, and nobody stopped it. What still says that it goes on is stopped after this.
    fn over(&mut self, _: Ending) -> Change {
        Change::Stay
    }

    /// The work is over after somebody stopped it, and this is the last progress of it.
    fn stopped(&mut self, _done: u32) -> Change {
        Change::Stay
    }

    /// Another area was over this one.
    fn returned(&mut self, _: oxiflipper_ui::Returned<'_>) -> Change {
        Change::Returned
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::Unknown
    }

    /// The row to come back to, in a list.
    fn row(&self) -> Option<usize> {
        None
    }
}

/// Something goes on, and Back stops it.
pub(crate) const fn at_work(signal: Signal) -> Nature {
    Nature { says: Says::Signal(signal), ..Nature::STILL }
}

/// One more or one less of what is on a row: OK and Right go on, and Left goes back.
pub(crate) fn turned(touch: Touch, is_ok: bool) -> Option<isize> {
    match touch {
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some(-1),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some(1),
        _ if is_ok => Some(1),
        _ => None,
    }
}

/// The place that is so many steps away, round at both ends.
pub(crate) fn around(at: usize, count: usize, by: isize) -> usize {
    (at + count).saturating_add_signed(by) % count.max(1)
}

/// The next choice, round at both ends.
pub(crate) fn turn<C: Choice>(choice: &mut C, by: isize) {
    let at = C::ALL.iter().position(|one| one == choice).unwrap_or(0);
    *choice = C::ALL.get(around(at, C::ALL.len(), by)).copied().unwrap_or(*choice);
}

pub(crate) const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

pub(crate) const fn icon<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    message(Picture::Icon(icon), heading, body)
}

/// A sentence with things in it. Each `{}` is the next of them.
pub(crate) fn fill<const BYTES: usize>(words: &str, things: &[&dyn fmt::Display]) -> Text<BYTES> {
    use fmt::Write as _;
    let mut text = Text::default();
    let mut things = things.iter();
    for (at, part) in words.split("{}").enumerate() {
        if at > 0
            && let Some(thing) = things.next()
        {
            // What does not fit is left out.
            let _ = write!(text, "{thing}");
        }
        let _ = text.write_str(part);
    }
    text
}

/// A number with digits after the point, which is a comma in Portuguese: 12.4.
pub(crate) struct Decimal {
    /// In the last of the digits.
    pub number: u32,
    pub digits: u32,
    pub language: Language,
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let one = 10_u32.pow(self.digits);
        let point = Both(".", ",").of(self.language);
        let width = self.digits as usize;
        write!(formatter, "{}{point}{:0width$}", self.number / one, self.number % one)
    }
}

pub(crate) fn decimal(number: u32, digits: u32, language: Language) -> Decimal {
    Decimal { number, digits, language }
}

/// "12.4 KB", and "192 KB".
pub(crate) fn size(bytes: u32, language: Language) -> Text<16> {
    match bytes {
        0..1024 => Text::from_format(format_args!("{bytes} B")),
        102_400.. => Text::from_format(format_args!("{} KB", bytes / 1024)),
        _ => Text::from_format(format_args!("{} KB", decimal(bytes.saturating_mul(10) / 1024, 1, language))),
    }
}

/// "12.4 %", from tenths of a percent.
pub(crate) fn percent(tenths: u16, language: Language) -> Text<16> {
    Text::from_format(format_args!("{} %", decimal(tenths.into(), 1, language)))
}
