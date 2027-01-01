// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Icon, Line, Message, Picture, Rgb};

use crate::{BatteryDetails, Block, Both, Crypt, Fact, Language, LogLevel, Modules, NoKey};

/// What an app does with the device besides the screen and the speaker.
///
/// How bright the light and the display are, and whether anything vibrates, is up to the person. An app does not ask:
/// with everything silent, a vibration takes as long as ever and nobody feels it.
///
/// What an app sets, which is [`light`](Device::light) and [`backlight`](Device::backlight), is there while its own
/// screen is. Something of the firmware over it, a question of the app too, has the light of the firmware, and then that
/// of the app is back by itself. What an app does once, which is [`blink`](Device::blink) and
/// [`vibrate`](Device::vibrate), is over as soon as something covers the screen, does nothing until the app is back, and
/// does not come back. When the app closes, all of it is over.
pub trait Device {
    /// Keeps the light of the device in a color, until another call. None gives it back to the firmware, which shows with
    /// it that the battery charges. What the firmware says with a [`Change::Says`](crate::Change::Says) is seen over it.
    fn light(&mut self, glow: Option<Glow>);

    /// Shows a color for this long, over the one that [`light`](Device::light) keeps. A second one takes its place.
    /// To blink again and again, call it from [`App::wake`](crate::App::wake).
    fn blink(&mut self, color: Rgb, milliseconds: u16);

    /// Vibrates for as long as the first of these says, in milliseconds, rests for the second, and so on. It says how many
    /// it took: at most [`BEATS`], or none while the screen is covered. It takes the place of the one before, so with
    /// nothing in it that one stops.
    ///
    /// It is for what a [`Change::Felt`](crate::Change::Felt) or a [`Signal`](oxiflipper_design::Signal) cannot say.
    fn vibrate(&mut self, beats: &[u16]) -> usize;

    /// How bright the display is, in percent of what the person chose. With 0 it is dark, and the keys still get to the
    /// app. None gives it back. [`App::keeps_light`](crate::App::keeps_light) is apart from it: without that the display
    /// goes dark after a while as ever.
    fn backlight(&mut self, percent: Option<u8>);

    /// Fills this with bytes that nobody can guess, for a key or a password. For a game there is
    /// [`Random`](crate::Random). When the chip does not give them, all are 0 and none may be used.
    fn random_bytes(&mut self, into: &mut [u8]) -> Result<(), NoRandom>;

    /// Tells the dolphin what the person did here, once it is done. What that is worth, and how often on one day, only
    /// the dolphin knows. That the app was opened it knows by itself. It counts while something covers the screen too.
    fn did(&mut self, deed: Deed);

    /// Reads what the device says of itself. None is that the app may not know it, because it lacks [`Fact::right`], or
    /// that nobody knows it.
    fn fact(&mut self, _fact: Fact) -> Option<Line> {
        None
    }

    /// What the chip that counts the battery says of it. None is that it does not answer.
    fn battery_details(&mut self) -> Option<BatteryDetails> {
        None
    }

    /// Where the modules on the pins are.
    fn modules(&mut self) -> Modules {
        Modules::default()
    }

    /// The last level that gets into the log now. None is that nothing does.
    fn log_level(&mut self) -> Option<LogLevel>;

    /// Puts a line in the log, of at most [`LONGEST_LOG`](crate::LONGEST_LOG) bytes. What an app calls is
    /// [`With::log`](crate::With::log), which puts it together, and only when it is wanted.
    fn log(&mut self, level: LogLevel, text: &str);

    /// In microseconds, from a clock that goes round, and that goes on while the app works. It is to measure how long a
    /// piece of work takes: [`With::now`](crate::With::now) stays as it is until the app is called again.
    fn micros(&mut self) -> u32;

    /// A key that only this app gets, and only on this device, and the same one each time. What is locked with it can be
    /// read by nobody who has the card alone. It is wiped by whoever asked for it, as a password is. When the person
    /// deletes everything on the device there is another one, which a [`KeyMark`](crate::KeyMark) tells.
    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        Err(NoKey::Silent)
    }

    /// Works on these blocks with a key inside the chip that nobody can read: AES-256, each block mixed with the one before
    /// (CBC), and the first with `start`. It is for the files of an app that made such a key in Momentum. Nothing here
    /// makes one, because it can never be undone. The slot is one of [`SLOTS`](crate::SLOTS). After an error all of the
    /// blocks are 0.
    fn use_slot(&mut self, _slot: u8, _crypt: Crypt, _start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        blocks.fill(Block::default());
        Err(NoKey::Silent)
    }
}

/// How many times on and off one [`Device::vibrate`] takes, both counted.
pub const BEATS: usize = 16;

/// A light that stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glow {
    pub color: Rgb,
    /// The battery does not charge while this is on.
    pub holds_charge: bool,
}

impl Glow {
    pub const fn new(color: Rgb) -> Self {
        Self { color, holds_charge: false }
    }

    /// For what the charge disturbs: a light that has to be dark, or a measurement. It is only for as long as the light
    /// is on, so an app never leaves behind a device that does not charge.
    #[must_use]
    pub const fn holding_charge(self) -> Self {
        Self { holds_charge: true, ..self }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Battery {
    /// From 0 to 100. None is that the chip that counts it does not answer.
    pub percent: Option<u8>,
    pub is_charging: bool,
}

/// The chip gave no random bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoRandom;

impl NoRandom {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        let (heading, body) = *Both {
            english: ("Not made", "The chip gave no random numbers"),
            portuguese: ("Não foi criada", "O chip não deu números aleatórios"),
        }
        .of(language);
        Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None }
    }
}

/// What a person can do that the dolphin is glad about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed {
    /// Looked at what the device received, before anything was saved.
    Looked(Kind),
    Read(Kind),
    Saved(Kind),
    /// Saved one that the person typed or made up.
    SavedTyped(Kind),
    /// Sent it, or was the card or the key.
    Used(Kind),
    /// The same with one that was typed or made up.
    UsedTyped(Kind),
    /// Wrote it to a card or a key.
    Wrote(Kind),
    /// Added a key to a list of them.
    AddedKey(Kind),
    /// Heard what a reader asks a card.
    HeardReader(Kind),
    /// Recorded a signal as it is.
    Recorded(Kind),
    FoundFrequency,
    /// The device was a bridge from a computer to another chip.
    Bridged,
    /// The device was a second key to get into something.
    LoggedIn,
    /// Typed on a computer.
    Typed,
    /// Ran a script.
    Ran,
    /// Began a game.
    Played,
    Won,
}

/// What a [`Deed`] was done with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    SubGhz,
    Rfid,
    Nfc,
    Infrared,
    /// The keys that are held to a reader, such as an iButton.
    ContactKey,
}
