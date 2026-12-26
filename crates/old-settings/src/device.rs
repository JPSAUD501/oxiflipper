// SPDX-License-Identifier: GPL-3.0-only

//! What the checked files hold. The names that are said are those of Momentum's code, because these files have none.

use core::num::{NonZeroU8, NonZeroU32};

use oxiflipper_files::Fault;

use crate::Say;
use crate::checked::{Bytes, Checked, Room};

/// `.input.settings`: how the keys vibrate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keys {
    /// For how many milliseconds. None is not at all.
    pub vibrate_for: Option<NonZeroU8>,
    pub on_press: bool,
    pub on_release: bool,
}

/// One of the two serial ports of the header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SerialPort {
    /// Pins 13 and 14.
    Usart,
    /// Pins 15 and 16.
    Lpuart,
}

/// `.notification.settings`: the light of the display, the lamp, the sound and the vibration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Notification {
    pub display: Percent,
    pub lamp: Percent,
    pub volume: Percent,
    /// For how many milliseconds after a key the display is lit. None is always.
    pub lit_for: Option<NonZeroU32>,
    /// From -8 to 8.
    pub contrast: i8,
    pub vibrates: bool,
}

/// From 0 to 100.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Percent(u8);

/// `.desktop.settings`: when the device locks by itself.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Desktop {
    /// In milliseconds without a key. None is never.
    pub locks_after: Option<NonZeroU32>,
    pub with_passcode: bool,
    /// Whether it stays open while a computer or a phone is connected.
    pub not_while_connected: bool,
    pub shows_clock: bool,
}

/// `.power.settings`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Power {
    /// In milliseconds without a key. None is never.
    pub off_after: Option<NonZeroU32>,
    /// The percent at which it stops charging. None is when the battery is full.
    pub charges_to: Option<NonZeroU8>,
}

/// `.infrared.settings`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Infrared {
    pub output: Output,
    /// Whether the header has 5 V for the module.
    pub feeds_module: bool,
    /// Whether learning a remote names the buttons by itself.
    pub is_easy: bool,
}

/// Where infrared goes out.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Output {
    #[default]
    Inside,
    /// Pin 2 of the header, which is PA7.
    Pin2,
    /// On pin 2 when there is a module, and inside when there is none.
    Detect,
}

/// `.rgb_backlight.settings`: the colors behind the display, for a device whose light was changed for one that has them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Backlight {
    /// Of each of the three lamps.
    pub colors: [Color; 3],
    pub rainbow: Rainbow,
    /// How far the color goes in a step, of the 256 around.
    pub speed: u8,
    /// Milliseconds from one step to the next.
    pub every: u32,
    pub saturation: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rainbow {
    Off,
    /// Each lamp is ahead of the one before it.
    Wave,
    /// All have the same color.
    Solid,
}

/// The value, or the first one when Momentum could not have written it.
fn or_first<T>(value: Option<T>, first: T, name: &str, say: &mut Say<'_>) -> T {
    value.unwrap_or_else(|| {
        say(name, Fault::OutOfRange);
        first
    })
}

impl Default for Keys {
    fn default() -> Self {
        Self { vibrate_for: None, on_press: true, on_release: true }
    }
}

impl Checked for Keys {
    const KIND: u8 = 0x29;
    const VERSION: u8 = 2;

    fn size(version: u8) -> Option<usize> {
        match version {
            1 => Some(1),
            2 => Some(2),
            _ => None,
        }
    }

    fn read(version: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self {
        let vibrate_for = NonZeroU8::new(from.byte());
        if version == 1 {
            return Self { vibrate_for, ..Self::default() };
        }
        let mask = Some(from.byte()).filter(|mask| *mask < 0b100);
        let mask = or_first(mask, 0b11, "vibro_touch_trigger_mask", say);
        Self { vibrate_for, on_press: mask & 0b01 != 0, on_release: mask & 0b10 != 0 }
    }

    fn write(&self, to: &mut Room) {
        let mask = u8::from(self.on_press) | u8::from(self.on_release) << 1;
        to.put(&[self.vibrate_for.map_or(0, NonZeroU8::get), mask]);
    }
}

/// Whether Bluetooth is on.
impl Checked for bool {
    const KIND: u8 = 0x19;
    const VERSION: u8 = 0;

