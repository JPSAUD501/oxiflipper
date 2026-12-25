// SPDX-License-Identifier: GPL-3.0-only

//! The commands of Momentum's Authenticator, with its words and colors, so that what a person wrote for them goes on
//! working. The platform gives a line, then each key and some time, until [`Reply::is_over`].

use core::fmt::{self, Write};

use oxiflipper_design::Line;
use oxiflipper_files::Decimal;
use oxiflipper_kit::{Change, With};
use zeroize::Zeroizing;

use crate::codes::{Algorithm, Digits, Encoding, LONGEST_SECRET, Plain};
use crate::config::{self, Account, Backup, Counts, Job, Secret, Settings, Zone};
use crate::device::{Device, Slot};
use crate::lock::{Arrow, Pin};
use crate::typing::{Ends, Layout};
use crate::{After, Doubt, Purpose, Screen, Totp, Way, Wrong, uri};

/// What the terminal has for the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input<'a> {
    /// What comes after `totp`. It begins a command.
    Line(&'a str),
    /// One byte, as the terminal gave it. A terminal that goes away is a Ctrl-C.
    Key(u8),
    /// Nothing, but the command may go on. Without a key it is this, again and again.
    Time,
}

pub struct Reply {
    pub change: Change,
    pub is_over: bool,
}

/// A command that waits for something.
pub(crate) struct Session {
    /// The command while the accounts are closed, and later the name of the account that it is about.
    line: Line,
    step: Step,
    pub failed: Option<Wrong>,
    /// The person pressed Back on the device.
    pub is_stopped: bool,
    /// What they said to a question there.
    pub answer: Option<bool>,
    pub backup: Option<Backup>,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is only one of them")]
enum Step {
    /// For the PIN on the device.
    Closed,
    Secret {
        typed: Typed,
        encoding: Encoding,
        account: Account,
        /// None is a new one.
        index: Option<usize>,
    },
    Delete(usize),
    Reset(Typed),
    Pin {
        pin: Pin,
        escape: Escape,
        slot: Slot,
    },
    Export,
    Table {
        table: Table,
        at: u32,
        index: usize,
    },
    Work(Told),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Table {
    Boxes,
    Tabs,
    Addresses,
}

/// What is said once the file is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Added,
    Updated,
    Moved,
    Deleted,
    PinChanged,
    PinRemoved,
    Notify,
    Zone,
    Automation,
}

/// A line that the person types.
struct Typed {
    bytes: Zeroizing<[u8; 2 * LONGEST_SECRET]>,
    count: usize,
    is_hidden: bool,
    escape: Escape,
}

/// How far a key is that comes in three bytes.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Escape {
    #[default]
    None,
    Began,
    Bracket,
    Other,
}

enum Typing {
    Going,
    Done,
    Stopped,
}

const CTRL_C: u8 = 3;
const BACKSPACE: u8 = 8;
const ENTER: u8 = b'\r';
const ESCAPE: u8 = 0x1B;
const DELETE: u8 = 0x7F;

/// Takes away the line over this one.
const LAST_LINE: &str = "\x1b[A\x1b[2K\r";
const THIS_LINE: &str = "\x1b[2K\r";
const LAST_LETTER: &str = "\x08 \x08";

const HELP: &str = include_str!("help.txt");
/// The version of Momentum's app that has these commands.
const VERSION: &str = "5.19.0";
const FOLDER: &str = "/ext/apps_data/totp";

const INVALID: &str = "Invalid command arguments. use \"help\" command to get list of available commands";
const CANCELLED: &str = "Cancelled by user\r\n";
const NOT_CONFIRMED: &str = "User has not confirmed\r\n";
const NOT_UPDATED: &str = "An error has occurred during updating config file\r\n";
const NOT_LOADED: &str = "An error has occurred during loading token information\r\n";
const BUSY: &str = "Something is open on your flipper device. Go back to the codes first\r\n";
const BAD_SECRET: &str = "Token secret seems to be invalid and can not be parsed\r\n";
const PROCESSING: &str = "Processing, please wait...\r\n";

const ERROR: &str = "91m";
const WARNING: &str = "93m";
const SUCCESS: &str = "92m";
const INFO: &str = "96m";

/// A terminal that does not take it has nobody to tell.
struct Out<'a>(&'a mut dyn Write);

impl Out<'_> {
    fn say(&mut self, text: fmt::Arguments<'_>) {
        let _ = self.0.write_fmt(text);
    }

    fn put(&mut self, text: &str) {
        let _ = self.0.write_str(text);
    }

    fn color(&mut self, color: &str, text: fmt::Arguments<'_>) {
        self.say(format_args!("\x1b[{color}{text}\x1b[0m"));
    }

    fn error(&mut self, text: &str) {
        self.color(ERROR, format_args!("{text}"));
    }

    fn warn(&mut self, text: &str) {
        self.color(WARNING, format_args!("{text}"));
    }

    fn info(&mut self, text: &str) {
        self.color(INFO, format_args!("{text}"));
    }
}

