// SPDX-License-Identifier: GPL-3.0-only

//! Hitachi. The remote is a PC-LH3, or a PC-LH6Q that is sold as one for it.
//!
//! Each key has a code of its own, which says the key and what it changed. Only the keys for power, mode and timer say
//! more. Every byte has its opposite after it, but for the three at the start.
//!
//! The machine has two timers, one that turns it on and one that turns it off, and does not say how much is left. So the
//! remote counts along, by a clock that the caller gives as seconds: that of the wall, because a timer goes on while no
//! app is open.
//!
//! In the captures of real remotes that others published, the lowest bit of the temperature is set as well. What it says
//! is not known, and Momentum's app never sets it, so neither does this.
//!
//! Momentum's app keeps the settings in `/ext/apps_data/hitachi_ac_remote/settings.txt`.

use oxiflipper_files::{Data, Error, Line};

use crate::Code;
use crate::choice::choice;
use crate::code::Shape;
use crate::file::{Fields, Kept, Read, first_lines, number, switch, yes_or_no};

pub type Temperature = crate::Degrees<17, 30>;

/// What the remote is set to. While the machine is off, settings change without a code, and go out as it is turned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remote {
    is_on: bool,
    mode: Mode,
    temperature: Temperature,
    fan: Fan,
    vane: Vane,
    /// The timers as the person set them, to which they go back.
    preset: Timers,
    timer: Timer,
    /// Which of two machines in the same room this is for. The machine has a switch for it.
    pub side: Side,
    /// How much one press changes a timer. It is the app that obeys it.
    pub step: Step,
    allows_auto: bool,
}

choice! {
    Mode {
        /// Not every machine has it, so the person allows it first.
        Auto = 0xB,
        Heat = 0x8,
        Cool = 0x6,
        Dry = 0x4,
        Fan = 0x2,
    }
}

choice! {
    /// Some machines have one more that is faster. Its number is not known.
    Fan {
        Low = 0x10,
        Medium = 0x20,
        High = 0x40,
    }
}

choice! {
    /// Where the air goes. The first is all the way up. Not every machine has it.
    Vane {
        First = 0x0,
        Second = 0x2,
        Third = 0x4,
        Fourth = 0x6,
        Fifth = 0x8,
        Sixth = 0xA,
        Seventh = 0xC,
        /// Up and down all the time.
        Swing = 0x1,
    }
}

choice! {
    Side {
        A = 0x00,
        B = 0x80,
    }
}

choice! {
    /// In minutes. The remote of the maker has the last one.
    Step {
        One = 1,
        Two = 2,
        Three = 3,
        Five = 5,
        Ten = 10,
        Fifteen = 15,
        Thirty = 30,
    }
}

/// How long a timer is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub struct Minutes(u16);

/// In how long the machine is turned on, and in how long it is turned off. Zero is never.
///
/// The remote of the maker never sets both. The author of Momentum's app has a machine that then ignores the first.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Timers {
    pub on: Minutes,
    pub off: Minutes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    Stopped,
    /// Only for the remote. The machine has no timer then.
    Paused {
        left: Timers,
    },
    Running {
        /// As of the last [`tick`](Remote::tick).
        left: Timers,
        /// When each of them is over, in seconds.
        on_ends: u32,
        off_ends: u32,
    },
}

#[derive(Clone, Copy)]
enum Key {
    Power = 0x1,
    Mode = 0x4,
    Fan = 0x5,
    Cooler = 0x8,
    Warmer = 0x9,
    Test = 0xA,
    SetTimer = 0xB,
    ResetTimer = 0xD,
    Vane = 0xE,
    ResetFilter = 0xF,
}

const SHAPE: Shape = Shape { lead: [3350, 1650], mark: 450, zero: 400, one: 1250, end: 430, times: 1, gap: 0 };

/// Comes after the key in every code but that of the filter and that of the test.
const NORMAL: u8 = 0x3F;

impl Step {
    pub const fn minutes(self) -> u16 {
        self as u16
    }
}

impl Minutes {
    pub const NONE: Self = Self(0);
    /// 68 hours and 15 minutes.
    pub const MOST: Self = Self(0xFFF);
    /// How long a test lasts, unless the person says something else.
    const TEST: Self = Self(120);

