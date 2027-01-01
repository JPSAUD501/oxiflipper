// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Heard, Hears, List, Next, Page, Row, Wrong, commands,
};

use crate::kept::{CTRL_C, Name, Text, is_stopped};

/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 20;
/// How often it shows that it still sends, and how strong a signal is.
const DOT_EVERY: u64 = 333;
const STRENGTH_EVERY: u64 = 250;
const PRESSED: [u8; 2] = [0x08, 0x7f];

/// The radio for remotes, and the files with their signals.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait SubGhz {
    /// Whether the person looks for what is wrong with the device.
    fn is_debug(&self) -> bool;
    /// How others call the device, which is its name.
    fn name(&self) -> &str;

    /// Takes this radio, or the one inside when no other is on the pins, and says which.
    async fn take(&mut self, radio: Radio) -> Radio;
    /// Whether the radio can be set to this frequency, in hertz as all of them.
    fn reaches(&self, radio: Radio, frequency: u32) -> bool;
    /// Ends all that the radio does, and gives it back.
    async fn stop(&mut self);

    /// Reads the keys of the makers from the card, which decoding needs.
    async fn load_keys(&mut self) -> Keys;
    /// Says on which frequency it really is.
    async fn listen(&mut self, radio: Radio, frequency: u32, for_what: Listening) -> u32;
    /// What was decoded since the last time, as a text in `into` with lines that end with `\r\n`.
    fn decoded(&mut self, into: &mut [u8]) -> Option<Decoded>;
    fn pulse(&mut self) -> Option<Pulse>;
    /// In tenths of a dBm.
    fn strength(&self) -> i32;

    /// Decodes a file with pulses as if they came now. What is found comes from [`SubGhz::decoded`].
    async fn decode_file(&mut self, path: &str) -> Result<(), FileTrouble>;
    /// Reads more of the file, and says if there is any.
    async fn decode_more(&mut self) -> bool;

    /// These start to send, and say false when it may not send there.
    async fn send_key(&mut self, radio: Radio, frequency: u32, key: SimpleKey) -> bool;
    /// What [`SubGhz::load`] read.
    async fn send_loaded(&mut self) -> bool;
    /// Only the wave, with nothing in it, until it is stopped. Says on which frequency it really is, or nothing when it
    /// may not send there.
    async fn send_carrier(&mut self, frequency: u32) -> Option<u32>;
    fn is_sending(&self) -> bool;
    /// Gets a file ready to be sent so many times. The name of its protocol goes into `into`.
    async fn load(&mut self, radio: Radio, path: &str, repeat: u32, into: &mut [u8]) -> Result<Loaded, FileTrouble>;

    /// Sends and hears texts from here on.
    async fn start_chat(&mut self, radio: Radio, frequency: u32) -> Result<(), NoChat>;
    /// Takes all of a text to send, or says false when it has no room for it yet.
    fn say(&mut self, text: &[u8]) -> bool;
    /// What others said. When it is after a pause, it is a new message, and the device vibrates.
    fn hear(&mut self, into: &mut [u8]) -> usize;
    /// What went wrong in the chat since the last time, once.
    fn chat_trouble(&mut self) -> Option<ChatTrouble>;

    /// Encrypts a file with keys or with raw data, for the key of all devices.
    async fn encrypt(&mut self, what: Plain, from: &str, to: &str, iv: &[u8; 16]) -> Result<(), NotEncrypted>;
}

/// What a person in the chat would not know. Momentum says nothing about any of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatTrouble {
    /// It may not send there any more, so the text did not go out. The phone gave the device another country meanwhile.
    Restricted,
    /// The text did not go out, because the device was on the air for its share of the hour. In so many minutes there is
    /// some again.
    TimeUp { minutes: u8 },
    /// Others said more than there was room for.
    Lost,
    /// The radio does not answer any more, so nothing comes and nothing goes out.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radio {
    Inside,
    /// On the pins.
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoChat {
    /// It may not send there, where the person lives.
    Barred,
    /// The radio does not start.
    NoRadio,
}