/// The words of a line, one after the other.
struct Words<'a>(&'a str);

impl<'a> Words<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let text = self.0.trim_start();
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        self.0 = rest;
        Some(word).filter(|word| !word.is_empty())
    }

    /// The same, or all that is between two quotes.
    fn name(&mut self) -> Option<&'a str> {
        let Some(quoted) = self.0.trim_start().strip_prefix('"') else { return self.next() };
        let (name, rest) = quoted.split_once('"')?;
        self.0 = rest;
        Some(name)
    }

    /// The place of an account, which counts from one there.
    fn index(&mut self, count: usize) -> Option<usize> {
        self.next()?.parse::<usize>().ok()?.checked_sub(1).filter(|index| *index < count)
    }
}

impl Typed {
    fn new(is_hidden: bool) -> Self {
        Self { bytes: Zeroizing::new([0; 2 * LONGEST_SECRET]), count: 0, is_hidden, escape: Escape::None }
    }

    fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.count]).unwrap_or_default()
    }

    fn take(&mut self, key: u8, out: &mut Out<'_>) -> Typing {
        if self.escape != Escape::None || key == ESCAPE {
            self.escape = self.escape.after(key);
            return Typing::Going;
        }
        match key {
            CTRL_C => {
                out.put("\r\n");
                return Typing::Stopped;
            }
            ENTER => {
                out.put("\r\n");
                return Typing::Done;
            }
            BACKSPACE | DELETE if self.count > 0 => {
                self.count -= 1;
                out.put(LAST_LETTER);
            }
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'/' | b'=' | b'+' => {
                if let Some(place) = self.bytes.get_mut(self.count) {
                    (*place, self.count) = (key, self.count + 1);
                    let shown = if self.is_hidden { '*' } else { char::from(key) };
                    out.say(format_args!("{shown}"));
                }
            }
            _ => {}
        }
        Typing::Going
    }
}

impl Escape {
    /// The third byte ends it.
    fn after(self, key: u8) -> Self {
        match self {
            Self::None => Self::Began,
            Self::Began if key == b'[' => Self::Bracket,
            Self::Began => Self::Other,
            Self::Bracket | Self::Other => Self::None,
        }
    }
}

/// What the options of `add` and `update` say besides the account itself.
struct Chosen {
    is_hidden: bool,
    encoding: Encoding,
    has_secret: bool,
}

/// None is that something was wrong, and that is said already.
fn read_options(words: &mut Words<'_>, account: &mut Account, is_new: bool, out: &mut Out<'_>) -> Option<Chosen> {
    let mut chosen = Chosen { is_hidden: true, encoding: Encoding::Base32, has_secret: is_new };
    while let Some(word) = words.next() {
        const OPTIONS: [&str; 10] = ["-a", "-d", "-l", "-u", "-b", "-e", "-t", "-i", "-n", "-s"];
        let known = if is_new { &OPTIONS[..8] } else { &OPTIONS[..] };
        let Some(option) = known.iter().copied().find(|option| option.eq_ignore_ascii_case(word)) else {
            out.say(format_args!("Unknown argument \"{word}\"\r\n"));
            return None;
        };
        match option {
            "-u" => {
                chosen.is_hidden = false;
                continue;
            }
            "-s" => {
                chosen.has_secret = true;
                continue;
            }
            _ => {}
        }
        let value = if option == "-n" { words.name() } else { words.next() };
        let value = value.filter(|value| !value.is_empty());
        let is_number = |value: &&str| !matches!(option, "-d" | "-l") || value.parse::<u8>().is_ok();
        let Some(value) = value.filter(is_number) else {
            out.color(ERROR, format_args!("Missed or incorrect value for argument \"{option}\"\r\n"));
            return None;
        };
        if set(option, value, account, &mut chosen).is_none() {
            out.color(ERROR, format_args!("\"{value}\" is incorrect value for argument \"{option}\"\r\n"));
            return None;
        }
    }
    Some(chosen)
}

/// None is that this option cannot have this value.
fn set(option: &str, value: &str, account: &mut Account, chosen: &mut Chosen) -> Option<()> {
    let one_of = |words: &[&str]| words.iter().position(|word| word.eq_ignore_ascii_case(value));
    match option {
        "-a" => account.algorithm = Algorithm::named(value)?,
        "-d" => account.digits = Digits::new(value.parse().ok()?)?,
        "-l" => account.seconds = value.parse().ok().filter(|seconds| *seconds >= 15)?,
        "-e" => chosen.encoding = [Encoding::Base32, Encoding::Base64][one_of(&["base32", "base64"])?],
        "-t" => account.counts = [Counts::Time, Counts::Uses][one_of(&["totp", "hotp"])?],
        "-i" => account.counter = value.parse().ok()?,
        "-n" => account.name = Line::from_format(format_args!("{value}")),
        _ => match one_of(&["none", "enter", "tab", "slower"])? {
            0 => account.ends = Ends::default(),
            1 => account.ends.enter = true,
            2 => account.ends.tab = true,
            _ => account.ends.is_slow = true,
        },
    }
    Some(())
}

