// SPDX-License-Identifier: GPL-3.0-only

//! What plugs into a Wii Remote: the Nunchuk, the Classic Controller, and the others by their name and their bytes.
//!
//! The registers, the names and how the values are laid out are read in the Wii EC Analyser of Momentum, by BlueChip,
//! and in WiiBrew, which it follows.

use crate::bus::whole;
use crate::{Chip, Failed, Step};

const ADDRESS: u8 = 0x52;
/// 30 times a second.
const REST: u32 = 33_000;
/// Between the register and its answer the controller needs a moment.
const THINK: u32 = 300;
/// The same after it is told not to encrypt.
const SETTLE: u32 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Nunchuk,
    NunchukSecond,
    Classic,
    ClassicPro,
    BalanceBoard,
    GuitarHeroGuitar,
    GuitarHeroDrums,
    DjHeroTurntable,
    TaikoDrum,
    UDraw,
    /// The bus answered with nothing but ones.
    ReadError,
    Unknown,
}

impl Kind {
    pub fn of(id: [u8; 6]) -> Self {
        match id {
            [0x00, 0x00, 0xA4, 0x20, 0x00, 0x00] => Self::Nunchuk,
            [0xFF, 0x00, 0xA4, 0x20, 0x00, 0x00] => Self::NunchukSecond,
            [0x00, 0x00, 0xA4, 0x20, 0x01, 0x01] => Self::Classic,
            [0x01, 0x00, 0xA4, 0x20, 0x01, 0x01] => Self::ClassicPro,
            [0x00, 0x00, 0xA4, 0x20, 0x04, 0x02] => Self::BalanceBoard,
            [0x00, 0x00, 0xA4, 0x20, 0x01, 0x03] => Self::GuitarHeroGuitar,
            [0x01, 0x00, 0xA4, 0x20, 0x01, 0x03] => Self::GuitarHeroDrums,
            [0x03, 0x00, 0xA4, 0x20, 0x01, 0x03] => Self::DjHeroTurntable,
            [0x00, 0x00, 0xA4, 0x20, 0x01, 0x11] => Self::TaikoDrum,
            [0xFF, 0x00, 0xA4, 0x20, 0x00, 0x13] => Self::UDraw,
            [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF] => Self::ReadError,
            _ => Self::Unknown,
        }
    }

    pub const fn read(self, data: [u8; 6]) -> Input {
        match self {
            Self::Nunchuk | Self::NunchukSecond => Input::Nunchuk(Nunchuk::new(data)),
            Self::Classic | Self::ClassicPro => Input::Classic(Classic::new(data)),
            _ => Input::Other,
        }
    }
}

/// What the person does with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Nunchuk(Nunchuk),
    Classic(Classic),
    /// Nobody here knows what the bytes mean.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nunchuk {
    /// Right and up, 8 bits each.
    pub stick: [u16; 2],
    /// To the right, to the back and up, 10 bits each.
    pub acceleration: [u16; 3],
    pub c: bool,
    pub z: bool,
}

/// The Classic Controller and the Pro one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Classic {
    /// How far ZL and ZR are pressed, 5 bits each.
    pub triggers: [u16; 2],
    /// Right and up, 6 bits each.
    pub left: [u16; 2],
    /// Right and up, 5 bits each.
    pub right: [u16; 2],
    pub pressed: Pressed,
}

/// A button of the Classic Controller, as its bit in the last two bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Button {
    Right = 0x8000,
    Down = 0x4000,
    /// At the end of the way of the trigger.
    Zl = 0x2000,
    Minus = 0x1000,
    Home = 0x0800,
    Plus = 0x0400,
    /// At the end of the way of the trigger.
    Zr = 0x0200,
    L = 0x0080,
    B = 0x0040,
    Y = 0x0020,
    A = 0x0010,
    X = 0x0008,
    R = 0x0004,
    Left = 0x0002,
    Up = 0x0001,
}

/// The buttons that are down.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Pressed(u16);

impl Pressed {
    pub const fn has(self, button: Button) -> bool {
        self.0 & button as u16 != 0
    }
}

