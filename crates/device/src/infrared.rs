// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Wrong};

use crate::kept::Name;

/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 50;
/// What the diode and its driver can do, in hertz.
const FREQUENCIES: core::ops::RangeInclusive<u32> = 10_000..=1_000_000;

/// The eye and the diode, and the files with remotes.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Infrared {
    /// Whether something else uses it.
    fn is_busy(&self) -> bool;
    /// By number, in the order in which they are listed.
    fn protocol(&self, number: usize) -> Option<Protocol>;

    /// From here on [`Infrared::heard`] has what comes, decoded or only as pulses.
    fn listen(&mut self, decodes: bool);
    fn heard(&mut self) -> Option<Signal>;
    /// The next one of the last signal that has no protocol, in microseconds. It starts with the light on.
    async fn pulse(&mut self) -> Option<u32>;

    /// Forgets the pulses that were added.
    fn clear(&mut self);
    /// One more for [`Infrared::send_raw`]. Says if there was room.
    fn add(&mut self, pulse: u32) -> bool;
    /// In hertz and percent. The pulses are those that were added.
    fn send_raw(&mut self, frequency: u32, duty: u8);
    fn send(&mut self, message: Message);
    fn is_sending(&self) -> bool;
    /// Ends listening, sending and decoding.
    fn stop(&mut self);

    /// The name of a remote for many devices, in `into`, and its length.
    async fn remote(&mut self, number: usize, into: &mut [u8]) -> Option<usize>;
    /// The same for a signal of such a remote. Each name comes once, also when many signals have it.
    async fn signal(&mut self, remote: &str, number: usize, into: &mut [u8]) -> Result<Option<usize>, NoRemote>;
    /// How many signals of a remote have this name.
    async fn count(&mut self, remote: &str, signal: &str) -> Result<u32, NoRemote>;
    /// Starts to send one of them.
    async fn send_one(&mut self, remote: &str, signal: &str, number: u32);

    /// Opens a file with signals, to find the protocol of each that is only pulses, and the file where they go then. It can
    /// be one remote or one for many devices, and the new file is of the same kind.
    async fn decode(&mut self, from: &str, to: Option<&str>) -> Result<(), NotDecoded>;
    /// The next thing that it finds there, with a name in `into`.
    async fn decoded(&mut self, into: &mut [u8]) -> Decoded;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocol {
    pub name: &'static str,
    /// How many bits these have.
    pub address: u8,
    pub command: u8,
}