const fn type_of(account: &Account) -> &'static str {
    match account.counts {
        Counts::Time => "totp",
        Counts::Uses => "hotp",
    }
}

const LIST_EDGE: &str = "+-----+---------------------------+--------+----+------+\r\n";
const DETAILS_EDGE: &str = "+----------------------+-------------------------------+\r\n";

fn begin_table(table: Table, out: &mut Out<'_>) {
    match table {
        Table::Boxes => {
            out.put(LIST_EDGE);
            out.say(format_args!("| {:<3} | {:<25} | {:<6} | Ln | Type |\r\n", "#", "Name", "Algo"));
            out.put(LIST_EDGE);
        }
        Table::Tabs => out.put("#\tName\tAlgo\tLn\tType\r\n"),
        Table::Addresses => out.put("\r\n# --- EXPORT LIST BEGIN ---\r\n"),
    }
}

fn end_table(table: Table, out: &mut Out<'_>) {
    match table {
        Table::Boxes => out.put(LIST_EDGE),
        Table::Tabs => {}
        Table::Addresses => out.put("# --- EXPORT LIST END ---\r\n\r\n"),
    }
}

fn show_details(place: usize, account: &Account, has_tabs: bool, out: &mut Out<'_>) {
    let mut row = |name: &str, value: fmt::Arguments<'_>| {
        // A value that is too long is cut, and that takes a text.
        let value = Line::from_format(value);
        let value = value.as_str();
        if has_tabs {
            out.say(format_args!("{name}\t{value}\r\n"));
        } else {
            out.say(format_args!("| {name:<20} | {value:<29.29} |\r\n"));
        }
    };
    row("Index", format_args!("{place}"));
    row("Type", format_args!("{}", type_of(account)));
    row("Name", format_args!("{}", account.name.as_str()));
    row("Hashing algorithm", format_args!("{}", account.algorithm.word()));
    row("Number of digits", format_args!("{}", account.digits as u8));
    match account.counts {
        Counts::Time => row("Token lifetime", format_args!("{}", account.seconds)),
        Counts::Uses => row("Token counter", format_args!("{}", account.counter)),
    }
    let Ends { enter, tab, is_slow } = account.ends;
    let features = [
        (!enter && !tab && !is_slow, "None"),
        (enter, "Type <Enter> key at the end"),
        (tab, "Type <Tab> key at the end"),
        (is_slow, "Type slower"),
    ];
    let mut name = "Automation features";
    for (_, feature) in features.into_iter().filter(|(is_there, _)| *is_there) {
        row(name, format_args!("{feature}"));
        name = "";
    }
}

/// Each part has its color by itself, as in Momentum.
fn say_ways(color: &str, ways: [(bool, &str); 2], out: &mut Out<'_>) {
    let mut between = "";
    for (_, way) in ways.into_iter().filter(|(is_on, _)| *is_on) {
        if !between.is_empty() {
            out.color(color, format_args!("{between}"));
        }
        out.color(color, format_args!("\"{way}\""));
        between = " and ";
    }
    if between.is_empty() {
        out.color(color, format_args!("\"none\""));
    }
}

fn say_notify(color: &str, words: &str, settings: &Settings, out: &mut Out<'_>) {
    out.color(color, format_args!("{words}"));
    say_ways(color, [(settings.sound, "sound"), (settings.vibration, "vibro")], out);
    out.put("\r\n");
}

fn say_automation(color: &str, words: &str, settings: &Settings, out: &mut Out<'_>) {
    out.color(color, format_args!("{words}"));
    say_ways(color, [(settings.usb, "usb"), (settings.bluetooth, "bt")], out);
    out.color(color, format_args!(" ("));
    out.color(color, format_args!("{}", settings.layout.word()));
    out.color(color, format_args!(")"));
    out.color(color, format_args!(" ["));
    let tenths = (u32::from(settings.delay) + 50) / 100;
    out.color(color, format_args!("{}.{}", tenths / 10, tenths % 10));
    out.color(color, format_args!(" sec.]"));
    out.put("\r\n");
}

impl Session {
    fn new(line: &str, step: Step) -> Self {
        let line = Line::from_format(format_args!("{line}"));
        Self { line, step, failed: None, is_stopped: false, answer: None, backup: None }
    }
}