    fn size(version: u8) -> Option<usize> {
        (version == Self::VERSION).then_some(1)
    }

    fn read(_: u8, from: &mut Bytes<'_>, _: &mut Say<'_>) -> Self {
        from.switch()
    }

    fn write(&self, to: &mut Room) {
        to.put(&[(*self).into()]);
    }
}

/// Where to look for expansion modules.
impl Checked for Option<SerialPort> {
    const KIND: u8 = 0xEA;
    const VERSION: u8 = 0;

    fn size(version: u8) -> Option<usize> {
        (version == Self::VERSION).then_some(1)
    }

    fn read(_: u8, from: &mut Bytes<'_>, _: &mut Say<'_>) -> Self {
        match from.byte() {
            0 => Some(SerialPort::Usart),
            1 => Some(SerialPort::Lpuart),
            // Momentum writes 2, and takes any other as the same.
            _ => None,
        }
    }

    fn write(&self, to: &mut Room) {
        to.put(&[match self {
            Some(SerialPort::Usart) => 0,
            Some(SerialPort::Lpuart) => 1,
            None => 2,
        }]);
    }
}

impl Percent {
    pub const FULL: Self = Self(100);

    /// None is more than all of it.
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= Self::FULL.0 { Some(Self(percent)) } else { None }
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// From a part of 1, as Momentum has it.
    fn of_part(part: f32) -> Option<Self> {
        (0.0..=1.0).contains(&part).then_some(Self((part * 100.0 + 0.5) as u8))
    }