/// What a remote says when a button is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    /// The number of its [`Protocol`].
    pub protocol: usize,
    pub address: u32,
    pub command: u32,
    /// The button is still held.
    pub is_repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Message(Message),
    /// So many pulses that nobody knows.
    Raw(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRemote;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotDecoded {
    NoFile,
    /// It is not a file with signals.
    BadHead,
    /// The file where they go cannot be made.
    NotMade,
    /// It is there, and takes nothing.
    NotWritten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    /// A signal with a name of this length starts.
    Raw {
        name: usize,
        pulses: usize,
    },
    /// What it was.
    Message(Message),
    /// It has a protocol already.
    Known,
    /// It is no signal, and it ends here.
    Invalid,
    /// The signal with a name of this length was not written, and it ends here.
    NotSaved {
        name: usize,
        /// Its place in the file, from 0.
        number: usize,
    },
    /// The card gives or takes no more, and it ends here.
    NotWritten,
    End,
}

const LIST: List = List::These(&[Command::new("ir", "<cmd> <args>", "Receives infrared signals, or sends them")
    .words(&["decode", "rx", "tx", "universal"])
    .alone()]);

const NOT_WRITTEN: &str = "Failed to write to the output file: \"";

const USAGE: &str = "Usage:\r\n\
    \tir rx [raw]\r\n\
    \tir tx <protocol> <address> <command>\r\n\
    \t<command> and <address> are hex-formatted\r\n\
    \tAvailable protocols:";
const MORE_USAGE: &str = "\r\n\
    \tRaw format:\r\n\
    \tir tx RAW F:<frequency> DC:<duty_cycle> <sample0> <sample1>...\r\n\
    \tFrequency (10000 - 1000000), Duty cycle (0 - 100), max 512 samples\r\n\
    \tir decode <input_file> [<output_file>]\r\n\
    \tir universal <remote_name> <signal_name>\r\n\
    \tir universal list <remote_name>\r\n\
    \tAvailable universal remotes: ";
/// The most that a line with a message or a name takes.
const LINE: usize = 160;

/// `ir`.
pub struct InfraredCommands<I> {
    infrared: I,
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Usage {
        is_wrong: bool,
        /// The number of the next remote.
        remote: Option<usize>,
    },
    Listen {
        decodes: bool,
        is_on: bool,
        /// How many pulses are left of the signal that is shown.
        shown: Option<usize>,
    },
    Send {
        what: What,
        is_on: bool,
    },
    /// The names of the signals of a remote.
    Signals {
        remote: Name,
        next: usize,
    },
    /// The remote and the signal are one after the other.
    Universal {
        names: Name,
        /// The next one, and how many there are.
        at: Option<(u32, u32)>,
    },
    /// The two files are one after the other.
    Decode {
        names: Name,
        is_on: bool,
    },
}

#[derive(Clone, Copy)]
pub enum What {
    Message(Message),
    Raw { frequency: u32, duty: u8 },
}

impl<I: Infrared> InfraredCommands<I> {
    pub const fn new(infrared: I) -> Self {
        Self { infrared }
    }

    fn protocols(&self) -> impl Iterator<Item = Protocol> + '_ {
        (0..).map_while(|number| self.infrared.protocol(number))
    }

    /// `NEC 04 1a`.
    fn read_message(&self, arguments: &mut Arguments<'_>) -> Option<Message> {
        let name = arguments.word()?;
        let (protocol, about) = self.protocols().enumerate().find(|(_, protocol)| protocol.name == name)?;
        let mut number =
            |bits: u8| arguments.number_in(16).filter(|number| number.checked_shr(bits.into()).unwrap_or(0) == 0);
        Some(Message { protocol, address: number(about.address)?, command: number(about.command)?, is_repeat: false })
    }

    /// `RAW F:38000 DC:33 900 450`. What does not fit in what the diode can do is put to its closest.
    fn read_raw(&mut self, arguments: &mut Arguments<'_>) -> Option<What> {
        arguments.word().filter(|word| *word == "RAW")?;
        let mut part = |name| Arguments::new(arguments.word()?.strip_prefix(name)?).number();
        let (frequency, duty) = (part("F:")?, part("DC:")?);
        self.infrared.clear();
        let mut count = 0;
        while let Some(pulse) = arguments.number().filter(|pulse| *pulse > 0) {
            if !self.infrared.add(pulse) {
                break;
            }
            count += 1;
        }
        let duty = if let 1..=100 = duty { duty as u8 } else { 33 };
        let frequency = frequency.clamp(*FREQUENCIES.start(), *FREQUENCIES.end());
        (count > 0).then_some(What::Raw { frequency, duty })
    }

    async fn usage(&mut self, is_wrong: bool, remote: &mut Option<usize>, page: &mut Page<'_>) -> Next {
        let mut next = match *remote {
            Some(next) => next,
            None => {
                page.text(if is_wrong { "Wrong arguments.\r\n" } else { "" }).text(USAGE);
                for protocol in self.protocols() {
                    page.text(" ").text(protocol.name);
                }
                page.text(MORE_USAGE);
                *remote = Some(0);
                return Next::More;
            }
        };
        while page.room() > LINE {
            let Some(count) = self.infrared.remote(next, page.spare()).await else {
                page.text(if next == 0 { "" } else { "\r\n" });
                return Next::Done;
            };
            page.keep(count);
            page.text(" ");
            next += 1;
        }
        *remote = Some(next);
        Next::More
    }

    async fn listen(
        &mut self,
        decodes: bool,
        is_on: &mut bool,
        shown: &mut Option<usize>,
        now: u64,
        page: &mut Page<'_>,
    ) -> Next {
        if !*is_on {
            *is_on = true;
            page.text("Receiving ").text(if decodes { "" } else { "RAW" });
            page.text(" INFRARED...\r\nPress Ctrl+C to abort\r\n");
            self.infrared.listen(decodes);
        }
        while page.room() > LINE {
            if let Some(left) = *shown {
                let pulse = if left > 0 { self.infrared.pulse().await } else { None };
                *shown = pulse.map(|_| left - 1);
                match pulse {
                    Some(pulse) => _ = page.number(pulse.into()).text(" "),
                    None => _ = page.text("\r\n"),
                }
                continue;
            }
            match self.infrared.heard() {
                None => return Next::At(now + LOOK_EVERY),
                Some(Signal::Raw(count)) => {
                    page.text("RAW, ").number(count as u64).text(" samples:\r\n");
                    *shown = Some(count);
                }
                Some(Signal::Message(message)) => {
                    let Some(protocol) = self.infrared.protocol(message.protocol) else { continue };
                    page.text(protocol.name).text(", A:0x");
                    let digits = |bits: u8| usize::from(bits.div_ceil(4));
                    upper(message.address, digits(protocol.address), page);
                    page.text(", C:0x");
                    upper(message.command, digits(protocol.command), page);
                    page.text(if message.is_repeat { " R\r\n" } else { "\r\n" });
                }
            }
        }
        Next::More
    }

    async fn signals(&mut self, remote: &str, next: &mut usize, page: &mut Page<'_>) -> Next {
        while page.room() > LINE {
            // The name goes after what comes before it.
            let before = if *next == 0 { "Valid signals:\r\n\t" } else { "\t" };
            match self.infrared.signal(remote, *next, &mut page.spare()[before.len()..]).await {
                Err(NoRemote) => {
                    page.text("Invalid remote name.\r\n");
                    return Next::Done;
                }
                Ok(None) => {
                    page.text(if *next == 0 { "Valid signals:\r\n" } else { "" });
                    return Next::Done;
                }
                Ok(Some(count)) => {
                    page.text(before).keep(count);
                    page.text("\r\n");
                }
            }
            *next += 1;
        }
        Next::More
    }

    async fn universal(&mut self, names: &str, at: &mut Option<(u32, u32)>, now: u64, page: &mut Page<'_>) -> Next {
        let mut names = Arguments::new(names);
        let (remote, signal) = (names.word().unwrap_or_default(), names.word().unwrap_or_default());
        let (next, count) = match at {
            Some(at) => at,
            None => match self.infrared.count(remote, signal).await {
                Err(NoRemote) => {
                    page.text("Invalid remote name.\r\n");
                    return Next::Done;
                }
                Ok(0) => {
                    page.text("Invalid signal name.\r\n");
                    return Next::Done;
                }
                Ok(count) => {
                    page.text("Sending ").number(count.into()).text(" signal(s)...\r\nPress Ctrl-C to stop.\r\n");
                    at.insert((0, count))
                }
            },
        };
        if self.infrared.is_sending() {
            return Next::At(now + LOOK_EVERY);
        }
        if *next > 0 {
            let percent = u64::from(*next - 1) * 100 / u64::from(*count);
            page.text("\r").number(percent).text("% complete.");
        }
        if *next == *count {
            page.text("\r100% complete.");
            return Next::Done;
        }
        *next += 1;
        self.infrared.send_one(remote, signal, *next - 1).await;
        Next::At(now + LOOK_EVERY)
    }

    async fn decode(&mut self, names: &str, is_on: &mut bool, page: &mut Page<'_>) -> Next {
        if !*is_on {
            let mut names = Arguments::new(names);
            let (from, to) = (names.quoted().unwrap_or_default(), names.quoted());
            *is_on = true;
            let result = self.infrared.decode(from, to).await;
            if let (Some(to), Ok(()) | Err(NotDecoded::NotMade | NotDecoded::NotWritten)) = (to, result) {
                page.text("Writing output to file: \"").text(to).text("\"\r\n");
            }
            let (text, name) = match result {
                Ok(()) => return Next::More,
                Err(NotDecoded::NoFile) => ("Failed to open file for reading: \"", from),
                Err(NotDecoded::BadHead) => ("Invalid or corrupted input file: \"", from),
                Err(NotDecoded::NotMade) => ("Failed to open file for writing: \"", to.unwrap_or_default()),
                Err(NotDecoded::NotWritten) => (NOT_WRITTEN, to.unwrap_or_default()),
            };
            page.text(text).text(name).text("\"\r\n");
            return Next::Done;
        }
        const BEFORE: &str = "Failed to save signal: \"";
        while page.room() > LINE {
            let found = self.infrared.decoded(&mut page.spare()[BEFORE.len()..][..LINE / 2]).await;
            let mut name = |before: &str, count: usize| {
                page.spare().copy_within(BEFORE.len()..BEFORE.len() + count, before.len());
                page.text(before).keep(count);
            };
            match found {
                Decoded::Raw { name: count, pulses } => {
                    name("Raw signal: ", count);
                    page.text(", ").number(pulses as u64).text(" samples\r\n");
                }
                Decoded::Message(message) => {
                    let protocol = self.infrared.protocol(message.protocol).map_or("", |protocol| protocol.name);
                    page.text("Protocol: ").text(protocol).text(" address: 0x");
                    upper(message.address, 1, page);
                    page.text(" command: 0x");
                    upper(message.command, 1, page);
                    page.text(if message.is_repeat { " R\r\n" } else { " \r\n" });
                }
                Decoded::Known => _ = page.text("Skipping decoded signal\r\n"),
                Decoded::Invalid => {
                    page.text("Invalid signal\r\n");
                    return Next::Done;
                }
                Decoded::NotSaved { name: count, number } => {
                    name(BEFORE, count);
                    page.text("\" index: ").number(number as u64).text("\r\n");
                    return Next::Done;
                }
                Decoded::NotWritten => {
                    let mut names = Arguments::new(names);
                    let (_, to) = (names.quoted(), names.quoted());
                    if let Some(to) = to {
                        page.text(NOT_WRITTEN).text(to).text("\"\r\n");
                    }
                    return Next::Done;
                }
                Decoded::End => {
                    page.text("File successfully decoded.\r\n");
                    return Next::Done;
                }
            }
        }
        Next::More
    }
}