impl<D: Device> Totp<D> {
    /// One call for each thing that the terminal has. What is to be read there goes to `out`, and [`Reply::change`] is
    /// for the display, as that of a key.
    pub fn command(&mut self, input: Input<'_>, out: &mut dyn Write, with: &mut With<'_>) -> Reply {
        let out = &mut Out(out);
        let is_over = match input {
            Input::Line(line) => self.start(line, out, with),
            Input::Key(key) => self.go_on(Some(key), out, with),
            Input::Time => self.go_on(None, out, with),
        };
        let has_screen = matches!(self.screen, Screen::Session | Screen::Working | Screen::Sure(Doubt::Export, _));
        let change = if is_over && self.session.is_some() {
            self.session = None;
            // Whoever is at the computer was there until now.
            self.last_key = with.now;
            // What could not be done stays as it is on the card.
            if let Some(book) = &self.book {
                self.settings = book.settings.clone();
            }
            if has_screen { self.go_home(with) } else { Change::Stay }
        } else if is_over || has_screen == matches!(input, Input::Time | Input::Key(_)) {
            Change::Stay
        } else {
            Change::Opened
        };
        self.plan(with);
        Reply { change, is_over }
    }

    /// Whether the person is in the middle of something that a command would take from them.
    fn is_in_use(&self) -> bool {
        let is_open = match self.screen {
            Screen::Editor(_) | Screen::Settings(_) | Screen::Face | Screen::Typing | Screen::Working => true,
            Screen::MakeKey(_) | Screen::Sure(..) | Screen::Session => true,
            Screen::Pin(purpose) => purpose != Purpose::Open,
            _ => false,
        };
        is_open || self.place != self.index
    }

    fn start(&mut self, line: &str, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        let line = line.trim();
        let command = Words(line).next().unwrap_or("help");
        match command {
            "help" | "h" | "?" => {
                HELP.lines().for_each(|line| out.say(format_args!("{line}\r\n")));
                return true;
            }
            "version" => {
                out.say(format_args!("{VERSION}\r\n"));
                return true;
            }
            "list" | "ls" | "lsattr" | "cat" | "add" | "mk" | "new" | "update" | "delete" | "rm" | "move" | "mv"
            | "pin" | "notify" | "timezone" | "tz" | "reset" | "automation" | "export" => {}
            _ => {
                let help = "Use \"help\" command to get list of available commands.";
                out.color(ERROR, format_args!("Command \"{command}\" is unknown. {help}"));
                return true;
            }
        }
        if self.session.is_some() || self.is_in_use() {
            out.error(BUSY);
            return true;
        }
        let session = Session::new(line, Step::Closed);
        // Half of a line may do another thing than all of it.
        if session.line.as_str() != line {
            out.error(INVALID);
            return true;
        }
        self.session = Some(session);
        if command == "reset" {
            out.warn("As a result of reset all the settings and tokens will be permanently lost.\r\n");
            out.warn("Do you really want to reset application?\r\n");
            out.warn("Type \"YES\" and hit <ENTER> to confirm:\r\n");
            return self.wait(Step::Reset(Typed::new(false)));
        }
        if self.lock.is_some() {
            return self.obey(out, with);
        }
        if matches!(self.screen, Screen::Problem(..)) {
            out.error(NOT_LOADED);
            return true;
        }
        out.put("Pleases enter PIN on your flipper device\r\n");
        false
    }

    /// The command goes on later, and the display says that somebody is at work.
    fn wait(&mut self, step: Step) -> bool {
        if let Some(session) = &mut self.session {
            session.step = step;
        }
        if !matches!(self.screen, Screen::Working | Screen::MakeKey(_) | Screen::Sure(..)) {
            self.screen = Screen::Session;
        }
        false
    }

    /// Does what the line says, now that the accounts are open. Says whether that was all.
    fn obey(&mut self, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        if self.is_in_use() {
            out.error(BUSY);
            return true;
        }
        let Some(session) = &self.session else { return true };
        let line = session.line.clone();
        let mut words = Words(line.as_str());
        let command = words.next().unwrap_or_default();
        let done = match command {
            "list" | "ls" => Ok(self.obey_list(&mut words, out)),
            "lsattr" | "cat" => self.obey_details(&mut words, out, with),
            "add" | "mk" | "new" => self.obey_add(&mut words, out, with),
            "update" => self.obey_update(&mut words, out, with),
            "delete" | "rm" => self.obey_delete(&mut words, out, with),
            "move" | "mv" => self.obey_move(&mut words, out, with),
            "pin" => self.obey_pin(&mut words, out, with),
            "notify" => Ok(self.obey_notify(&mut words, out, with)),
            "timezone" | "tz" => Ok(self.obey_zone(&mut words, out, with)),
            "automation" => Ok(self.obey_automation(&mut words, out, with)),
            _ => {
                out.warn("WARNING!\r\n");
                out.warn(
                    "ALL THE INFORMATION (INCL. UNENCRYPTED SECRET) ABOUT ALL THE TOKENS WILL BE EXPORTED AND PRINTED \
                     TO THE CONSOLE.\r\n",
                );
                out.warn("Confirm this action on your Flipper\r\n");
                self.screen = Screen::Sure(Doubt::Export, 0);
                Ok(self.wait(Step::Export))
            }
        };
        done.unwrap_or_else(|_: Wrong| {
            out.error(NOT_UPDATED);
            true
        })
    }