    pub const fn new(minutes: u16) -> Option<Self> {
        if minutes <= Self::MOST.0 { Some(Self(minutes)) } else { None }
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    /// So many more, or the most.
    pub fn plus(self, minutes: u16) -> Self {
        Self(self.0.saturating_add(minutes)).min(Self::MOST)
    }

    /// So many less, or none.
    pub fn minus(self, minutes: u16) -> Self {
        Self(self.0.saturating_sub(minutes))
    }

    /// A minute that began counts.
    fn between(now: u32, end: u32) -> Self {
        let minutes = end.saturating_sub(now).div_ceil(60);
        Self(u16::try_from(minutes).unwrap_or(u16::MAX)).min(Self::MOST)
    }

    fn after(self, now: u32) -> u32 {
        now.saturating_add(u32::from(self.0) * 60)
    }

    fn numbered(number: u32) -> Option<Self> {
        Self::new(u16::try_from(number).ok()?)
    }
}

impl Timer {
    fn run(left: Timers, now: u32) -> Self {
        Self::Running { left, on_ends: left.on.after(now), off_ends: left.off.after(now) }
    }
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            is_on: false,
            mode: Mode::Cool,
            temperature: Temperature::known::<23>(),
            fan: Fan::Low,
            vane: Vane::First,
            preset: Timers::default(),
            timer: Timer::Stopped,
            side: Side::A,
            step: Step::Thirty,
            allows_auto: false,
        }
    }
}

impl Remote {
    pub const fn is_on(&self) -> bool {
        self.is_on
    }

    pub const fn mode(&self) -> Mode {
        self.mode
    }

    pub const fn temperature(&self) -> Temperature {
        self.temperature
    }

    pub const fn fan(&self) -> Fan {
        self.fan
    }

    pub const fn vane(&self) -> Vane {
        self.vane
    }

    pub const fn timer(&self) -> Timer {
        self.timer
    }

    pub const fn allows_auto(&self) -> bool {
        self.allows_auto
    }

    /// Whether [`Mode::Auto`] can be chosen. One that is chosen already stays until there is another.
    pub fn allow_auto(&mut self, is_allowed: bool) {
        self.allows_auto = is_allowed;
    }