impl Nunchuk {
    const fn new([x, y, right, back, up, rest]: [u8; 6]) -> Self {
        Self {
            stick: [x as u16, y as u16],
            // The lowest two bits of each are together in the last byte.
            acceleration: [
                (right as u16) << 2 | (rest >> 2 & 3) as u16,
                (back as u16) << 2 | (rest >> 4 & 3) as u16,
                (up as u16) << 2 | (rest >> 6 & 3) as u16,
            ],
            c: rest & 2 == 0,
            z: rest & 1 == 0,
        }
    }
}

impl Classic {
    const fn new([first, second, third, fourth, high, low]: [u8; 6]) -> Self {
        Self {
            triggers: [(third >> 2 & 0x18 | fourth >> 5) as u16, (fourth & 0x1F) as u16],
            left: [(first & 0x3F) as u16, (second & 0x3F) as u16],
            right: [(first >> 3 & 0x18 | second >> 5 & 0x06 | third >> 7) as u16, (third & 0x1F) as u16],
            // A button that is down is a zero. The lowest bit of the first byte is no button.
            pressed: Pressed(!u16::from_be_bytes([high, low]) & 0xFEFF),
        }
    }
}

/// How far a stick, a trigger or an axis goes. A person can teach it, as each controller wears in its own way.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Span {
    /// What counts as the two ends and as the middle.
    pub low: u16,
    pub middle: u16,
    pub high: u16,
    /// The least and the most that was seen since it was reset.
    pub lowest: u16,
    pub highest: u16,
}

impl Span {
    /// Nothing seen yet: the ends are crossed, so that the first value moves both.
    const fn reset(&mut self, bits: u32) {
        (self.low, self.lowest) = ((1 << bits) - 1, (1 << bits) - 1);
        (self.high, self.highest) = (0, 0);
    }

    fn track(&mut self, now: u16) {
        self.lowest = self.lowest.min(now);
        self.highest = self.highest.max(now);
    }

    fn widen(&mut self, now: u16) {
        self.low = self.low.min(now);
        self.high = self.high.max(now);
    }

    const fn set(&mut self, low: u16, middle: u16, high: u16) {
        (self.low, self.middle, self.high) = (low, middle, high);
    }

    const fn numbers(&self) -> (i32, i32, i32) {
        (self.low as i32, self.middle as i32, self.high as i32)
    }

    /// Where a stick is, from -4 to 4. The middle and the ends are wider, as a stick seldom gets there exactly.
    pub fn stick(&self, now: u16, is_fine: bool) -> i8 {
        let now = i32::from(now);
        let (low, middle, high) = self.numbers();
        let dead = if is_fine { 8 } else { 1 };
        if (now - middle).abs() <= dead {
            0
        } else if now <= low + dead {
            -4
        } else if now >= high - dead {
            4
        } else if now < middle {
            -third(middle - dead - 1 - now, middle - low - 2 * dead - 1)
        } else {
            third(now - middle - dead - 1, high - middle - 2 * dead - 1)
        }
    }

    /// How far a trigger is pressed, from 0 to 4. The middle is where its button closes.
    pub fn trigger(&self, now: u16) -> i8 {
        let now = i32::from(now);
        let (low, middle, _) = self.numbers();
        if now >= middle {
            4
        } else if now <= low + 1 {
            0
        } else {
            third(now - low - 2, middle - low - 2)
        }
    }

    /// Where an axis of the acceleration is, from -7 to 7.
    pub fn axis(&self, now: u16) -> i8 {
        const DEAD: i32 = 32;
        let now = i32::from(now);
        let (low, middle, high) = self.numbers();
        let sixth = |past: i32, room: i32| (past * 6 / room.max(1)).clamp(0, 5) as i8;
        if (now - middle).abs() <= DEAD {
            0
        } else if now >= high - DEAD {
            7
        } else if now <= low + DEAD {
            -7
        } else if now < middle {
            // Counted from the end, as upstream does.
            sixth(now - low - DEAD - 1, middle - low - 2 * DEAD - 1) - 6
        } else {
            sixth(now - middle - DEAD - 1, high - middle - 2 * DEAD - 1) + 1
        }
    }
}