    fn obey_list(&mut self, words: &mut Words<'_>, out: &mut Out<'_>) -> bool {
        let Some(book) = self.book.as_ref().filter(|book| book.count > 0) else {
            out.put("There are no tokens\r\n");
            return true;
        };
        let has_tabs = words.next().is_some_and(|word| word.eq_ignore_ascii_case("--tsv"));
        let table = if has_tabs { Table::Tabs } else { Table::Boxes };
        let at = book.start();
        begin_table(table, out);
        self.wait(Step::Table { table, at, index: 0 })
    }

    fn obey_details(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let (Some(index), Some(book)) = (words.index(self.count()), &self.book) else {
            out.error(INVALID);
            return Ok(true);
        };
        let has_tabs = words.next().is_some_and(|word| word.eq_ignore_ascii_case("--tsv"));
        match book.account(with.files, index) {
            Ok(account) => {
                if has_tabs {
                    out.put("Property\tValue\r\n");
                } else {
                    out.put(DETAILS_EDGE);
                    out.say(format_args!("| {:<20} | {:<29} |\r\n", "Property", "Value"));
                    out.put(DETAILS_EDGE);
                }
                show_details(index + 1, &account, has_tabs, out);
                if !has_tabs {
                    out.put(DETAILS_EDGE);
                }
            }
            Err(_) => out.error(NOT_LOADED),
        }
        Ok(true)
    }

    fn obey_add(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let Some(name) = words.name() else {
            out.error(INVALID);
            return Ok(true);
        };
        let account = Account { name: Line::from_format(format_args!("{name}")), ..Account::default() };
        self.obey_options(words, account, None, out, with)
    }

    fn obey_update(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let (Some(index), Some(book)) = (words.index(self.count()), &self.book) else {
            out.error(INVALID);
            return Ok(true);
        };
        let account = book.account(with.files, index)?;
        self.obey_options(words, account, Some(index), out, with)
    }

    fn obey_options(
        &mut self,
        words: &mut Words<'_>,
        mut account: Account,
        index: Option<usize>,
        out: &mut Out<'_>,
        with: &mut With<'_>,
    ) -> Result<bool, Wrong> {
        let Some(chosen) = read_options(words, &mut account, index.is_none(), out) else {
            out.error(INVALID);
            return Ok(true);
        };
        if !chosen.has_secret {
            return self.keep(account, index, with);
        }
        out.put("Enter token secret and confirm with [ENTER]:\r\n");
        let typed = Typed::new(chosen.is_hidden);
        Ok(self.wait(Step::Secret { typed, encoding: chosen.encoding, account, index }))
    }

    /// Writes an account that a command made or changed.
    fn keep(&mut self, account: Account, index: Option<usize>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let Some(book) = &self.book else { return Ok(true) };
        let name = account.name.clone();
        let (job, told) = match index {
            Some(index) => (Job::replace(with.files, book, index, account)?, Told::Updated),
            None => (Job::add(book, account), Told::Added),
        };
        // Upstream goes to a new one, and stays where it was after a change.
        let shown = if index.is_none() { book.count } else { self.index };
        Ok(self.work_for(name, job, After::Show(shown), told))
    }

    fn work_for(&mut self, name: Line, job: Job, after: After, told: Told) -> bool {
        if let Some(session) = &mut self.session {
            session.line = name;
        }
        self.run(job, after, Way::Home);
        self.wait(Step::Work(told))
    }

    fn obey_delete(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let (Some(index), Some(book)) = (words.index(self.count()), &self.book) else {
            out.error(INVALID);
            return Ok(true);
        };
        let has_to_ask = match words.next() {
            None => true,
            Some(word) if word.eq_ignore_ascii_case("-f") => false,
            Some(word) => {
                out.say(format_args!("Unknown argument \"{word}\"\r\n"));
                out.error(INVALID);
                return Ok(true);
            }
        };
        let name = book.account(with.files, index)?.name;
        if !has_to_ask {
            return self.delete_named(name, index, out, with);
        }
        out.warn("WARNING!\r\n");
        out.color(
            WARNING,
            format_args!("TOKEN \"{}\" WILL BE PERMANENTLY DELETED WITHOUT ABILITY TO RECOVER IT.\r\n", name.as_str()),
        );
        out.warn("Confirm? [y/n]\r\n");
        if let Some(session) = &mut self.session {
            session.line = name;
        }
        Ok(self.wait(Step::Delete(index)))
    }

