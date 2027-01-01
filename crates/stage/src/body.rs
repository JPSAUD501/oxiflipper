// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use aes::{
    Aes256,
    cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit},
};
use oxiflipper_design::Line;
use oxiflipper_kit::{
    BEATS, Battery, BatteryDetails, Block, Crypt, Deed, Device, Fact, Glow, LogLevel, Modules, Naming, NoKey, NoRandom,
    Rgb, Rights, SLOTS, Units,
};

/// The light, the motor, the light of the display, the battery and the chip's random numbers. It writes down what an app
/// did with them.
#[derive(Clone, Debug)]
pub struct Body {
    pub battery: Battery,
    pub units: Units,
    /// What the device is called.
    pub name: &'static str,
    /// How the person wants new files to be called.
    pub naming: Naming,
    /// What the chip gives as random bytes, in this order, and from the first one on again after the last. With none in
    /// it the chip gives nothing.
    pub random: Vec<u8>,
    /// The number of its chip, as [`Fact::Chip`] gives it.
    pub chip: &'static str,
    /// None is that the chip that counts the battery does not answer.
    pub details: Option<BatteryDetails>,
    pub modules: Modules,
    /// What the app gets for a key of its own. None is that the device does not answer.
    pub own_key: Option<[u8; 32]>,
    /// The keys inside the chip, by their slot. A new device has none that an app may use.
    pub slots: BTreeMap<u8, [u8; 32]>,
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

const OWN_KEY: [u8; 32] = [0x5A; 32];

/// A device that does nothing, whose random bytes are the same each time and which has no key in its chip, for a test that
/// calls the inside of an app and not the app on a stage.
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
    /// What the person gave the app.
    pub rights: Rights,
}

impl Body {
    /// `random` is what the chip gives: see [`Body::random`].
    pub fn new(battery: Battery, random: Vec<u8>) -> Self {
        let (shaken, deeds) = (Vec::new(), Vec::new());
        let (units, name, naming) = (Units::Metric, "Flipper", Naming::default());
        let details = Some(BatteryDetails {
            millivolts: 3987,
            milliamperes: -28,
            temperature: 246,
            left: 1604,
            fits: 2005,
            health: 95,
        });
        let (own_key, slots) = (Some(OWN_KEY), BTreeMap::new());
        Self {
            battery,
            units,
            name,
            naming,
            random,
            chip: "0123456789ABCDEF",
            details,
            modules: Modules::default(),
            own_key,
            slots,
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

    /// The device as an app has it, for a test that calls the inside of an app and not the app on a stage.
    pub fn device(&mut self, rights: Rights) -> impl Device {
        Hands { body: self, now: 0, is_on: true, rights }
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

    fn fact(&mut self, fact: Fact) -> Option<Line> {
        let may_know = fact.right().is_none_or(|right| self.rights.has(right));
        may_know.then(|| {
            Line::of(match fact {
                Fact::Firmware => "Oxiflipper",
                // The same with each release, so that a picture is too.
                Fact::Version => "1.0",
                Fact::Chip => self.body.chip,
            })
        })
    }

    fn battery_details(&mut self) -> Option<BatteryDetails> {
        self.body.details
    }

    fn modules(&mut self) -> Modules {
        self.body.modules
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

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        self.body.own_key.ok_or(NoKey::Silent)
    }

    fn use_slot(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        let Some(key) = self.body.slots.get(&slot).filter(|_| SLOTS.contains(&slot)) else {
            blocks.fill(Block::default());
            return Err(NoKey::Empty);
        };
        let (cipher, mut last) = (Aes256::new(&(*key).into()), *start);
        let mix = |block: &mut Block, with: Block| block.iter_mut().zip(with).for_each(|(byte, with)| *byte ^= with);
        for block in blocks {
            let before = *block;
            match crypt {
                Crypt::Encrypt => {
                    mix(block, last);
                    cipher.encrypt_block(block.into());
                    last = *block;
                }
                Crypt::Decrypt => {
                    cipher.decrypt_block(block.into());
                    mix(block, last);
                    last = before;
                }
            }
        }
        Ok(())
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

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        Ok(OWN_KEY)
    }

    fn use_slot(&mut self, _slot: u8, _crypt: Crypt, _start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        blocks.fill(Block::default());
        Err(NoKey::Empty)
    }
}
