// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Heard, Hears, List, Next, Page, Row, Wrong, commands,
};

use crate::kept::{Name, is_stopped};

/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 100;
/// The most that a tag of any kind holds, in bytes.
pub const LONGEST_TAG: usize = 32;

/// The coil for tags of 125 kHz.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Rfid {
    /// By number, in the order in which they are listed.
    fn kind(&self, number: usize) -> Option<TagKind>;
    /// What the bytes of a tag mean, for a person. Lines end with `\n`. Says how much of `into` has something.
    fn describe(&self, tag: &Tag, into: &mut [u8]) -> usize;

    fn read(&mut self, wave: Wave);
    fn found(&mut self) -> Option<Tag>;
    /// Writes to each blank that comes.
    fn write(&mut self, tag: &Tag);
    fn written(&mut self) -> Option<Written>;
    fn emulate(&mut self, tag: &Tag);

    /// Writes all pulses that come to this file, until it is stopped.
    async fn read_raw(&mut self, wave: Wave, path: &str);
    /// False when there is no such file.
    async fn emulate_raw(&mut self, path: &str) -> bool;
    /// What went wrong with the pulses since the last time.
    fn trouble(&mut self) -> Option<Trouble>;

    /// Opens a file with pulses, and looks for a tag in it from its start.
    async fn analyze(&mut self, path: &str) -> Result<RawHead, NotRaw>;
    async fn pulse(&mut self) -> Pulse;

    /// Ends any of these. What was read into a file stays.
    async fn stop(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagKind {
    pub name: &'static str,
    /// In bytes.
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    /// The number of its [`TagKind`].
    pub kind: usize,
    /// The rest is zeros, when there are less.
    pub bytes: [u8; LONGEST_TAG],
}

/// How the tag answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    /// Both, in turns.
    Any,
    Ask,
    Psk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    Done,
    /// There is no blank for this kind.
    NoBlank,
    /// This one did not take it. It goes on, for another one.
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It ended because of the file.
    BadFile,
    /// The card was too slow, and some pulses are missing.
    Missed,
}

/// The two numbers at the start of a file with pulses, in millionths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawHead {
    /// Of a hertz.
    pub frequency: u64,
    /// The part of a wave that is on.
    pub duty: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRaw {
    NoFile,
    BadHead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    /// How long it is on, and then with the time that it is off, in microseconds. `tag` is what it all was, when this is
    /// the last that it takes to know.
    Pair {
        on: u32,
        whole: u32,
        tag: Option<Tag>,
    },
    End,
    /// The file has something else here.
    Bad,
}

pub const LIST: List = commands![
    Row::new("rfid", "<cmd> <args>", "Reads a 125 kHz tag, writes it or acts as it")
        .words(&["emulate", "raw_analyze", "raw_emulate", "raw_read", "read", "write"])
        .alone()
];

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    rfid read <optional: normal | indala>         - read in ASK/PSK mode\r\n\
    rfid <write | emulate> <key_type> <key_data>  - write or emulate a card\r\n\
    rfid raw_read <ask | psk> <filename>          - read and save raw data to a file\r\n\
    rfid raw_emulate <filename>                   - emulate raw data (not very useful, but helps debug protocols)\r\n\
    rfid raw_analyze <filename>                   - outputs raw data to the cli and tries to decode it (useful for protocol development)\r\n",
);
const WAVES: [(&str, Wave); 4] = [("normal", Wave::Ask), ("ask", Wave::Ask), ("indala", Wave::Psk), ("psk", Wave::Psk)];
const ABORT: &str = "Press Ctrl+C to abort\r\n";
/// The most that a line about a pulse or a kind takes.
const LINE: usize = 96;

/// `rfid`.
pub struct RfidCommands<R> {
    rfid: R,
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    /// All the kinds, after a name that none of them has.
    Kinds {
        name: Name,
        next: usize,
    },
    /// The number of a kind, for which the bytes are not right.
    WrongSize(usize),
    Read {
        wave: Wave,
        is_on: bool,
    },
    Write {
        tag: Tag,
        is_on: bool,
    },
    Emulate {
        tag: Tag,
        is_on: bool,
    },
    Raw {
        path: Name,
        /// None to emulate it.
        reads: Option<Wave>,
        is_on: bool,
        has_missed: bool,
    },
    Analyze {
        path: Name,
        sums: Option<Sums>,
    },
}

/// Of all pulses of a file.
#[derive(Clone, Copy)]
pub struct Sums {
    head: RawHead,
    strange: u32,
    on: u32,
    whole: u32,
}

impl<R: Rfid> RfidCommands<R> {
    pub const fn new(rfid: R) -> Self {
        Self { rfid }
    }