    fn delete_named(
        &mut self,
        name: Line,
        index: usize,
        out: &mut Out<'_>,
        with: &mut With<'_>,
    ) -> Result<bool, Wrong> {
        let Some(book) = &self.book else { return Ok(true) };
        let job = Job::delete(with.files, book, index)?;
        out.put(PROCESSING);
        Ok(self.work_for(name, job, After::Show(0), Told::Deleted))
    }

    fn obey_move(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let count = self.count();
        let (Some(from), Some(to), Some(book)) = (words.index(count), words.index(count), &self.book) else {
            out.error(INVALID);
            return Ok(true);
        };
        if from == to {
            out.error("New token number matches current token number\r\n");
            return Ok(true);
        }
        let name = book.account(with.files, from)?.name;
        let job = Job::shift(with.files, book, from, to)?;
        out.put(PROCESSING);
        Ok(self.work_for(name, job, After::Show(self.index), Told::Moved))
    }

    fn obey_pin(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let mut slot = self.settings.slot;
        let (mut sets, mut removes) = (false, false);
        while let Some(word) = words.next() {
            match small(word).as_str() {
                "set" => sets = true,
                "remove" => removes = true,
                "-c" => {
                    let number = words.next().unwrap_or("0");
                    match number.parse().ok().and_then(Slot::new).filter(|slot| slot.is_ours()) {
                        Some(new) => slot = new,
                        None => {
                            out.color(ERROR, format_args!("Slot \"{number}\" can not be used\r\n"));
                            return Ok(true);
                        }
                    }
                }
                _ => {
                    out.error(INVALID);
                    return Ok(true);
                }
            }
        }
        if sets == removes {
            out.error(INVALID);
            return Ok(true);
        }
        if sets {
            out.put("Enter new PIN (use arrow keys on your keyboard): ");
            return Ok(self.wait(Step::Pin { pin: Pin::default(), escape: Escape::None, slot }));
        }
        self.set_pin(Pin::default(), slot, out, with)
    }

    fn set_pin(&mut self, pin: Pin, slot: Slot, out: &mut Out<'_>, with: &mut With<'_>) -> Result<bool, Wrong> {
        let told = if pin.is_empty() { Told::PinRemoved } else { Told::PinChanged };
        self.settings.slot = slot;
        self.change_lock(pin, Way::Home, with)?;
        if matches!(self.screen, Screen::MakeKey(_)) {
            out.warn("Confirm this action on your Flipper\r\n");
        }
        out.put("Encrypting...\r\n");
        Ok(self.wait(Step::Work(told)))
    }

    /// Writes the settings that a command changed.
    fn set(&mut self, told: Told, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        self.save_settings(with);
        if self.work.is_some() {
            return self.wait(Step::Work(told));
        }
        // They are what they were.
        self.tell(told, out);
        true
    }

    fn obey_notify(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        let mut new = None;
        while let Some(word) = words.next() {
            let (sound, vibration) = new.unwrap_or((false, false));
            new = Some(match small(word).as_str() {
                "none" => (false, false),
                "sound" => (true, vibration),
                "vibro" => (sound, true),
                _ => {
                    out.error(INVALID);
                    return true;
                }
            });
        }
        let Some((sound, vibration)) = new else {
            say_notify(INFO, "Current notification method is ", &self.settings, out);
            return true;
        };
        (self.settings.sound, self.settings.vibration) = (sound, vibration);
        self.set(Told::Notify, out, with)
    }

    fn obey_zone(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        const HOUR: i64 = 1_000_000;
        let Some(word) = words.next() else {
            out.color(INFO, format_args!("Current timezone offset is {}\r\n", self.settings.zone.0));
            return true;
        };
        let zone = word.parse::<Decimal>().ok();
        let Some(zone) = zone.filter(|zone| (-1275 * HOUR / 100..=1475 * HOUR / 100).contains(&zone.0)) else {
            out.error("Invalid timezone offset\r\n");
            return true;
        };
        self.settings.zone = Zone(zone);
        self.set(Told::Zone, out, with)
    }