    fn part(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl Default for Notification {
    fn default() -> Self {
        Self {
            display: Percent::FULL,
            lamp: Percent::FULL,
            volume: Percent::FULL,
            lit_for: NonZeroU32::new(30_000),
            contrast: 0,
            vibrates: true,
        }
    }
}

impl Checked for Notification {
    const KIND: u8 = 0x16;
    const VERSION: u8 = 2;

    fn size(version: u8) -> Option<usize> {
        (version == Self::VERSION).then_some(24)
    }

    fn read(_: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self {
        // The version once more, which Momentum never looks at, and what keeps the numbers after it in their place.
        from.word();
        let mut percent = |name| {
            let part = Percent::of_part(f32::from_bits(from.word()));
            or_first(part, Percent::FULL, name, say)
        };
        let [display, lamp, volume] = ["display_brightness", "led_brightness", "speaker_volume"].map(&mut percent);
        let lit_for = NonZeroU32::new(from.word());
        let contrast = Some(from.byte().cast_signed()).filter(|contrast| (-8..=8).contains(contrast));
        let contrast = or_first(contrast, 0, "contrast", say);
        Self { display, lamp, volume, lit_for, contrast, vibrates: from.switch() }
    }

    fn write(&self, to: &mut Room) {
        to.put(&[Self::VERSION, 0, 0, 0]);
        for percent in [self.display, self.lamp, self.volume] {
            to.put(&percent.part().to_le_bytes());
        }
        to.put(&milliseconds(self.lit_for));
        to.put(&[self.contrast.cast_unsigned(), self.vibrates.into(), 0, 0]);
    }
}

fn milliseconds(time: Option<NonZeroU32>) -> [u8; 4] {
    time.map_or(0, NonZeroU32::get).to_le_bytes()
}

impl Checked for Desktop {
    /// Another one than in the official firmware, whose file is of another shape.
    const KIND: u8 = 0x13;
    const VERSION: u8 = 12;

    fn size(version: u8) -> Option<usize> {
        (version == Self::VERSION).then_some(8)
    }

    fn read(_: u8, from: &mut Bytes<'_>, _: &mut Say<'_>) -> Self {
        Self {
            locks_after: NonZeroU32::new(from.word()),
            with_passcode: from.switch(),
            not_while_connected: from.switch(),
            shows_clock: from.switch(),
        }
    }

    fn write(&self, to: &mut Room) {
        to.put(&milliseconds(self.locks_after));
        to.put(&[self.with_passcode.into(), self.not_while_connected.into(), self.shows_clock.into(), 0]);
    }
}

impl Checked for Power {
    const KIND: u8 = 0x21;
    const VERSION: u8 = 2;

    fn size(version: u8) -> Option<usize> {
        match version {
            1 => Some(4),
            2 => Some(8),
            _ => None,
        }
    }

    fn read(version: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self {
        let off_after = NonZeroU32::new(from.word());
        if version == 1 {
            return Self { off_after, charges_to: None };
        }
        let percent = Some(from.byte()).filter(|percent| *percent <= 100);
        Self { off_after, charges_to: NonZeroU8::new(or_first(percent, 0, "charge_supress_percent", say)) }
    }

    fn write(&self, to: &mut Room) {
        to.put(&milliseconds(self.off_after));
        to.put(&[self.charges_to.map_or(0, NonZeroU8::get), 0, 0, 0]);
    }
}

impl Checked for Infrared {
    const KIND: u8 = 0x1F;
    const VERSION: u8 = 2;

    fn size(version: u8) -> Option<usize> {
        match version {
            1 => Some(2),
            2 => Some(3),
            _ => None,
        }
    }

    fn read(version: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self {
        let output = match from.byte() {
            0 => Some(Output::Inside),
            1 => Some(Output::Pin2),
            2 => Some(Output::Detect),
            _ => None,
        };
        Self {
            output: or_first(output, Output::Inside, "tx_pin", say),
            feeds_module: from.switch(),
            is_easy: version > 1 && from.switch(),
        }
    }

    fn write(&self, to: &mut Room) {
        let output = match self.output {
            Output::Inside => 0,
            Output::Pin2 => 1,
            Output::Detect => 2,
        };
        to.put(&[output, self.feeds_module.into(), self.is_easy.into()]);
    }
}

impl Color {
    /// In the order that Momentum has them everywhere.
    pub(crate) const fn new([red, green, blue]: [u8; 3]) -> Self {
        Self { red, green, blue }
    }

    pub(crate) const fn bytes(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }
}

impl Backlight {
    /// Momentum refuses to go any faster when a person asks for it.
    const SHORTEST: u32 = 100;
}

impl Default for Backlight {
    fn default() -> Self {
        let colors = [Color::new([255, 69, 0]); 3];
        Self { colors, rainbow: Rainbow::Off, speed: 5, every: 250, saturation: 255 }
    }
}

impl Checked for Backlight {
    const KIND: u8 = 0x15;
    const VERSION: u8 = 6;

    fn size(version: u8) -> Option<usize> {
        (version == Self::VERSION).then_some(20)
    }

    fn read(_: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self {
        let first = Self::default();
        let colors = first.colors.map(|_| Color::new(from.some()));
        let rainbow = match from.byte() {
            0 => Some(Rainbow::Off),
            1 => Some(Rainbow::Wave),
            2 => Some(Rainbow::Solid),
            _ => None,
        };
        let [speed, _] = from.some();
        let every = Some(from.word()).filter(|every| *every >= Self::SHORTEST);
        let saturation = u8::try_from(from.word()).ok();
        Self {
            colors,
            rainbow: or_first(rainbow, first.rainbow, "rainbow_mode", say),
            speed,
            every: or_first(every, first.every, "rainbow_interval", say),
            saturation: or_first(saturation, first.saturation, "rainbow_saturation", say),
        }
    }

    fn write(&self, to: &mut Room) {
        for color in self.colors {
            to.put(&color.bytes());
        }
        let rainbow = match self.rainbow {
            Rainbow::Off => 0,
            Rainbow::Wave => 1,
            Rainbow::Solid => 2,
        };
        to.put(&[rainbow, self.speed, 0]);
        to.put(&self.every.to_le_bytes());
        to.put(&u32::from(self.saturation).to_le_bytes());
    }
}