/// Which third of the room it is in, from 1 to 3. When it does not divide, the second gets one more, and then the last.
const fn third(past: i32, room: i32) -> i8 {
    let part = room / 3;
    if past >= 2 * part + (room % 3 == 2) as i32 {
        3
    } else if past >= part {
        2
    } else {
        1
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct NunchukSpans {
    pub stick: [Span; 2],
    pub acceleration: [Span; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ClassicSpans {
    pub triggers: [Span; 2],
    pub left: [Span; 2],
    pub right: [Span; 2],
}

/// What the controller itself says about its ends and its middle. A Classic Controller Pro says nothing, so its ends
/// have to be learned.
pub const fn has_calibration(factory: &[u8; 16]) -> bool {
    let mut at = 0;
    while at < factory.len() {
        if factory[at] != 0 && factory[at] != 0xFF {
            return true;
        }
        at += 1;
    }
    false
}

impl NunchukSpans {
    fn with<'a>(&'a mut self, now: &Nunchuk) -> impl Iterator<Item = (&'a mut Span, u16)> {
        let acceleration = self.acceleration.iter_mut().zip(now.acceleration);
        self.stick.iter_mut().zip(now.stick).chain(acceleration)
    }

    pub fn reset(&mut self) {
        self.stick.iter_mut().for_each(|span| span.reset(8));
        self.acceleration.iter_mut().for_each(|span| span.reset(10));
    }

    /// The middle of the acceleration is without any, and its high end is the one of the Earth.
    pub fn use_factory(&mut self, factory: &[u8; 16]) {
        let ten = |place: usize, shift: u8| {
            u16::from(factory[place]) << 2 | u16::from(factory[place / 4 * 4 + 3] >> shift & 3)
        };
        for (axis, shift) in [4, 2, 0].into_iter().enumerate() {
            // The controller has no low end. Upstream tried a few of them, and 8 was about right.
            self.acceleration[axis].set(8, ten(axis, shift), ten(axis + 4, shift));
        }
        for (axis, at) in [8, 11].into_iter().enumerate() {
            let [high, low, middle] = [at, at + 1, at + 2].map(|at| u16::from(factory[at]));
            self.stick[axis].set(low, middle, high);
        }
    }

    /// With every frame, to know the least and the most that was seen.
    pub fn track(&mut self, now: &Nunchuk) {
        self.with(now).for_each(|(span, now)| span.track(now));
    }

    /// With every frame while the person moves everything to its ends.
    pub fn widen(&mut self, now: &Nunchuk) {
        self.with(now).for_each(|(span, now)| span.widen(now));
    }

    /// The same, while only the acceleration is learned.
    pub fn widen_acceleration(&mut self, now: &Nunchuk) {
        self.with(now).skip(2).for_each(|(span, now)| span.widen(now));
    }

    /// Where everything is now is its middle.
    pub fn center(&mut self, now: &Nunchuk) {
        self.with(now).for_each(|(span, now)| span.middle = now);
    }
}

impl ClassicSpans {
    fn sticks<'a>(&'a mut self, now: &Classic) -> impl Iterator<Item = (&'a mut Span, u16)> {
        self.left.iter_mut().zip(now.left).chain(self.right.iter_mut().zip(now.right))
    }

    fn with<'a>(&'a mut self, now: &Classic) -> impl Iterator<Item = (&'a mut Span, u16)> {
        let right = self.right.iter_mut().zip(now.right);
        self.triggers.iter_mut().zip(now.triggers).chain(self.left.iter_mut().zip(now.left)).chain(right)
    }

    pub fn reset(&mut self, now: &Classic) {
        self.left.iter_mut().for_each(|span| span.reset(6));
        self.triggers.iter_mut().chain(&mut self.right).for_each(|span| span.reset(5));
        self.center(now);
    }

    pub fn use_factory(&mut self, factory: &[u8; 16]) {
        for trigger in &mut self.triggers {
            // Nobody knows where the controller has them. These are upstream's, and pressing the button corrects it.
            trigger.set(0x03, 0x1B, trigger.high);
        }
        for (at, span) in self.left.iter_mut().chain(&mut self.right).enumerate() {
            let shift = if at < 2 { 2 } else { 3 };
            let [high, low, middle] = [0, 1, 2].map(|part| u16::from(factory[at * 3 + part] >> shift));
            span.set(low, middle, high);
        }
    }

    /// With every frame, to know the least and the most that was seen, and where the button of each trigger closes.
    pub fn track(&mut self, now: &Classic, before: Pressed) {
        self.with(now).for_each(|(span, now)| span.track(now));
        for ((span, button), place) in self.triggers.iter_mut().zip([Button::Zl, Button::Zr]).zip(now.triggers) {
            if now.pressed.has(button) && !before.has(button) {
                span.middle = place;
            }
        }
    }

    /// With every frame while the person moves everything to its ends.
    pub fn widen(&mut self, now: &Classic) {
        self.with(now).for_each(|(span, now)| span.widen(now));
    }

    /// Where the sticks are now is their middle.
    pub fn center(&mut self, now: &Classic) {
        self.sticks(now).for_each(|(span, now)| span.middle = now);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    Connected {
        kind: Kind,
        id: [u8; 6],
        /// What the controller says about its ends and its middle.
        factory: [u8; 16],
    },
    /// The six bytes that say what is pressed, for [`Kind::read`].
    Data([u8; 6]),
    /// Nothing is plugged in.
    Missing,
}

/// The driver of whatever is plugged in.
pub struct Extension {
    asking: Asking,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asking {
    Id,
    Factory { id: [u8; 6] },
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    Open,
    OpenMore,
    Settle,
    Ask,
    Think,
    Read,
    Rest,
    Again,
}

impl Extension {
    pub const fn new() -> Self {
        Self { asking: Asking::Id, at: At::Open }
    }

    const fn ask(&mut self, asking: Asking) {
        self.asking = asking;
        self.at = At::Ask;
    }
}

impl Default for Extension {
    fn default() -> Self {
        Self::new()
    }
}

impl Chip for Extension {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(ADDRESS)
    }

    fn step(&self) -> Step {
        match self.at {
            // The two writes after which nothing is encrypted, also on a controller that Nintendo did not make.
            At::Open => Step::write([0xF0, 0x55]),
            At::OpenMore => Step::write([0xFB, 0x00]),
            At::Settle => Step::Wait(SETTLE),
            At::Ask => Step::write([match self.asking {
                Asking::Id => 0xFA,
                Asking::Factory { .. } => 0x20,
                Asking::Data => 0x00,
            }]),
            At::Think => Step::Wait(THINK),
            At::Read => Step::Read(if matches!(self.asking, Asking::Factory { .. }) { 16 } else { 6 }),
            At::Rest | At::Again => Step::Wait(REST),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        if answer.is_err() {
            self.at = At::Again;
            return Some(Fact::Missing);
        }
        self.at = match (self.at, self.asking) {
            (At::Open, _) => At::OpenMore,
            (At::OpenMore, _) => At::Settle,
            (At::Settle, _) => {
                self.ask(Asking::Id);
                return None;
            }
            (At::Ask, _) => At::Think,
            (At::Think, _) => At::Read,
            (At::Rest, _) => At::Ask,
            (At::Again, _) => At::Open,
            (At::Read, Asking::Id) => {
                self.ask(whole(answer).map_or(Asking::Id, |id| Asking::Factory { id }));
                return None;
            }
            (At::Read, Asking::Factory { id }) => {
                self.ask(Asking::Data);
                let factory = whole(answer)?;
                return Some(Fact::Connected { kind: Kind::of(id), id, factory });
            }
            (At::Read, Asking::Data) => {
                self.at = At::Rest;
                return whole(answer).map(Fact::Data);
            }
        };
        None
    }
}