    fn obey_automation(&mut self, words: &mut Words<'_>, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        let mut new = self.settings.clone();
        let mut has_way = false;
        while let Some(word) = words.next() {
            let word = small(word);
            let is_known = match word.as_str() {
                "none" | "usb" | "bt" => {
                    if !has_way || word.as_str() == "none" {
                        (new.usb, new.bluetooth) = (false, false);
                    }
                    has_way = true;
                    new.usb |= word.as_str() == "usb";
                    new.bluetooth |= word.as_str() == "bt";
                    true
                }
                "-k" => {
                    let layout = words.next().and_then(|word| {
                        Layout::ALL.into_iter().find(|layout| layout.word().eq_ignore_ascii_case(word))
                    });
                    layout.map(|layout| new.layout = layout).is_some()
                }
                "-w" => {
                    let delay = words.next().and_then(|word| word.parse::<Decimal>().ok());
                    let delay = delay.and_then(|delay| u16::try_from(delay.0 / 1000).ok());
                    delay.map(|delay| new.delay = delay).is_some()
                }
                _ => false,
            };
            if !is_known {
                out.error(INVALID);
                return true;
            }
        }
        if !has_way && new == self.settings {
            say_automation(INFO, "Current automation method is ", &self.settings, out);
            return true;
        }
        self.settings = new;
        self.set(Told::Automation, out, with)
    }

    // What a command does while it waits.

    fn go_on(&mut self, key: Option<u8>, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        let Some(session) = &mut self.session else { return true };
        let is_stopped = session.is_stopped || key == Some(CTRL_C);
        let step = match &mut session.step {
            Step::Closed => {
                if is_stopped || session.failed.is_some() {
                    out.put(LAST_LINE);
                    if is_stopped {
                        out.info(CANCELLED)
                    } else {
                        out.error(NOT_LOADED)
                    }
                    return true;
                }
                if self.lock.is_none() || self.work.is_some() {
                    return false;
                }
                out.put(LAST_LINE);
                // The first code may still be behind what the person was told.
                if matches!(self.screen, Screen::Session | Screen::Done(_)) {
                    self.screen = Screen::Home;
                }
                return self.obey(out, with);
            }
            Step::Secret { typed, encoding, account, index } => {
                let key = if is_stopped { Some(CTRL_C) } else { key };
                let Some(key) = key else { return false };
                match typed.take(key, out) {
                    Typing::Going => return false,
                    Typing::Stopped => {
                        out.put(LAST_LINE);
                        out.info(CANCELLED);
                        return true;
                    }
                    Typing::Done => {}
                }
                out.put(LAST_LINE);
                let (Some(plain), Some(lock)) = (Plain::read(typed.as_str(), *encoding), &self.lock) else {
                    out.error(BAD_SECRET);
                    return true;
                };
                match Secret::new(&plain, lock, &mut self.device) {
                    Ok(secret) => {
                        let account = Account { secret, ..account.clone() };
                        let index = *index;
                        self.keep(account, index, with)
                    }
                    Err(refusal) => Err(refusal.into()),
                }
            }
            Step::Delete(index) => {
                let is_yes = match key {
                    _ if is_stopped => false,
                    Some(b'y' | b'Y' | ENTER) => true,
                    Some(b'n' | b'N' | ESCAPE) => false,
                    _ => return false,
                };
                if !is_yes {
                    out.info(NOT_CONFIRMED);
                    return true;
                }
                let (name, index) = (session.line.clone(), *index);
                self.delete_named(name, index, out, with)
            }
            Step::Reset(typed) => {
                let key = if is_stopped { Some(CTRL_C) } else { key };
                let Some(key) = key else { return false };
                let is_yes = match typed.take(key, out) {
                    Typing::Going => return false,
                    Typing::Stopped => false,
                    Typing::Done => typed.as_str().eq_ignore_ascii_case("yes"),
                };
                if is_yes {
                    return self.reset(out, with);
                }
                out.info("Action was not confirmed by user\r\n");
                return true;
            }
            Step::Pin { pin, escape, slot } => {
                if is_stopped {
                    out.put(THIS_LINE);
                    out.info(CANCELLED);
                    return true;
                }
                let Some(key) = key else { return false };
                if *escape != Escape::None || key == ESCAPE {
                    let arrow = match (*escape, key) {
                        (Escape::Bracket, b'A') => Some(Arrow::Up),
                        (Escape::Bracket, b'B') => Some(Arrow::Down),
                        (Escape::Bracket, b'C') => Some(Arrow::Right),
                        (Escape::Bracket, b'D') => Some(Arrow::Left),
                        _ => None,
                    };
                    *escape = escape.after(key);
                    if arrow.is_some_and(|arrow| pin.push(arrow)) {
                        out.put("*");
                    }
                    return false;
                }
                if matches!(key, BACKSPACE | DELETE) && pin.pop() {
                    out.put(LAST_LETTER);
                }
                // With no arrow there would be no PIN, and there is a command for that.
                if key != ENTER || pin.is_empty() {
                    return false;
                }
                out.put("\r\n");
                out.put(LAST_LINE);
                let (pin, slot) = (core::mem::take(pin), *slot);
                self.set_pin(pin, slot, out, with)
            }
            Step::Export => {
                let answer = if is_stopped { Some(false) } else { session.answer };
                match (answer, &self.book) {
                    (None, _) => return false,
                    (Some(true), Some(book)) => {
                        let at = book.start();
                        begin_table(Table::Addresses, out);
                        session.step = Step::Table { table: Table::Addresses, at, index: 0 };
                        return false;
                    }
                    _ => {
                        out.info(NOT_CONFIRMED);
                        return true;
                    }
                }
            }
            Step::Table { table, at, index } => {
                if is_stopped {
                    out.info(CANCELLED);
                    return true;
                }
                let (Some(book), Some(lock)) = (&self.book, &self.lock) else { return true };
                if *index == book.count {
                    end_table(*table, out);
                    return true;
                }
                *index += 1;
                let account;
                (account, *at) = match book.account_at(with.files, *at) {
                    Ok(read) => read,
                    Err(_) => {
                        out.error(NOT_LOADED);
                        return true;
                    }
                };
                let (name, algorithm) = (account.name.as_str(), account.algorithm.word());
                let (digits, kind) = (account.digits as u8, type_of(&account));
                match table {
                    Table::Boxes => {
                        out.say(format_args!(
                            "| {index:<3} | {name:<25.25} | {algorithm:<6} | {digits:<2} | {kind:<4} |\r\n"
                        ));
                    }
                    Table::Tabs => out.say(format_args!("{index}\t{name}\t{algorithm}\t{digits}\t{kind}\r\n")),
                    Table::Addresses => match account.secret.open(lock, &mut self.device) {
                        Ok(Some(secret)) => {
                            let _ = uri::write(out.0, &account, &secret);
                            out.put("\r\n");
                        }
                        // There is nothing in it that another app could use.
                        Ok(None) => {}
                        Err(_) => {
                            out.error(NOT_LOADED);
                            return true;
                        }
                    },
                }
                return false;
            }
            Step::Work(told) => {
                let told = *told;
                let is_waiting = self.work.is_some() || matches!(self.screen, Screen::MakeKey(_));
                if !is_stopped && session.failed.is_none() && is_waiting {
                    return false;
                }
                if matches!(told, Told::Moved | Told::Deleted | Told::PinChanged | Told::PinRemoved) {
                    out.put(LAST_LINE);
                }
                if is_stopped {
                    if let Some(work) = self.work.take() {
                        work.job.cancel(with.files);
                    }
                    self.screen = Screen::Session;
                    out.info(CANCELLED);
                } else if session.failed.is_some() {
                    out.error(NOT_UPDATED);
                } else {
                    self.tell(told, out);
                }
                return true;
            }
        };
        step.unwrap_or_else(|_: Wrong| {
            out.error(NOT_UPDATED);
            true
        })
    }