    fn kinds(&self) -> impl Iterator<Item = TagKind> + '_ {
        (0..).map_while(|number| self.rfid.kind(number))
    }

    fn read_tag(&self, arguments: &mut Arguments<'_>) -> Result<Result<Tag, Run>, Wrong> {
        let name = arguments.word().ok_or(USAGE)?;
        if arguments.is_empty() {
            return Err(USAGE);
        }
        let Some((number, kind)) = self.kinds().enumerate().find(|(_, kind)| kind.name == name) else {
            return Ok(Err(Run::Kinds { name: Name::of(name)?, next: 0 }));
        };
        let mut tag = Tag { kind: number, bytes: [0; LONGEST_TAG] };
        let bytes = tag.bytes.get_mut(..kind.size).and_then(|bytes| arguments.bytes(bytes));
        Ok(bytes.map(|()| tag).ok_or(Run::WrongSize(number)))
    }

    /// The name and the bytes, and then what they mean.
    #[inline(never)]
    fn say_tag(&self, tag: &Tag, between: &str, ends: [&str; 2], page: &mut Page<'_>) {
        let Some(kind) = self.rfid.kind(tag.kind) else { return };
        page.text(kind.name).text(ends[0]);
        for (number, byte) in tag.bytes.iter().take(kind.size).enumerate() {
            page.text(if number > 0 { between } else { "" }).hex(&[*byte]);
        }
        page.text(ends[1]).text("\r\n");
        let count = self.rfid.describe(tag, page.spare());
        if count > 0 {
            page.keep(count);
            page.text("\r\n");
        }
    }

    async fn read(&mut self, wave: Wave, is_on: &mut bool, now: u64, heard: &mut Heard, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            page.text("Reading RFID...\r\n").text(ABORT);
            self.rfid.read(wave);
            return Next::At(now + LOOK_EVERY);
        }
        let tag = self.rfid.found();
        if tag.is_none() && !is_stopped(heard) {
            return Next::At(now + LOOK_EVERY);
        }
        self.rfid.stop().await;
        if let Some(tag) = tag {
            self.say_tag(&tag, "", [" ", ""], page);
        }
        page.text("Reading stopped\r\n");
        Next::Done
    }

    async fn write(&mut self, tag: &Tag, is_on: &mut bool, now: u64, heard: &mut Heard, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            page.text("Writing RFID...\r\n").text(ABORT);
            self.rfid.write(tag);
            return Next::At(now + LOOK_EVERY);
        }
        let is_over = match self.rfid.written() {
            Some(Written::Done) => {
                page.text("Written!\r\n");
                true
            }
            Some(Written::NoBlank) => {
                page.text("This protocol cannot be written.\r\n");
                true
            }
            Some(Written::Refused) => {
                page.text("Seems this fob cannot be written.\r\n");
                false
            }
            None => false,
        };
        if !is_over && !is_stopped(heard) {
            return Next::At(now + LOOK_EVERY);
        }
        self.rfid.stop().await;
        page.text("Writing stopped\r\n");
        Next::Done
    }

    async fn pulses(&mut self, sums: &mut Sums, page: &mut Page<'_>) -> Next {
        let mut tag = None;
        while tag.is_none() {
            if page.room() < LINE {
                return Next::More;
            }
            match self.rfid.pulse().await {
                Pulse::Pair { on, whole, tag: found } => {
                    let is_strange = on > whole || on == 0;
                    say_pair(on, whole, page);
                    say_pair(on, whole.wrapping_sub(on), page);
                    page.text(if is_strange { " <<----" } else { "" });
                    if let Some(kind) = found.and_then(|tag| self.rfid.kind(tag.kind)) {
                        page.text(" <FOUND ").text(kind.name).text(">");
                    }
                    page.text("\r\n");
                    sums.strange += u32::from(is_strange);
                    (sums.on, sums.whole) = (sums.on.wrapping_add(on), sums.whole.wrapping_add(whole));
                    tag = found;
                }
                Pulse::Bad => {
                    page.text("Failed to read pair\r\n");
                    break;
                }
                Pulse::End => break,
            }
        }
        self.rfid.stop().await;
        self.say_sums(sums, tag, page);
        Next::Done
    }

    #[inline(never)]
    fn say_sums(&self, sums: &Sums, tag: Option<Tag>, page: &mut Page<'_>) {
        let average = (u64::from(sums.on) * 1_000_000 + u64::from(sums.whole) / 2).checked_div(sums.whole.into());
        for (name, number, is_part) in [
            ("   Frequency: ", sums.head.frequency, true),
            ("  Duty Cycle: ", sums.head.duty, true),
            ("       Warns: ", sums.strange.into(), false),
            ("   Pulse sum: ", sums.on.into(), false),
            ("Duration sum: ", sums.whole.into(), false),
            ("     Average: ", average.unwrap_or(0), true),
        ] {
            page.text(name);
            if is_part {
                page.number(number / 1_000_000).text(".").digits(number % 1_000_000, 10, 6);
            } else {
                page.number(number);
            }
            page.text("\r\n");
        }
        page.text("    Protocol: ");
        match tag {
            Some(tag) => self.say_tag(&tag, " ", [" [", "]"], page),
            None => _ = page.text("not found\r\n"),
        }
    }
}

/// `[256 512]`, with spaces after it up to a column.
fn say_pair(first: u32, second: u32, page: &mut Page<'_>) {
    let before = page.len();
    page.text("[").number(first.into()).text(" ").number(second.into()).text("]");
    page.spaces(16usize.saturating_sub(page.len() - before));
}

