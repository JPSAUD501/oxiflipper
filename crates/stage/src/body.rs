// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{BEATS, Battery, Deed, Device, Glow, LogLevel, NoRandom, Rgb, Units};

/// The light, the motor, the light of the display, the battery and the chip's random numbers. It writes down what an app
/// did with them.
#[derive(Clone, Debug)]
pub struct Body {
    pub battery: Battery,
    pub units: Units,
    /// What the device is called.
    pub name: &'static str,
    /// What the chip gives as random bytes, in this order, and from the first one on again after the last. With none in
    /// it the chip gives nothing.
    pub random: Vec<u8>,
    given: usize,
    glow: Option<Glow>,
    backlight: Option<u8>,
    /// Until when it shows, in milliseconds since the app opened.
    blink: Option<(Rgb, u32)>,
    shaken: Vec<Shaken>,
    deeds: Vec<Deed>,
    /// Up to which level the log takes what the app says. A test gets all of it.
    pub log_level: Option<LogLevel>,
    log: Vec<(LogLevel, String)>,
}

/// When the device vibrated without a rest, in milliseconds since the app opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shaken {
    pub from: u32,
    pub until: u32,
}

/// A device that does nothing, and whose random bytes are the same each time, for a test that calls the inside of an app
/// and not the app on a stage.
pub struct Still;

impl Default for Body {
    fn default() -> Self {
        // Each byte up to 250 once, and not in their order, so that a password on a picture looks like one.
        let random = (1..=251_u32).map(|at| (97 * at % 251) as u8).collect();
        Self::new(Battery { percent: Some(80), is_charging: false }, random)
    }
}

/// The body as the app has it.
pub(crate) struct Hands<'a> {
    pub body: &'a mut Body,
    pub now: u32,
    /// Whether the screen is the app's own.
    pub is_on: bool,
}

impl Body {
    /// `random` is what the chip gives: see [`Body::random`].
    pub fn new(battery: Battery, random: Vec<u8>) -> Self {
        let (shaken, deeds) = (Vec::new(), Vec::new());
        let (units, name) = (Units::Metric, "Flipper");
        Self {
            battery,
            units,
            name,
            random,
            given: 0,
            glow: None,
            backlight: None,
            blink: None,
            shaken,
            deeds,
            log_level: Some(LogLevel::Trace),
            log: Vec::new(),
        }
    }

    /// The color that the app shows while nothing covers it.
    pub(crate) fn light(&self, now: u32) -> Option<Rgb> {
        let blink = self.blink.filter(|(_, until)| *until > now).map(|(color, _)| color);
        blink.or(self.glow.map(|glow| glow.color))
    }

    pub(crate) fn holds_charge(&self) -> bool {
        self.glow.is_some_and(|glow| glow.holds_charge)
    }

    pub(crate) fn backlight(&self) -> Option<u8> {
        self.backlight
    }

    pub(crate) fn shaken(&self) -> &[Shaken] {
        &self.shaken
    }

    pub(crate) fn deeds(&self) -> &[Deed] {
        &self.deeds
    }

    pub(crate) fn log(&self) -> &[(LogLevel, String)] {
        &self.log
    }

    /// What was only for a moment is over.
    pub(crate) fn rest(&mut self, now: u32) {
        self.blink = None;
        self.stand_still(now);
    }

    /// The app closed.
    pub(crate) fn give_back(&mut self) {
        (self.glow, self.backlight) = (None, None);
    }

    fn stand_still(&mut self, now: u32) {
        self.shaken.retain(|shaken| shaken.from < now);
        if let Some(last) = self.shaken.last_mut() {
            last.until = last.until.min(now);
        }
    }
}

impl Device for Hands<'_> {
    fn light(&mut self, glow: Option<Glow>) {
        self.body.glow = glow;
    }

    fn blink(&mut self, color: Rgb, milliseconds: u16) {
        if self.is_on {
            self.body.blink = Some((color, self.now + u32::from(milliseconds)));
        }
    }

    fn vibrate(&mut self, beats: &[u16]) -> usize {
        self.body.stand_still(self.now);
        if !self.is_on {
            return 0;
        }
        let beats = &beats[..beats.len().min(BEATS)];
        let mut from = self.now;
        for (at, beat) in beats.iter().enumerate() {
            let until = from + u32::from(*beat);
            if at % 2 == 0 && until > from {
                self.body.shaken.push(Shaken { from, until });
            }
            from = until;
        }
        beats.len()
    }

    fn backlight(&mut self, percent: Option<u8>) {
        self.body.backlight = percent.map(|percent| percent.min(100));
    }

    fn random_bytes(&mut self, into: &mut [u8]) -> Result<(), NoRandom> {
        into.fill(0);
        if self.body.random.is_empty() {
            return Err(NoRandom);
        }
        for byte in into {
            *byte = self.body.random[self.body.given % self.body.random.len()];
            self.body.given += 1;
        }
        Ok(())
    }

    fn did(&mut self, deed: Deed) {
        self.body.deeds.push(deed);
    }

    fn log_level(&mut self) -> Option<LogLevel> {
        self.body.log_level
    }

    fn log(&mut self, level: LogLevel, text: &str) {
        self.body.log.push((level, text.to_owned()));
    }

    /// Everything that an app does takes no time here.
    fn micros(&mut self) -> u32 {
        self.now.wrapping_mul(1000)
    }
}

impl Device for Still {
    fn light(&mut self, _glow: Option<Glow>) {}

    fn blink(&mut self, _color: Rgb, _milliseconds: u16) {}

    fn vibrate(&mut self, beats: &[u16]) -> usize {
        beats.len().min(BEATS)
    }

    fn backlight(&mut self, _percent: Option<u8>) {}

    fn random_bytes(&mut self, into: &mut [u8]) -> Result<(), NoRandom> {
        into.iter_mut().zip((0..=u8::MAX).cycle()).for_each(|(byte, at)| *byte = at);
        Ok(())
    }

    fn did(&mut self, _deed: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _level: LogLevel, _text: &str) {}

    fn micros(&mut self) -> u32 {
        0
    }
}