    fn tell(&self, told: Told, out: &mut Out<'_>) {
        let Some(session) = &self.session else { return };
        let name = session.line.as_str();
        let done = match told {
            Told::Added => "added",
            Told::Updated | Told::Moved => "updated",
            Told::Deleted => "deleted",
            Told::PinChanged | Told::PinRemoved => {
                if let Some(backup) = session.backup {
                    let name = backup.name();
                    let name = name.as_str();
                    out.color(WARNING, format_args!("Backup conf file {FOLDER}/{name} has been created\r\n"));
                    out.warn(
                        "Once you make sure everything is fine and works as expected, please delete this backup \
                         file\r\n",
                    );
                }
                let done = if told == Told::PinChanged { "changed" } else { "removed" };
                return out.color(SUCCESS, format_args!("PIN has been successfully {done}\r\n"));
            }
            Told::Notify => return say_notify(SUCCESS, "Notification method is set to ", &self.settings, out),
            Told::Zone => {
                return out.color(SUCCESS, format_args!("Timezone is set to {}\r\n", self.settings.zone.0));
            }
            Told::Automation => return say_automation(SUCCESS, "Automation method is set to ", &self.settings, out),
        };
        out.color(SUCCESS, format_args!("Token \"{name}\" has been successfully {done}\r\n"));
    }

    fn reset(&mut self, out: &mut Out<'_>, with: &mut With<'_>) -> bool {
        match with.files.delete(config::FILE) {
            Ok(()) | Err(oxiflipper_kit::Trouble::Gone) => {}
            Err(_) => {
                out.error(NOT_UPDATED);
                return true;
            }
        }
        out.color(SUCCESS, format_args!("Application has been successfully reset to default.\r\n"));
        // It goes on as an app that opens for the first time.
        self.session = None;
        (self.lock, self.behind, self.index, self.place) = (None, None, 0, 0);
        self.shown = Default::default();
        self.begin(with);
        true
    }
}

/// A word in small letters. What does not fit is none of those that are looked for.
fn small(word: &str) -> Line {
    let mut line = Line::default();
    for letter in word.chars() {
        line.push(letter.to_ascii_lowercase());
    }
    line
}