    /// The modes that can be chosen.
    pub fn modes(&self) -> &'static [Mode] {
        if self.allows_auto { Mode::ALL } else { &Mode::ALL[1..] }
    }

    /// The mode that the key of the remote goes to.
    pub fn next_mode(&self) -> Mode {
        match self.mode.next() {
            Mode::Auto if !self.allows_auto => Mode::Heat,
            next => next,
        }
    }

    pub fn set_power(&mut self, is_on: bool) -> Code {
        self.is_on = is_on;
        let [temperature, fan, vane] = self.settings();
        self.code(Key::Power, &[NORMAL, temperature, fan, vane, if is_on { 0x90 } else { 0xA0 }])
    }

    /// Nothing happens for one that is not allowed.
    pub fn set_mode(&mut self, mode: Mode) -> Option<Code> {
        if !self.modes().contains(&mode) {
            return None;
        }
        self.mode = mode;
        let [temperature, fan, vane] = self.settings();
        self.while_on(Key::Mode, &[NORMAL, temperature, fan, vane])
    }

    pub fn set_fan(&mut self, fan: Fan) -> Option<Code> {
        self.fan = fan;
        self.while_on(Key::Fan, &[NORMAL, self.settings()[1]])
    }

    pub fn set_vane(&mut self, vane: Vane) -> Option<Code> {
        self.vane = vane;
        self.while_on(Key::Vane, &[NORMAL, vane as u8])
    }

    /// One degree more. At the most, the code goes out all the same.
    pub fn warmer(&mut self) -> Option<Code> {
        self.temperature = self.temperature.warmer();
        self.while_on(Key::Warmer, &[NORMAL, self.settings()[0]])
    }

    /// One degree less. At the least, the code goes out all the same.
    pub fn cooler(&mut self) -> Option<Code> {
        self.temperature = self.temperature.cooler();
        self.while_on(Key::Cooler, &[NORMAL, self.settings()[0]])
    }

    /// The filter was cleaned. It also ends an error of the machine that can be ended.
    pub fn reset_filter(&self) -> Code {
        self.code(Key::ResetFilter, &[])
    }

    /// The timers to show: how much is left of them, or how they are set.
    pub const fn timers(&self) -> Timers {
        match self.timer {
            Timer::Stopped => self.preset,
            Timer::Paused { left } | Timer::Running { left, .. } => left,
        }
    }

    /// The same, to change them. While they are paused, the change is only for this time. None while they run, because
    /// then they cannot be changed.
    pub const fn timers_mut(&mut self) -> Option<&mut Timers> {
        match &mut self.timer {
            Timer::Stopped => Some(&mut self.preset),
            Timer::Paused { left } => Some(left),
            Timer::Running { .. } => None,
        }
    }

    /// The key for the timer: starts them, pauses them, and goes on with what was left.
    pub fn press_timer(&mut self, now: u32) -> Code {
        if let Timer::Running { left, .. } = self.timer {
            self.timer = Timer::Paused { left };
            return self.code(Key::ResetTimer, &[NORMAL]);
        }
        let left = self.timers();
        self.timer = Timer::run(left, now);
        let [low, middle, high, _] = (u32::from(left.off.0) | u32::from(left.on.0) << 12).to_le_bytes();
        let [temperature, fan, vane] = self.settings();
        self.code(Key::SetTimer, &[NORMAL, temperature, low, middle, high, fan, vane])
    }

    /// Stops the timers, which are then again as the person set them.
    pub fn reset_timer(&mut self) -> Code {
        self.timer = Timer::Stopped;
        self.code(Key::ResetTimer, &[NORMAL])
    }

    /// Turns the machine on to try it, until the timer that turns it off is over, or for two hours when that is not set.
    /// [`reset_timer`](Self::reset_timer) ends it. Nothing happens unless the timers are stopped.
    pub fn test(&mut self, now: u32) -> Option<Code> {
        if self.timer != Timer::Stopped {
            return None;
        }
        let off = if self.preset.off == Minutes::NONE { Minutes::TEST } else { self.preset.off };
        self.timer = Timer::run(Timers { on: Minutes::NONE, off }, now);
        self.is_on = true;
        let [low, high] = (off.0 | (self.mode as u16) << 12).to_le_bytes();
        Some(self.code(Key::Test, &[self.settings()[0], low, high]))
    }

    /// Counts the timers, and turns the machine on or off for the remote when one is over. The machine does that by
    /// itself, so there is no code. It is called as [`wakes`](Self::wakes) says, and first of all when the settings were
    /// read. Says whether anything changed.
    pub fn tick(&mut self, now: u32) -> bool {
        let before = *self;
        let Timer::Running { left, on_ends, off_ends } = &mut self.timer else { return false };
        let last = *left;
        *left = Timers { on: Minutes::between(now, *on_ends), off: Minutes::between(now, *off_ends) };
        let is_over = |last: Minutes, now: Minutes| last != Minutes::NONE && now == Minutes::NONE;
        match (is_over(last.on, left.on), is_over(last.off, left.off)) {
            // Nobody looked for a while, so it is as the later one left it.
            (true, true) => self.is_on = on_ends > off_ends,
            (true, false) => self.is_on = true,
            (false, true) => self.is_on = false,
            (false, false) => {}
        }
        if *left == Timers::default() {
            self.timer = Timer::Paused { left: *left };
        }
        *self != before
    }

    /// In how many seconds [`tick`](Self::tick) has something to do. None while no timer runs.
    pub fn wakes(&self, now: u32) -> Option<u32> {
        let Timer::Running { left, on_ends, off_ends } = self.timer else { return None };
        let next = |(left, end): (Minutes, u32)| {
            let seconds = end.saturating_sub(now);
            // Until the minute that it is in is over.
            (left != Minutes::NONE).then(|| seconds.saturating_sub(60 * u32::from(left.0 - 1)))
        };
        Some([(left.on, on_ends), (left.off, off_ends)].into_iter().filter_map(next).min().unwrap_or(0))
    }

    /// The file that keeps it.
    pub fn lines(&self) -> [Line<'static>; 19] {
        let [kind, version, comment] = first_lines();
        let (state, left, on_ends, off_ends) = match self.timer {
            Timer::Stopped => (0, Timers::default(), 0, 0),
            Timer::Paused { left } => (1, left, 0, 0),
            Timer::Running { left, on_ends, off_ends } => (2, left, on_ends, off_ends),
        };
        let number = |key, number| Line::Field(key, Data::Number(number));
        [
            kind,
            version,
            comment,
            number("Power", self.is_on.into()),
            number("Mode", self.mode.number()),
            number("Temperature", self.temperature.get().into()),
            number("Fan", self.fan.number()),
            number("Vane", self.vane.number()),
            number("TimerState", state),
            number("TimerPresetOn", self.preset.on.0.into()),
            number("TimerPresetOff", self.preset.off.0.into()),
            number("TimerPauseOn", left.on.0.into()),
            number("TimerPauseOff", left.off.0.into()),
            number("TimerOnExpiresAt", on_ends),
            number("TimerOffExpiresAt", off_ends),
            comment,
            number("Side", self.side.number()),
            number("TimerStep", self.step.number()),
            Line::Field("AllowAuto", Data::Switch(self.allows_auto)),
        ]
    }

    /// Temperature, fan with mode, and vane.
    fn settings(&self) -> [u8; 3] {
        [(self.temperature.get() - 7) << 1, self.fan as u8 | self.mode as u8, self.vane as u8]
    }

    /// What changes one thing only goes out while the machine is on.
    fn while_on(&self, key: Key, rest: &[u8]) -> Option<Code> {
        self.is_on.then(|| self.code(key, rest))
    }

    fn code(&self, key: Key, rest: &[u8]) -> Code {
        // The third says how many bytes follow, from 0xE1 for the two that are always there.
        let start = [0x40, 0xFF, 0xE1 + rest.len() as u8, 0x89, self.side as u8 | key as u8];
        let bytes = start.iter().chain(rest).flat_map(|byte| [*byte, !*byte]);
        Code::new(&SHAPE, [0x01, 0x10, 0x00].into_iter().chain(bytes))
    }
}