impl<R: Rfid> Commands for RfidCommands<R> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let word = arguments.word().ok_or(USAGE)?;
        Ok(match word {
            "read" if arguments.is_empty() => Run::Read { wave: Wave::Any, is_on: false },
            "read" => Run::Read { wave: arguments.one_of(&WAVES).ok_or(USAGE)?, is_on: false },
            "write" => match self.read_tag(arguments)? {
                Ok(tag) => Run::Write { tag, is_on: false },
                Err(run) => run,
            },
            "emulate" => match self.read_tag(arguments)? {
                Ok(tag) => Run::Emulate { tag, is_on: false },
                Err(run) => run,
            },
            "raw_read" | "raw_emulate" | "raw_analyze" => {
                let reads = match word {
                    "raw_read" => Some(arguments.one_of(&WAVES).ok_or(USAGE)?),
                    _ => None,
                };
                let path = Name::of(arguments.quoted().ok_or(USAGE)?)?;
                match word {
                    "raw_analyze" => Run::Analyze { path, sums: None },
                    _ => Run::Raw { path, reads, is_on: false, has_missed: false },
                }
            }
            _ => return Err(USAGE),
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Kinds { .. } | Run::WrongSize(_) => Effect::Open,
            Run::Analyze { .. } => Effect::Reads,
            Run::Read { .. } => Effect::Listens,
            Run::Raw { reads: Some(_), .. } => Effect::Changes,
            Run::Emulate { .. } | Run::Raw { reads: None, .. } => Effect::Sends,
            Run::Write { .. } => Effect::WritesTag,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Read { .. } | Run::Write { .. } | Run::Emulate { .. } | Run::Raw { .. } => Hears::All,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        match run {
            Run::Kinds { name, next } => {
                if *next == 0 {
                    page.text("Unknown protocol: ").text(name.text()).text("\r\nAvailable protocols:\r\n");
                }
                while page.room() > LINE {
                    let Some(kind) = self.rfid.kind(*next) else { return Next::Done };
                    page.text("\t").text(kind.name).text(", ").number(kind.size as u64).text(" bytes long\r\n");
                    *next += 1;
                }
                Next::More
            }
            Run::WrongSize(number) => {
                if let Some(kind) = self.rfid.kind(*number) {
                    page.text(kind.name).text(" data needs to be ").number(kind.size as u64).text(" bytes long\r\n");
                }
                Next::Done
            }
            Run::Read { wave, is_on } => self.read(*wave, is_on, now, heard, page).await,
            Run::Write { tag, is_on } => self.write(tag, is_on, now, heard, page).await,
            Run::Emulate { tag, is_on } => {
                if !*is_on {
                    *is_on = true;
                    page.text("Emulating RFID...\r\n").text(ABORT);
                    self.rfid.emulate(tag);
                }
                if !is_stopped(heard) {
                    return Next::Listen;
                }
                self.rfid.stop().await;
                page.text("Emulation stopped\r\n");
                Next::Done
            }
            Run::Raw { path, reads, is_on, has_missed } => {
                if !*is_on {
                    *is_on = true;
                    match reads {
                        Some(wave) => self.rfid.read_raw(*wave, path.text()).await,
                        None if self.rfid.emulate_raw(path.text()).await => {}
                        None => {
                            *is_on = false;
                            page.text("File not found: \"").text(path.text()).text("\"\r\n");
                            return Next::Done;
                        }
                    }
                }
                let trouble = self.rfid.trouble();
                match trouble {
                    Some(Trouble::BadFile) => _ = page.text("File is not RFID raw file\r\n"),
                    Some(Trouble::Missed) if !*has_missed => {
                        *has_missed = true;
                        page.text("Overrun\r\n");
                    }
                    _ => {}
                }
                if trouble != Some(Trouble::BadFile) && !is_stopped(heard) {
                    return Next::At(now + LOOK_EVERY);
                }
                self.rfid.stop().await;
                if *has_missed {
                    page.text("An overrun occurred during ");
                    page.text(if reads.is_some() { "read\r\n" } else { "emulation\r\n" });
                }
                Next::Done
            }
            Run::Analyze { path, sums } => {
                let sums = match sums {
                    Some(sums) => sums,
                    None => match self.rfid.analyze(path.text()).await {
                        Ok(head) => sums.insert(Sums { head, strange: 0, on: 0, whole: 0 }),
                        Err(wrong) => {
                            page.text(match wrong {
                                NotRaw::NoFile => "Failed to open file\r\n",
                                NotRaw::BadHead => "Invalid header\r\n",
                            });
                            return Next::Done;
                        }
                    },
                };
                self.pulses(sums, page).await
            }
        }
    }

    async fn stop(&mut self, run: &mut Run) {
        let is_on = match run {
            Run::Kinds { .. } | Run::WrongSize(_) => false,
            Run::Read { is_on, .. } | Run::Write { is_on, .. } | Run::Emulate { is_on, .. } => *is_on,
            Run::Raw { is_on, .. } => *is_on,
            // It can be dropped where it opens the file.
            Run::Analyze { .. } => true,
        };
        if is_on {
            self.rfid.stop().await;
        }
    }
}