/// A number with large letters, and zeros before it up to this many digits.
fn upper(number: u32, width: usize, page: &mut Page<'_>) {
    let digits = (u32::BITS - number.leading_zeros()).div_ceil(4) as usize;
    for place in (0..digits.max(width).max(1)).rev() {
        let half = number.checked_shr(4 * place as u32).unwrap_or(0) & 15;
        page.raw(&[b"0123456789ABCDEF"[half as usize]]);
    }
}

impl<I: Infrared> Commands for InfraredCommands<I> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    fn start(&mut self, _: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        const WRONG: Run = Run::Usage { is_wrong: true, remote: None };
        if self.infrared.is_busy() {
            return Err(Wrong::Say("INFRARED is busy. Exiting."));
        }
        let word = arguments.word().unwrap_or_default();
        // A longer word that starts with one of these is taken for it.
        Ok(match word {
            _ if word.starts_with("rx") => match arguments.rest() {
                "" => Run::Listen { decodes: true, is_on: false, shown: None },
                "raw" => Run::Listen { decodes: false, is_on: false, shown: None },
                _ => WRONG,
            },
            _ if word.starts_with("tx") => {
                let message = self.read_message(&mut { *arguments }).map(What::Message);
                match message.or_else(|| self.read_raw(arguments)) {
                    Some(what) => Run::Send { what, is_on: false },
                    None => WRONG,
                }
            }
            _ if word.starts_with("decode") => {
                let mut after = *arguments;
                if after.quoted().is_none() {
                    return Ok(WRONG);
                }
                Run::Decode { names: Name::of(arguments.rest())?, is_on: false }
            }
            _ if word.starts_with("universal") => {
                let mut words = *arguments;
                match (words.word(), words.word()) {
                    (None, _) => WRONG,
                    (Some("list"), None) => return Err(Wrong::Say("Missing remote name.\r\n")),
                    (Some("list"), Some(remote)) => Run::Signals { remote: Name::of(remote)?, next: 0 },
                    (Some(_), None) => return Err(Wrong::Say("Missing signal name.\r\n")),
                    (Some(_), Some(_)) => Run::Universal { names: Name::of(arguments.rest())?, at: None },
                }
            }
            _ => Run::Usage { is_wrong: false, remote: None },
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Usage { .. } | Run::Signals { .. } => Effect::Reads,
            Run::Listen { .. } => Effect::Listens,
            Run::Decode { .. } => Effect::Changes,
            Run::Send { .. } | Run::Universal { .. } => Effect::Sends,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Listen { .. } | Run::Universal { .. } => Hears::OnlyStop,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, page, .. } = around;
        match run {
            Run::Usage { is_wrong, remote } => self.usage(*is_wrong, remote, page).await,
            Run::Listen { decodes, is_on, shown } => self.listen(*decodes, is_on, shown, now, page).await,
            Run::Send { what, is_on } => {
                if !*is_on {
                    *is_on = true;
                    match *what {
                        What::Message(message) => self.infrared.send(message),
                        What::Raw { frequency, duty } => self.infrared.send_raw(frequency, duty),
                    }
                }
                if self.infrared.is_sending() { Next::At(now + LOOK_EVERY) } else { Next::Done }
            }
            Run::Signals { remote, next } => self.signals(remote.text(), next, page).await,
            Run::Universal { names, at } => self.universal(names.text(), at, now, page).await,
            Run::Decode { names, is_on } => {
                let next = self.decode(names.text(), is_on, page).await;
                if next == Next::Done {
                    self.infrared.stop();
                }
                next
            }
        }
    }

    async fn stop(&mut self, run: &mut Run) {
        match run {
            Run::Listen { is_on: true, .. }
            | Run::Send { is_on: true, .. }
            | Run::Decode { is_on: true, .. }
            | Run::Universal { at: Some(_), .. } => self.infrared.stop(),
            _ => {}
        }
    }
}