impl Kept for Remote {
    const FIELDS: &'static [(&'static str, Read)] = &[
        ("Power", number),
        ("Mode", number),
        ("Temperature", number),
        ("Fan", number),
        ("Vane", number),
        ("TimerState", number),
        ("TimerPresetOn", number),
        ("TimerPresetOff", number),
        ("TimerPauseOn", number),
        ("TimerPauseOff", number),
        ("TimerOnExpiresAt", number),
        ("TimerOffExpiresAt", number),
        ("Side", number),
        ("TimerStep", number),
        ("AllowAuto", switch),
    ];

    fn of(fields: &Fields) -> Result<Self, Error> {
        let timers = |on, off| -> Result<Timers, Error> {
            Ok(Timers { on: fields.get(on, Minutes::numbered)?, off: fields.get(off, Minutes::numbered)? })
        };
        let left = timers("TimerPauseOn", "TimerPauseOff")?;
        let on_ends = fields.get("TimerOnExpiresAt", Some)?;
        let off_ends = fields.get("TimerOffExpiresAt", Some)?;
        Ok(Self {
            is_on: fields.get("Power", yes_or_no)?,
            mode: fields.get("Mode", Mode::numbered)?,
            temperature: fields.get("Temperature", Temperature::numbered)?,
            fan: fields.get("Fan", Fan::numbered)?,
            vane: fields.get("Vane", Vane::numbered)?,
            preset: timers("TimerPresetOn", "TimerPresetOff")?,
            timer: fields.get("TimerState", |state| match state {
                0 => Some(Timer::Stopped),
                1 => Some(Timer::Paused { left }),
                2 => Some(Timer::Running { left, on_ends, off_ends }),
                _ => None,
            })?,
            side: fields.get("Side", Side::numbered)?,
            step: fields.get("TimerStep", Step::numbered)?,
            allows_auto: fields.get("AllowAuto", yes_or_no)?,
        })
    }
}