/// Whether the two files with keys could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub has_makers: bool,
    /// The person can have one of their own.
    pub has_own: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listening {
    Decoded,
    Pulses,
    Strength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    /// So much of the room has a text.
    Text(usize),
    /// Some pulses were lost.
    Missed,
}

/// In microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    High(u32),
    Low(u32),
    Missed,
}

/// A key of 24 bits for the simplest of receivers, a Princeton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpleKey {
    pub key: u32,
    /// The shortest of its pulses, in microseconds.
    pub pulse: u32,
    pub repeat: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub frequency: u32,
    /// How long the name of the protocol is.
    pub protocol: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTrouble {
    NoFile,
    NoHead,
    WrongKind,
    NoFrequency,
    BadFrequency,
    NoPreset,
    UnknownPreset,
    /// How many numbers its own preset has is wrong.
    PresetSize,
    /// One of them is none, or not of the radio.
    BadPreset,
    NoProtocol,
    /// It is known, and cannot be sent.
    NoSender,
    BadKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plain {
    Keys,
    Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotEncrypted {
    NotRead,
    NotWritten,
}

pub const LIST: List = commands![
    Row::new("subghz", "<cmd> <args>", "Receives the signals of remotes, or sends them")
        .words(&[
            "chat",
            "decode_raw",
            "encrypt_keeloq",
            "encrypt_raw",
            "rx",
            "rx_carrier",
            "rx_raw",
            "tx",
            "tx_carrier",
            "tx_from_file",
        ])
        .alone()
];

const USAGE: &str = "Usage:\r\n\
    subghz <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tchat <frequency:in Hz> <device: 0 - CC1101_INT, 1 - CC1101_EXT>\t - Chat with other Flippers\r\n\
    \ttx <3 byte Key: in hex> <frequency: in Hz> <te: us> <repeat: count> <device: 0 - CC1101_INT, 1 - CC1101_EXT>\t - Transmitting key\r\n\
    \trx <frequency:in Hz> <device: 0 - CC1101_INT, 1 - CC1101_EXT>\t - Receive\r\n\
    \trx_raw <frequency:in Hz>\t - Receive RAW\r\n\
    \tdecode_raw <file_name: path_RAW_file>\t - Testing\r\n\
    \ttx_from_file <file_name: path_file> <repeat: count> <device: 0 - CC1101_INT, 1 - CC1101_EXT>\t - Transmitting from file\r\n";
const DEBUG_USAGE: &str = "\r\n  debug cmd:\r\n\
    \ttx_carrier <frequency:in Hz>\t - Transmitting carrier\r\n\
    \trx_carrier <frequency:in Hz>\t - Receive carrier\r\n\
    \tencrypt_keeloq <path_decrypted_file> <path_encrypted_file> <IV:16 bytes in hex>\t - Encrypt keeloq manufacture keys\r\n\
    \tencrypt_raw <path_decrypted_file> <path_encrypted_file> <IV:16 bytes in hex>\t - Encrypt RAW data\r\n";
const FREQUENCY: &str = "<Frequency: in Hz>";
const FREQUENCY_AND_DEVICE: &str = "<Frequency: in Hz> <Device: 0 - CC1101_INT, 1 - CC1101_EXT>";
const TX: Wrong = Wrong::Argument(
    "subghz tx",
    "<3 Byte Key: in hex> <Frequency: in Hz> <Te us> <Repeat count> <Device: 0 - CC1101_INT, 1 - CC1101_EXT>",
);
const TX_FROM_FILE: Wrong = Wrong::Argument(
    "subghz tx_from_file:",
    "<file_name: path_file> <Repeat count> <Device: 0 - CC1101_INT, 1 - CC1101_EXT>",
);
const STOP: &str = "Press CTRL+C to stop\r\n";
/// Where most remotes of the world send.
const COMMON: u32 = 433_920_000;
const NO_RADIO: &str = "No radio answers on the pins, so nothing is sent\r\n";
const TEST_FILE: &str = "/ext/subghz/test.sub";
const REPEAT: u32 = 10;
/// The most that a decoded text takes, and what else is on its page.
const TEXT: usize = 640;

/// `subghz`.
pub struct SubGhzCommands<S, H = All> {
    subghz: S,
    has: PhantomData<H>,
}

/// Which of the words are there. What only the others do stays out of a program that has a part of them.
pub trait Has {
    /// `rx`, `rx_raw`, `rx_carrier` and `decode_raw`.
    const LISTENS: bool = false;
    /// `tx` and `tx_carrier`.
    const SENDS: bool = false;
    /// `tx_from_file`.
    const SENDS_FILES: bool = false;
    /// `chat`.
    const TALKS: bool = false;
    /// `encrypt_keeloq` and `encrypt_raw`.
    const ENCRYPTS: bool = false;
}

pub struct All;
impl Has for All {
    const LISTENS: bool = true;
    const SENDS: bool = true;
    const SENDS_FILES: bool = true;
    const TALKS: bool = true;
    const ENCRYPTS: bool = true;
}

pub struct Listens;
impl Has for Listens {
    const LISTENS: bool = true;
}

pub struct Sends;
impl Has for Sends {
    const SENDS: bool = true;
}

pub struct SendsFiles;
impl Has for SendsFiles {
    const SENDS_FILES: bool = true;
}

pub struct Talks;
impl Has for Talks {
    const TALKS: bool = true;
}

pub struct Encrypts;
impl Has for Encrypts {
    const ENCRYPTS: bool = true;
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Usage {
        is_shown: bool,
    },
    Listen {
        radio: Radio,
        frequency: u32,
        for_what: Listening,
        is_on: bool,
        /// How many packets, or pulses, came.
        count: u32,
    },
    DecodeFile {
        path: Name,
        is_on: bool,
        count: u32,
    },
    SendKey {
        radio: Radio,
        frequency: u32,
        key: SimpleKey,
        is_on: bool,
    },
    SendFile {
        path: Name,
        repeat: u32,
        radio: Radio,
        step: Step,
    },
    SendCarrier {
        frequency: u32,
        is_on: bool,
    },
    Chat {
        radio: Radio,
        frequency: u32,
        step: Talk,
        /// What the person types.
        input: Text<192>,
        /// What comes, until its line is whole.
        output: Text<256>,
    },
    Encrypt {
        what: Plain,
        /// The two files, one after the other.
        names: Name,
        iv: [u8; 16],
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Begins,
    /// It can still be stopped before it sends.
    Loaded,
    Sends,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Talk {
    Begins,
    Joins,
    Types,
    /// A line is whole, and waits for the radio.
    Says,
    Leaves,
}

impl<S: SubGhz, H: Has> SubGhzCommands<S, H> {
    pub const fn new(subghz: S) -> Self {
        Self { subghz, has: PhantomData }
    }

    /// Takes the radio, or says why it does not. What `sends` never does that with another radio than the one that was
    /// asked for, which may have another antenna or none.
    async fn take(&mut self, radio: &mut Radio, frequency: u32, sends: bool, page: &mut Page<'_>) -> bool {
        let asked = *radio;
        *radio = self.subghz.take(asked).await;
        if sends && *radio != asked {
            self.subghz.stop().await;
            page.text(NO_RADIO);
            return false;
        }
        if self.subghz.reaches(*radio, frequency) {
            return true;
        }
        self.subghz.stop().await;
        page.text("Frequency must be in 299999755...348000000 or 386999938...464000000 or 778999847...928000000 range");
        page.text(", not ").number(frequency.into()).text("\r\n");
        false
    }

    async fn load_keys(&mut self, page: &mut Page<'_>) {
        say_keys(self.subghz.load_keys().await, page);
    }

    /// Shows what was decoded, and counts it.
    fn say_decoded(&mut self, count: &mut u32, page: &mut Page<'_>) -> bool {
        while page.room() > TEXT {
            match self.subghz.decoded(page.spare()) {
                Some(Decoded::Text(length)) => {
                    page.keep(length);
                    *count += 1;
                }
                Some(Decoded::Missed) => _ = page.text("."),
                None => return true,
            }
        }
        false
    }

    async fn listen(
        &mut self,
        radio: &mut Radio,
        frequency: u32,
        for_what: Listening,
        is_on: &mut bool,
        count: &mut u32,
        around: Around<'_, '_>,
    ) -> Next {
        let Around { now, heard, page } = around;
        if !*is_on {
            if !self.take(radio, frequency, false, page).await {
                return Next::Done;
            }
            *is_on = true;
            if for_what == Listening::Decoded {
                self.load_keys(page).await;
            }
            let frequency = self.subghz.listen(*radio, frequency, for_what).await;
            match for_what {
                Listening::Decoded => {
                    page.text("Listening at frequency: ").number(frequency.into()).text(" device: ");
                    page.number((*radio == Radio::Outside).into()).text(". ").text(STOP);
                }
                Listening::Pulses => {
                    page.text("Listening at ").number(frequency.into()).text(". ").text(STOP);
                }
                Listening::Strength => {
                    page.text("Receiving at frequency ").number(frequency.into()).text(" Hz\r\n").text(STOP);
                    return Next::At(now + STRENGTH_EVERY);
                }
            }
            return Next::More;
        }
        if is_stopped(heard) {
            self.subghz.stop().await;
            if for_what == Listening::Decoded {
                page.text("\r\nPackets received ").number((*count).into()).text("\r\n");
            }
            return Next::Done;
        }
        match for_what {
            Listening::Decoded if !self.say_decoded(count, page) => return Next::More,
            Listening::Decoded => {}
            Listening::Pulses => {
                while page.room() > 32 {
                    match self.subghz.pulse() {
                        Some(Pulse::High(length)) => _ = page.text("+").number(length.into()).text(" "),
                        Some(Pulse::Low(length)) => _ = page.text("-").number(length.into()).text(" "),
                        Some(Pulse::Missed) => _ = page.text(". "),
                        None => return Next::At(now + LOOK_EVERY),
                    }
                    *count += 1;
                    if count.is_multiple_of(256) {
                        page.text("\r\n");
                    }
                }
                return Next::More;
            }
            Listening::Strength => {
                let strength = self.subghz.strength();
                page.text(if strength < 0 { "RSSI: -" } else { "RSSI: " });
                page.number((strength.unsigned_abs() / 10).into()).text(".");
                page.number((strength.unsigned_abs() % 10).into()).text("dbm\r");
                return Next::At(now + STRENGTH_EVERY);
            }
        }
        Next::At(now + LOOK_EVERY)
    }

    async fn decode_file(&mut self, path: &str, is_on: &mut bool, count: &mut u32, page: &mut Page<'_>) -> Next {
        if !*is_on {
            // Before the file, because the card does one thing at a time. They are said once it is sure that they are needed.
            let keys = self.subghz.load_keys().await;
            if let Err(trouble) = self.subghz.decode_file(path).await {
                say_trouble("subghz decode_raw", trouble, path, page);
                self.subghz.stop().await;
                return Next::Done;
            }
            *is_on = true;
            say_keys(keys, page);
            page.text("Listening at \x1b[0;33m").text(path).text("\x1b[0m.\r\n\r\n").text(STOP).text("\r\n");
            return Next::More;
        }
        if !self.say_decoded(count, page) || self.subghz.decode_more().await {
            return Next::More;
        }
        self.subghz.stop().await;
        page.text("\r\nPackets received \x1b[0;32m").number((*count).into()).text("\x1b[0m\r\n");
        Next::Done
    }

    /// A dot at a time, until all is sent.
    async fn go_on_sending(&mut self, now: u64, page: &mut Page<'_>) -> Next {
        if self.subghz.is_sending() {
            page.text(".");
            return Next::At(now + DOT_EVERY);
        }
        self.subghz.stop().await;
        Next::Done
    }

    async fn send_key(
        &mut self,
        radio: &mut Radio,
        frequency: u32,
        key: SimpleKey,
        is_on: &mut bool,
        now: u64,
        page: &mut Page<'_>,
    ) -> Next {
        if *is_on {
            return self.go_on_sending(now, page).await;
        }
        if !self.take(radio, frequency, true, page).await {
            return Next::Done;
        }
        *is_on = true;
        page.text("Transmitting at ").number(frequency.into()).text(", key ").digits(key.key.into(), 16, 1);
        page.text(", te ").number(key.pulse.into()).text(", repeat ").number(key.repeat.into()).text(" device ");
        page.number((*radio == Radio::Outside).into()).text(". ").text(STOP);
        if self.subghz.send_key(*radio, frequency, key).await {
            return self.go_on_sending(now, page).await;
        }
        self.subghz.stop().await;
        page.text("Transmission on this frequency is restricted by your settings/region\r\n");
        Next::Done
    }

    async fn send_file(
        &mut self,
        path: &str,
        repeat: u32,
        radio: Radio,
        step: &mut Step,
        now: u64,
        page: &mut Page<'_>,
    ) -> Next {
        match step {
            Step::Begins => {
                self.load_keys(page).await;
                let taken = self.subghz.take(radio).await;
                let mut protocol = [0; 32];
                match self.subghz.load(taken, path, repeat, &mut protocol).await {
                    Ok(_) if taken != radio => {
                        page.text("subghz tx_from_file: \x1b[0;31mError device not found\x1b[0m\r\n").text(NO_RADIO);
                    }
                    Ok(loaded) => {
                        page.text("Listening at \x1b[0;33m").text(path).text("\x1b[0m. Frequency=");
                        page.number(loaded.frequency.into()).text(", Protocol=").raw(&protocol[..loaded.protocol]);
                        page.text("\r\n\r\n").text(STOP).text("\r\n");
                        *step = Step::Loaded;
                        return Next::At(now + 200);
                    }
                    Err(trouble) => say_trouble("subghz tx_from_file:", trouble, path, page),
                }
            }
            Step::Loaded if self.subghz.send_loaded().await => {
                *step = Step::Sends;
                return self.go_on_sending(now, page).await;
            }
            Step::Loaded => {
                page.text("Transmission on this frequency is restricted in your settings/region\r\n");
            }
            Step::Sends => return self.go_on_sending(now, page).await,
        }
        self.subghz.stop().await;
        Next::Done
    }

    async fn send_carrier(&mut self, frequency: u32, is_on: &mut bool, page: &mut Page<'_>) -> Next {
        let mut radio = Radio::Inside;
        if *is_on || !self.take(&mut radio, frequency, true, page).await {
            return if *is_on { Next::Listen } else { Next::Done };
        }
        *is_on = true;
        if let Some(frequency) = self.subghz.send_carrier(frequency).await {
            page.text("Transmitting at frequency ").number(frequency.into()).text(" Hz\r\n").text(STOP);
            return Next::Listen;
        }
        self.subghz.stop().await;
        page.text("This frequency can only be used for RX in your settings/region\r\n");
        Next::Done
    }

    async fn encrypt(&mut self, what: Plain, names: &str, iv: &[u8; 16], page: &mut Page<'_>) -> Next {
        let mut names = Arguments::new(names);
        let (from, to) = (names.word().unwrap_or_default(), names.word().unwrap_or_default());
        match self.subghz.encrypt(what, from, to, iv).await {
            Ok(()) => {}
            Err(NotEncrypted::NotRead) => _ = page.text("Failed to load Keystore"),
            Err(NotEncrypted::NotWritten) => _ = page.text("Failed to save Keystore"),
        }
        Next::Done
    }

    async fn chat(
        &mut self,
        radio: &mut Radio,
        frequency: u32,
        step: &mut Talk,
        input: &mut Text<192>,
        output: &mut Text<256>,
        around: Around<'_, '_>,
    ) -> Next {
        if *step != Talk::Begins {
            return self.talk(step, input, output, around.heard, around.now, around.page).await;
        }
        if !self.start_chat(radio, frequency, around.page).await {
            return Next::Done;
        }
        *step = Talk::Joins;
        Next::More
    }

    async fn start_chat(&mut self, radio: &mut Radio, frequency: u32, page: &mut Page<'_>) -> bool {
        if !self.take(radio, frequency, true, page).await {
            return false;
        }
        if let Err(why) = self.subghz.start_chat(*radio, frequency).await {
            match why {
                NoChat::Barred => {
                    page.text("In your settings/region, only reception on this frequency (").number(frequency.into());
                    page.text(") is allowed,\r\nthe actual operation of the application is not possible\r\n ");
                }
                NoChat::NoRadio => _ = page.text("Startup error SubGhzChatWorker\r\n"),
            }
            self.subghz.stop().await;
            return false;
        }
        page.text("Receiving at frequency ").number(frequency.into()).text(" Hz\r\n").text(STOP);
        self.say_own_name(page);
        true
    }

    fn say_own_name(&self, page: &mut Page<'_>) {
        page.text("\x1b[0;33m").text(self.subghz.name()).text("\x1b[0m: ");
    }

    /// Sends what `write` puts together, and says if the radio took it.
    #[inline(never)]
    fn say(&mut self, write: impl FnOnce(&Self, &mut Page<'_>)) -> bool {
        let mut bytes = [0; 256];
        let mut line = Page::new(&mut bytes);
        write(self, &mut line);
        let length = line.len();
        self.subghz.say(&bytes[..length])
    }

    async fn talk(
        &mut self,
        step: &mut Talk,
        input: &mut Text<192>,
        output: &mut Text<256>,
        heard: &mut Heard,
        now: u64,
        page: &mut Page<'_>,
    ) -> Next {
        let is_said = match step {
            Talk::Begins => return Next::Done,
            Talk::Joins => self.say(|own, line| {
                line.text("\x1b[0;34m").text(own.subghz.name()).text(" joined chat.\x1b[0m\r\n");
            }),
            Talk::Leaves => self.say(|own, line| {
                line.text("\x1b[0;31m").text(own.subghz.name()).text(" left chat.\x1b[0m\r\n");
            }),
            Talk::Says => self.say(|own, line| {
                own.say_own_name(line);
                line.raw(input.bytes()).text("\r\n");
            }),
            Talk::Types => {
                *step = type_line(input, heard, page);
                *step != Talk::Types
            }
        };
        if !is_said {
            if *step == Talk::Types {
                self.show_others(input, output, page);
            }
            return Next::At(now + LOOK_EVERY);
        }
        match step {
            Talk::Leaves if page.is_empty() => {
                // It is on its way out by the time that this is reached.
                self.subghz.stop().await;
                page.text("\r\nExit chat\r\n");
                return Next::Done;
            }
            Talk::Says if page.is_empty() => {
                input.clear();
                self.say_own_name(page);
                *step = Talk::Types;
            }
            Talk::Joins => *step = Talk::Types,
            _ => {}
        }
        Next::More
    }

    /// The lines of others go above what the person types.
    #[inline(never)]
    fn show_others(&mut self, input: &Text<192>, output: &mut Text<256>, page: &mut Page<'_>) {
        const ROOM: usize = 80 + 256 + 192 + 64;
        if page.room() > ROOM
            && let Some(trouble) = self.subghz.chat_trouble()
        {
            page.text("\r").spaces(80).text("\r\x1b[0;31m");
            match trouble {
                ChatTrouble::Restricted => page.text("Not sent: your settings/region do not allow it here any more"),
                ChatTrouble::TimeUp { minutes } => {
                    page.text("Not sent: your region allows no more in this hour. Try again in ");
                    page.number(minutes.into()).text(" min")
                }
                ChatTrouble::Lost => page.text("Others said more than there was room for, and some of it is lost"),
                ChatTrouble::Gone => page.text("The radio does not answer. Press CTRL+C to stop"),
            };
            page.text("\x1b[0m\r\n");
            self.say_own_name(page);
            page.raw(input.bytes());
        }
        while page.room() > ROOM {
            let mut bytes = [0; 64];
            let count = self.subghz.hear(&mut bytes);
            if count == 0 {
                return;
            }
            for byte in &bytes[..count] {
                let has_room = output.push(*byte);
                if *byte == b'\n' || !has_room {
                    page.text("\r").spaces(80).text("\r ").raw(output.bytes());
                    page.text(if has_room { "" } else { "\r\n" });
                    self.say_own_name(page);
                    page.raw(input.bytes());
                    output.clear();
                }
            }
        }
    }
}

fn say_keys(keys: Keys, page: &mut Page<'_>) {
    for (name, text) in [
        ("keeloq_mfcodes", if keys.has_makers { "\x1b[0;32mOK" } else { "\x1b[0;31mERROR" }),
        ("keeloq_mfcodes_user", if keys.has_own { "\x1b[0;32mOK" } else { "\x1b[0;33mAbsent" }),
    ] {
        page.text("Load_keystore ").text(name).text(" ").text(text).text("\x1b[0m\r\n");
    }
}

/// What the person typed until the line is whole, or they leave.
fn type_line(input: &mut Text<192>, heard: &mut Heard, page: &mut Page<'_>) -> Talk {
    while let Some(byte) = heard.byte() {
        match byte {
            CTRL_C => {
                page.text("\r\n");
                return Talk::Leaves;
            }
            b'\r' => {
                page.text("\r\n");
                return Talk::Says;
            }
            b'\n' => {}
            _ if PRESSED.contains(&byte) => {
                if input.pop() {
                    page.text("\x1b[D\x1b[1P");
                }
            }
            _ => {
                if input.push(byte) {
                    page.raw(&[byte]);
                }
            }
        }
    }
    Talk::Types
}

fn say_trouble(command: &str, trouble: FileTrouble, path: &str, page: &mut Page<'_>) {
    page.text(command).text(" \x1b[0;31m").text(match trouble {
        FileTrouble::NoFile => "Error open file",
        FileTrouble::NoHead => "Missing or incorrect header",
        FileTrouble::WrongKind => "Type or version mismatch",
        FileTrouble::NoFrequency => "Missing Frequency",
        FileTrouble::BadFrequency => "Frequency not supported",
        FileTrouble::NoPreset => "Missing Preset",
        FileTrouble::UnknownPreset => "unknown preset",
        FileTrouble::PresetSize => "Custom_preset_data size error",
        FileTrouble::BadPreset => "Custom_preset_data read error",
        FileTrouble::NoProtocol => "Missing protocol",
        FileTrouble::NoSender => "Error transmitter",
        FileTrouble::BadKey => "Error deserialize protocol",
    });
    page.text("\x1b[0m");
    if trouble == FileTrouble::NoFile {
        page.text(" ").text(path);
    }
    page.text("\r\n");
}

/// The next number, which has to be there.
fn device(arguments: &mut Arguments<'_>) -> Option<Radio> {
    match arguments.number()? {
        1 => Some(Radio::Outside),
        _ => Some(Radio::Inside),
    }
}

impl<S: SubGhz, H: Has> Commands for SubGhzCommands<S, H> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    /// What only listens has a frequency when none is said. What sends is told all of it.
    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let is_debug = self.subghz.is_debug();
        let frequency = |arguments: &mut Arguments<'_>, name| {
            if arguments.is_empty() { Ok(COMMON) } else { arguments.number().ok_or(Wrong::Argument(name, FREQUENCY)) }
        };
        let listen = |radio, frequency, for_what| Run::Listen { radio, frequency, for_what, is_on: false, count: 0 };
        let both = |arguments: &mut Arguments<'_>, name| {
            if arguments.is_empty() {
                return Ok((COMMON, Radio::Inside));
            }
            let whole = *arguments;
            let read = arguments.number().and_then(|frequency| Some((frequency, device(arguments)?)));
            read.ok_or_else(|| {
                *arguments = whole;
                Wrong::Argument(name, FREQUENCY_AND_DEVICE)
            })
        };
        Ok(match arguments.word() {
            Some("chat") => {
                let (frequency, radio) = both(arguments, "subghz chat")?;
                Run::Chat { radio, frequency, step: Talk::Begins, input: Text::EMPTY, output: Text::EMPTY }
            }
            Some("tx") => {
                let mut after = *arguments;
                let mut read = || {
                    let (key, frequency) = (after.number_in(16)?, after.number()?);
                    let pulse = after.number().filter(|pulse| *pulse > 0)?;
                    let key = SimpleKey { key, pulse, repeat: after.number()? };
                    Some(Run::SendKey { radio: device(&mut after)?, frequency, key, is_on: false })
                };
                read().ok_or(TX)?
            }
            Some("rx") => {
                let (frequency, radio) = both(arguments, "subghz rx")?;
                listen(radio, frequency, Listening::Decoded)
            }
            Some("rx_raw") => listen(Radio::Inside, frequency(arguments, "subghz rx_raw")?, Listening::Pulses),
            Some("decode_raw") => {
                Run::DecodeFile { path: Name::of(arguments.word().unwrap_or(TEST_FILE))?, is_on: false, count: 0 }
            }
            Some("tx_from_file") => {
                let path = Name::of(arguments.word().ok_or(TX_FROM_FILE)?)?;
                let mut after = *arguments;
                let mut read = || Some((after.number()?, device(&mut after)?));
                let (repeat, radio) =
                    if arguments.is_empty() { (REPEAT, Radio::Inside) } else { read().ok_or(TX_FROM_FILE)? };
                Run::SendFile { path, repeat, radio, step: Step::Begins }
            }
            Some("tx_carrier") if is_debug => {
                let frequency = arguments.number().ok_or(Wrong::Argument("subghz tx_carrier", FREQUENCY))?;
                Run::SendCarrier { frequency, is_on: false }
            }
            Some("rx_carrier") if is_debug => {
                listen(Radio::Inside, frequency(arguments, "subghz rx_carrier")?, Listening::Strength)
            }
            Some(word @ ("encrypt_keeloq" | "encrypt_raw")) if is_debug => {
                let (names, mut iv) = (Name::of(arguments.rest())?, [0; 16]);
                let has_names = arguments.word().is_some() && arguments.word().is_some();
                if !has_names || arguments.bytes(&mut iv).is_none() {
                    return Ok(Run::Usage { is_shown: false });
                }
                Run::Encrypt { what: if word == "encrypt_raw" { Plain::Raw } else { Plain::Keys }, names, iv }
            }
            _ => Run::Usage { is_shown: false },
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Usage { .. } => Effect::Open,
            Run::DecodeFile { .. } => Effect::Reads,
            Run::Listen { .. } => Effect::Listens,
            Run::Encrypt { .. } => Effect::Changes,
            Run::SendKey { .. } | Run::SendFile { .. } | Run::SendCarrier { .. } | Run::Chat { .. } => Effect::Sends,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Listen { .. } | Run::Chat { .. } => Hears::All,
            Run::SendKey { .. } | Run::SendFile { .. } | Run::SendCarrier { .. } => Hears::OnlyStop,
            Run::Usage { .. } | Run::DecodeFile { .. } | Run::Encrypt { .. } => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let now = around.now;
        let next = match run {
            Run::Usage { is_shown } => {
                around.page.text(if *is_shown { DEBUG_USAGE } else { USAGE });
                if *is_shown || !self.subghz.is_debug() {
                    return Next::Done;
                }
                *is_shown = true;
                return Next::More;
            }
            Run::Listen { radio, frequency, for_what, is_on, count } => {
                only!(H::LISTENS, self.listen(radio, *frequency, *for_what, is_on, count, around))
            }
            Run::DecodeFile { path, is_on, count } => {
                only!(H::LISTENS, self.decode_file(path.text(), is_on, count, around.page))
            }
            Run::SendKey { radio, frequency, key, is_on } => {
                only!(H::SENDS, self.send_key(radio, *frequency, *key, is_on, now, around.page))
            }
            Run::SendFile { path, repeat, radio, step } => {
                only!(H::SENDS_FILES, self.send_file(path.text(), *repeat, *radio, step, now, around.page))
            }
            Run::SendCarrier { frequency, is_on } => {
                only!(H::SENDS, self.send_carrier(*frequency, is_on, around.page))
            }
            Run::Chat { radio, frequency, step, input, output } => {
                only!(H::TALKS, self.chat(radio, *frequency, step, input, output, around))
            }
            Run::Encrypt { what, names, iv } => {
                only!(H::ENCRYPTS, self.encrypt(*what, names.text(), iv, around.page))
            }
        };
        next.unwrap_or(Next::Done)
    }

    /// It can be dropped where it takes the radio or starts to send, so it ends all, whatever it knows of.
    async fn stop(&mut self, run: &mut Run) {
        if !matches!(run, Run::Usage { .. } | Run::Encrypt { .. }) {
            self.subghz.stop().await;
        }
    }
}
