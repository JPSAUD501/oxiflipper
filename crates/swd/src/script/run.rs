// SPDX-License-Identifier: GPL-3.0-only

use super::command::{Command, Mistake, Name, Tune};
use super::errand::{Errand, Running};
use super::{ENDING, FOLDER};
use crate::cortex::{self, Core, REGISTERS, Register, Task};
use crate::probe::{self, Event, Job, Probe, Work};
use crate::pulses::{Next, Pulses};
use crate::registers::{PortBase, PortId, access};

/// How deep files can call each other.
pub const DEEPEST: usize = 8;
/// A longer line is refused, and a dump is written in pieces of so many bytes at most.
const LINE: usize = 512;
const LONGEST_PATH: usize = 128;
const LONGEST_LABEL: usize = 64;
/// How long a chip that did not give its memory is left alone, in milliseconds.
const REST: u32 = 100;
/// What a dump has in the place of what could not be read.
const UNREAD: u32 = 0xDEAD_FACE;

/// What a script wants from the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask<'a> {
    /// Answered with [`Reply::Heard`].
    Pulses(Pulses),
    /// So many milliseconds without a pulse.
    Wait(u32),
    /// From now on half a pulse is so many microseconds longer.
    ClockDelay(u32),
    /// What the file has from this place on, as much as is at hand. Answered with [`Reply::Text`], which is empty at the
    /// end of the file, or [`Reply::NoFile`].
    File {
        path: &'a str,
        from: u32,
    },
    /// What is being done, for whoever looks at the display.
    Status(Status),
    /// Shows this for so many milliseconds. When it `asks`, the person then chooses whether to go on, and the answer is
    /// [`Reply::Yes`] or [`Reply::No`].
    Message {
        text: &'a str,
        milliseconds: u32,
        asks: bool,
    },
    Beep(Tune),
    /// Makes this file, for the dump that follows. SWD Probe writes over one that is there. Answered with
    /// [`Reply::Yes`], or with [`Reply::No`] when it cannot be made.
    Create(&'a str),
    /// The next bytes of the dump, answered in the same way.
    Append(&'a [u8]),
    /// What a command found, for the display or the computer that typed it.
    Said(Said),
    /// The script stopped at this line, the first of which is 1. With [`Reply::Yes`] the file begins anew.
    Failed {
        path: &'a str,
        line: u32,
        why: Why,
    },
    /// It is over, and whether it went well.
    End(bool),
}

/// What the app answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Reply<'a> {
    /// It is done, and there is nothing to say. Also for the first time.
    #[default]
    Nothing,
    Heard(u64),
    Text(&'a [u8]),
    NoFile,
    Yes,
    No,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Command(Name),
    /// Looks for this access port.
    Port(u8),
    /// How many bytes of a dump there are.
    Dump {
        address: u32,
        done: u32,
        length: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    /// `mem_read`
    Word {
        address: u32,
        value: u32,
    },
    /// `dp_read`, with the register from 0 to 3.
    Debug {
        register: u8,
        bank: Option<u8>,
        value: u32,
    },
    /// `ap_read`
    Port {
        port: u8,
        register: u8,
        value: u32,
    },
    /// `ap_scan` and `ap_select`. There is no base when the port does not give it.
    Found {
        port: u8,
        id: PortId,
        base: Option<PortBase>,
    },
    /// `core_reg_get`, and each one of `core_regs`, where one may be missing.
    Register(Register, Option<u32>),
    /// `core_cpuid`
    Core(u32),
    Halted,
    Stepped,
    Resumed,
    /// This went wrong, and the script goes on.
    Trouble(Why),
}

/// Why a command failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Mistake(Mistake),
    Wire(probe::Trouble),
    Core(cortex::Trouble),
    /// There is no access port with this number.
    NoPort,
    NoFile,
    /// The dump cannot be written.
    NotSaved,
    /// The person chose not to go on.
    Stopped,
}

/// A script while it goes on, with the files that called each other. It takes about 3 KB.
#[derive(Clone, Debug)]
pub struct Script {
    pub probe: Probe,
    files: [File; DEEPEST],
    deep: usize,
    /// Each line is typed, and none comes from the first of the files.
    is_typed: bool,
    /// The line, and later the piece of a dump.
    bytes: [u8; LINE],
    length: usize,
    /// The text of a message, or the name of a dump.
    text: Text<256>,
    doing: Doing,
}

/// A file, and what holds in it and not in those that it calls.
#[derive(Clone, Copy, Debug)]
struct File {
    path: Text<LONGEST_PATH>,
    /// Where the next line begins.
    at: u32,
    /// The number of the line that is being done.
    line: u32,
    /// Which label it goes to, and the number of the line that said so.
    goes_to: Option<(Text<LONGEST_LABEL>, u32)>,
    port: u8,
    tries: u16,
    block: u16,
    ignores_errors: bool,
    is_quiet: bool,
}

#[derive(Clone, Copy, Debug)]
struct Text<const N: usize> {
    bytes: [u8; N],
    length: usize,
}

#[derive(Clone, Debug)]
enum Doing {
    /// Begins the next line.
    Line,
    Reading(Reading),
    /// The line is there.
    Begin,
    Command(Name),
    Errand(Running, Then),
    /// A register of the debug port, or of an access port.
    Register(Work, Option<Said>),
    Ports(Ports),
    /// The registers of the core, from this one on.
    Registers(usize, Option<Running>),
    Dump(Dump),
    /// The person has to choose whether to go on.
    Asked,
    Fail(Why),
    /// Whether to begin anew.
    Again,
    End(bool),
}

/// How far the next line is read.
#[derive(Clone, Copy, Default, Debug)]
struct Reading {
    bytes: u32,
    lines: u32,
    is_quoted: bool,
    is_too_long: bool,
}

/// What to say of an errand that went well.
#[derive(Clone, Copy, Debug)]
enum Then {
    Nothing,
    Say(Said),
    Word(u32),
    Register(Register),
    Core,
}

#[derive(Clone, Debug)]
struct Ports {
    port: u8,
    last: u8,
    step: PortStep,
    work: Work,
    /// It is to be used from now on.
    is_chosen: bool,
}

#[derive(Clone, Copy, Debug)]
enum PortStep {
    Power,
    Begin,
    Id,
    Base(PortId),
}

#[derive(Clone, Debug)]
struct Dump {
    address: u32,
    length: u32,
    skips: bool,
    takes_less: bool,
    done: u32,
    /// How often this piece can still be tried.
    tries: u16,
    came: usize,
    step: DumpStep,
}

#[derive(Clone, Debug)]
enum DumpStep {
    Create,
    Created,
    Piece,
    Read(Work),
    Append,
}

/// An [`Ask`] whose texts are still in the script.
enum Out {
    Plain(Ask<'static>),
    File(u32),
    Message { milliseconds: u32, asks: bool },
    Create,
    Append,
    Failed(Why),
}

impl<const N: usize> Text<N> {
    const EMPTY: Self = Self { bytes: [0; N], length: 0 };

    /// One after the other, when they fit.
    fn of(parts: &[&str]) -> Option<Self> {
        let mut text = Self::EMPTY;
        for part in parts {
            let end = text.length + part.len();
            text.bytes.get_mut(text.length..end)?.copy_from_slice(part.as_bytes());
            text.length = end;
        }
        Some(text)
    }

    fn get(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl File {
    const fn new(path: Text<LONGEST_PATH>) -> Self {
        Self {
            path,
            at: 0,
            line: 0,
            goes_to: None,
            port: 0,
            tries: 1,
            block: 256,
            ignores_errors: false,
            is_quiet: false,
        }
    }
}

impl From<Mistake> for Why {
    fn from(mistake: Mistake) -> Self {
        Self::Mistake(mistake)
    }
}

const fn say(said: Said) -> Option<Out> {
    Some(Out::Plain(Ask::Said(said)))
}

impl Script {
    /// The path is whole, as in `/ext/apps_data/swd/dump.swd`, and there is no script for one of more than 128 bytes.
    pub fn file(probe: Probe, path: &str) -> Option<Self> {
        Some(Self::new(probe, Text::of(&[path])?, false))
    }

    /// For commands that are typed. What one of them chose, such as the access port, holds for the next ones. A `call`
    /// looks for its file in [`FOLDER`].
    pub fn typed(probe: Probe) -> Self {
        let folder = Text::of(&[FOLDER, "/"]).unwrap_or(Text::EMPTY);
        Self::new(probe, folder, true)
    }

    fn new(probe: Probe, path: Text<LONGEST_PATH>, is_typed: bool) -> Self {
        let mut files = [File::new(Text::EMPTY); DEEPEST];
        files[0] = File::new(path);
        let doing = if is_typed { Doing::End(true) } else { Doing::Line };
        Self { probe, files, deep: 0, is_typed, bytes: [0; LINE], length: 0, text: Text::EMPTY, doing }
    }

    /// Does the next one. The one before it has to have come to its [`Ask::End`], or is forgotten.
    pub fn enter(&mut self, line: &str) {
        self.deep = 0;
        self.length = line.len().min(LINE);
        self.bytes[..self.length].copy_from_slice(&line.as_bytes()[..self.length]);
        self.doing = if line.len() > LINE { Doing::Fail(Mistake::TooLong.into()) } else { Doing::Begin };
    }

    pub fn next(&mut self, reply: Reply<'_>) -> Ask<'_> {
        let mut reply = reply;
        let out = loop {
            if let Some(out) = self.step(core::mem::take(&mut reply)) {
                break out;
            }
        };
        let file = &self.files[self.deep];
        match out {
            Out::Plain(ask) => ask,
            Out::File(from) => Ask::File { path: file.path.get(), from },
            Out::Message { milliseconds, asks } => Ask::Message { text: self.text.get(), milliseconds, asks },
            Out::Create => Ask::Create(self.text.get()),
            Out::Append => Ask::Append(&self.bytes[..self.length]),
            Out::Failed(why) => Ask::Failed { path: file.path.get(), line: file.line, why },
        }
    }

    /// One step, which may have nothing to ask for.
    fn step(&mut self, reply: Reply<'_>) -> Option<Out> {
        let heard = if let Reply::Heard(heard) = reply { heard } else { 0 };
        match core::mem::replace(&mut self.doing, Doing::Line) {
            Doing::Line if self.is_typed && self.deep == 0 => {
                self.doing = Doing::End(true);
                None
            }
            Doing::Line => {
                self.length = 0;
                self.doing = Doing::Reading(Reading::default());
                Some(Out::File(self.files[self.deep].at))
            }
            Doing::Reading(reading) => self.read(reading, reply),
            Doing::Begin => self.begin(),
            Doing::Command(name) => {
                let result = self.command(name);
                result.unwrap_or_else(|why| {
                    self.doing = Doing::Fail(why);
                    None
                })
            }
            Doing::Errand(mut running, then) => match running.next(&mut self.probe, heard) {
                Next::Pulses(pulses) => {
                    self.doing = Doing::Errand(running, then);
                    Some(Out::Plain(Ask::Pulses(pulses)))
                }
                Next::Done(Ok(value)) => match then {
                    Then::Nothing => None,
                    Then::Say(said) => say(said),
                    Then::Word(address) => say(Said::Word { address, value }),
                    Then::Register(register) => say(Said::Register(register, Some(value))),
                    Then::Core => say(Said::Core(value)),
                },
                Next::Done(Err(why)) => {
                    self.doing = Doing::Fail(why);
                    None
                }
            },
            Doing::Register(mut work, said) => match work.next(&mut self.probe, heard) {
                Event::Pulses(pulses) => {
                    self.doing = Doing::Register(work, said);
                    Some(Out::Plain(Ask::Pulses(pulses)))
                }
                Event::Word(_) => None,
                Event::Done(Ok(word)) => say(match said? {
                    Said::Debug { register, bank, .. } => Said::Debug { register, bank, value: word },
                    Said::Port { port, register, .. } => Said::Port { port, register, value: word },
                    other => other,
                }),
                Event::Done(Err(trouble)) => {
                    self.doing = Doing::Fail(Why::Wire(trouble));
                    None
                }
            },
            Doing::Ports(ports) => self.ports(ports, heard),
            Doing::Registers(at, running) => self.registers(at, running, heard),
            Doing::Dump(dump) => self.dump(dump, reply),
            Doing::Asked => {
                if reply != Reply::Yes {
                    self.doing = Doing::Fail(Why::Stopped);
                }
                None
            }
            Doing::Fail(why) if self.files[self.deep].ignores_errors => say(Said::Trouble(why)),
            Doing::Fail(why) if self.is_typed && self.deep == 0 => {
                self.doing = Doing::End(false);
                say(Said::Trouble(why))
            }
            Doing::Fail(why) => {
                self.doing = Doing::Again;
                Some(Out::Failed(why))
            }
            Doing::Again => {
                if reply == Reply::Yes {
                    self.restart();
                } else {
                    self.leave();
                }
                None
            }
            Doing::End(is_good) => {
                self.doing = Doing::End(is_good);
                Some(Out::Plain(Ask::End(is_good)))
            }
        }
    }

    fn restart(&mut self) {
        let file = &mut self.files[self.deep];
        file.at = 0;
        file.line = 0;
    }

    /// Goes back to the first of the files that called this one and goes on after an error.
    fn leave(&mut self) {
        while self.deep > 0 {
            self.deep -= 1;
            if self.files[self.deep].ignores_errors {
                return;
            }
        }
        self.doing = Doing::End(false);
    }

    fn read(&mut self, reading: Reading, reply: Reply<'_>) -> Option<Out> {
        let mut reading = reading;
        let file = &mut self.files[self.deep];
        let Reply::Text(text) = reply else {
            // The file that called this one is where it is wrong.
            self.doing = Doing::Fail(Why::NoFile);
            self.deep = self.deep.saturating_sub(1);
            return None;
        };
        for &byte in text {
            reading.bytes += 1;
            if byte == b'\n' {
                reading.lines += 1;
                if !reading.is_quoted {
                    file.at += reading.bytes;
                    return self.line(reading);
                }
            }
            if let Some(place) = self.bytes.get_mut(self.length) {
                *place = byte;
                self.length += 1;
            } else {
                reading.is_too_long = true;
            }
            // Quotes keep a whole text together, also over several lines, but not in what is not read as a command.
            if byte == b'"' && file.goes_to.is_none() && self.bytes[0] != b'#' {
                reading.is_quoted = !reading.is_quoted;
            }
        }
        if !text.is_empty() {
            self.doing = Doing::Reading(reading);
            return Some(Out::File(file.at + reading.bytes));
        }
        file.at += reading.bytes;
        if reading.bytes > 0 {
            reading.lines += 1;
            return self.line(reading);
        }
        // The end of the file.
        if let Some((_, line)) = file.goes_to.take() {
            file.line = line;
            self.doing = Doing::Fail(Mistake::NoLabel.into());
        } else if self.deep > 0 {
            self.deep -= 1;
        } else {
            self.doing = Doing::End(true);
        }
        None
    }

    /// The next line is there.
    fn line(&mut self, reading: Reading) -> Option<Out> {
        let file = &mut self.files[self.deep];
        file.line += reading.lines;
        let is_comment = self.bytes[0] == b'#';
        if let Some((label, _)) = file.goes_to {
            if let Ok(Command::Label(name)) = Command::parse(&mut self.bytes[..self.length])
                && name == label.get()
            {
                file.goes_to = None;
            }
        } else if reading.is_too_long && !is_comment {
            self.doing = Doing::Fail(Mistake::TooLong.into());
        } else if !is_comment {
            self.doing = Doing::Begin;
        }
        None
    }

    /// Says which command comes, before it is looked at whole.
    fn begin(&mut self) -> Option<Out> {
        match Name::of(&self.bytes[..self.length]) {
            Some((name, _)) => {
                self.doing = Doing::Command(name);
                let is_shown = !matches!(name, Name::Comment | Name::Label) && !self.files[self.deep].is_quiet;
                is_shown.then_some(Out::Plain(Ask::Status(Status::Command(name))))
            }
            None => {
                if let Err(mistake) = Command::parse(&mut self.bytes[..self.length]) {
                    self.doing = Doing::Fail(mistake.into());
                }
                None
            }
        }
    }

    fn command(&mut self, name: Name) -> Result<Option<Out>, Why> {
        let file = &mut self.files[self.deep];
        let command = match Command::parse(&mut self.bytes[..self.length]) {
            Ok(command) => command,
            // A setting that cannot be stays as it was.
            Err(Mistake::OutOfRange)
                if matches!(
                    name,
                    Name::MaxTries | Name::ClockDelay | Name::IdleBits | Name::BlockSize | Name::Message | Name::Beep
                ) =>
            {
                return Ok(say(Said::Trouble(Mistake::OutOfRange.into())));
            }
            Err(mistake) => return Err(mistake.into()),
        };
        let (port, tries) = (file.port, file.tries);
        let errand = |errand, then| Doing::Errand(Running::new(errand, port, tries), then);
        let core = |task, then| Doing::Errand(Running::new(Errand::Core(Core::new(task)), port, 1), then);
        self.doing = match command {
            Command::Nothing | Command::Label(_) => Doing::Line,
            Command::Goto(_) if self.is_typed && self.deep == 0 => return Err(Mistake::OnlyInAFile.into()),
            Command::Goto(label) => {
                file.goes_to = Some((Text::of(&[label]).ok_or(Mistake::TooLong)?, file.line));
                self.restart();
                Doing::Line
            }
            Command::Call(name) => {
                let folder = file.path.get().rfind('/').map_or("", |end| &file.path.get()[..=end]);
                let path = Text::of(&[folder, name, ENDING]).ok_or(Mistake::TooLong)?;
                let next = self.files.get_mut(self.deep + 1).ok_or(Mistake::TooDeep)?;
                *next = File::new(path);
                self.deep += 1;
                Doing::Line
            }
            Command::Status { is_shown } => {
                file.is_quiet = !is_shown;
                Doing::Line
            }
            Command::Errors { are_ignored } => {
                file.ignores_errors = are_ignored;
                Doing::Line
            }
            Command::Message { milliseconds, text, asks } => {
                self.text = Text::of(&[text]).ok_or(Mistake::TooLong)?;
                if asks {
                    self.doing = Doing::Asked;
                } else if file.is_quiet {
                    return Ok(Some(Out::Plain(Ask::Wait(milliseconds))));
                }
                return Ok(Some(Out::Message { milliseconds, asks }));
            }
            Command::Beep(tune) => return Ok(Some(Out::Plain(Ask::Beep(tune)))),
            Command::MaxTries(tries) => {
                file.tries = tries;
                Doing::Line
            }
            Command::ClockDelay(delay) => return Ok(Some(Out::Plain(Ask::ClockDelay(delay)))),
            Command::IdleBits(idle) => {
                self.probe.habits.idle = idle;
                Doing::Line
            }
            Command::BlockSize(size) => {
                file.block = size;
                Doing::Line
            }
            Command::Abort => Doing::Register(Work::new(Job::Recover), None),
            Command::Dump { file: name, address, length, skips, takes_less } => {
                self.text = Text::of(&[name]).ok_or(Mistake::TooLong)?;
                let step = DumpStep::Create;
                Doing::Dump(Dump { address, length, skips, takes_less, done: 0, tries, came: 0, step })
            }
            Command::Modify { address, value, mask } => errand(Errand::Modify { address, value, mask }, Then::Nothing),
            Command::Write { address, value } => errand(Errand::Write { address, value }, Then::Nothing),
            Command::Read { address } => errand(Errand::Read(address), Then::Word(address)),
            Command::WriteDebug { value, register, bank } => {
                Doing::Register(Work::new(Job::WriteDebug { register: register * 4, bank, value }), None)
            }
            Command::ReadDebug { register, bank } => {
                let said = Said::Debug { register, bank, value: 0 };
                Doing::Register(Work::new(Job::ReadDebug { register: register * 4, bank }), Some(said))
            }
            Command::Ports => Doing::Ports(Ports::new(0, u8::MAX, false)),
            Command::SelectPort(port) => Doing::Ports(Ports::new(port, port, true)),
            Command::ReadPort { register } => {
                let said = Said::Port { port, register, value: 0 };
                Doing::Register(Work::new(Job::ReadPort { port, register }), Some(said))
            }
            Command::WritePort { value, register } => {
                Doing::Register(Work::new(Job::WritePort { port, register, value }), None)
            }
            Command::Halt => core(Task::Halt, Then::Say(Said::Halted)),
            Command::Step => core(Task::Step, Then::Say(Said::Stepped)),
            Command::Resume => core(Task::Resume, Then::Say(Said::Resumed)),
            Command::Registers => Doing::Registers(0, None),
            Command::ReadRegister(register) => core(Task::Read(register), Then::Register(register)),
            Command::WriteRegister(register, value) => core(Task::Write(register, value), Then::Nothing),
            Command::CoreId => errand(Errand::Read(cortex::ID), Then::Core),
        };
        Ok(None)
    }

    fn ports(&mut self, ports: Ports, heard: u64) -> Option<Out> {
        let mut ports = ports;
        let result = match ports.step {
            PortStep::Begin => {
                ports.work = Work::new(Job::ReadPort { port: ports.port, register: access::ID });
                ports.step = PortStep::Id;
                let status = Status::Port(ports.port);
                self.doing = Doing::Ports(ports);
                return (!self.files[self.deep].is_quiet).then_some(Out::Plain(Ask::Status(status)));
            }
            _ => match ports.work.next(&mut self.probe, heard) {
                Event::Pulses(pulses) => {
                    self.doing = Doing::Ports(ports);
                    return Some(Out::Plain(Ask::Pulses(pulses)));
                }
                Event::Word(word) => Ok(word),
                Event::Done(result) => result,
            },
        };
        let out = match (ports.step, result) {
            // Without power there will be no port, and with a chip that does not say so there may be one.
            (PortStep::Power, _) => {
                ports.step = PortStep::Begin;
                self.doing = Doing::Ports(ports);
                return None;
            }
            (PortStep::Id, Ok(id)) if PortId(id).is_real() => {
                ports.work = Work::new(Job::ReadPort { port: ports.port, register: access::BASE });
                ports.step = PortStep::Base(PortId(id));
                self.doing = Doing::Ports(ports);
                return None;
            }
            (PortStep::Base(id), base) => {
                if ports.is_chosen {
                    self.files[self.deep].port = ports.port;
                }
                say(Said::Found { port: ports.port, id, base: base.ok().map(PortBase) })
            }
            (PortStep::Id | PortStep::Begin, _) => {
                if ports.is_chosen {
                    self.doing = Doing::Fail(Why::NoPort);
                }
                None
            }
        };
        if ports.port < ports.last {
            ports.port += 1;
            ports.step = PortStep::Begin;
            self.doing = Doing::Ports(ports);
        }
        out
    }

    /// One after the other. A core that runs is said, and is no reason to stop.
    fn registers(&mut self, at: usize, running: Option<Running>, heard: u64) -> Option<Out> {
        let (register, _) = REGISTERS.get(at)?;
        let port = self.files[self.deep].port;
        let new = || Running::new(Errand::Core(Core::new(Task::Read(*register))), port, 1);
        let mut running = running.unwrap_or_else(new);
        let value = match running.next(&mut self.probe, heard) {
            Next::Pulses(pulses) => {
                self.doing = Doing::Registers(at, Some(running));
                return Some(Out::Plain(Ask::Pulses(pulses)));
            }
            Next::Done(Err(why @ Why::Core(cortex::Trouble::Running))) => return say(Said::Trouble(why)),
            // The rest are of the same kind.
            Next::Done(Err(Why::Core(cortex::Trouble::NoFloat))) => return None,
            Next::Done(result) => result.ok(),
        };
        self.doing = Doing::Registers(at + 1, None);
        say(Said::Register(*register, value))
    }

    fn dump(&mut self, dump: Dump, reply: Reply<'_>) -> Option<Out> {
        let mut dump = dump;
        let File { port, tries, block, is_quiet, .. } = self.files[self.deep];
        let piece = (dump.length - dump.done).min(u32::from(block)).min(LINE as u32) as usize;
        let is_saved = reply != Reply::No;
        let out = match dump.step {
            DumpStep::Create => {
                dump.step = DumpStep::Created;
                Some(Out::Create)
            }
            DumpStep::Created | DumpStep::Append if !is_saved => {
                self.doing = Doing::Fail(Why::NotSaved);
                return None;
            }
            DumpStep::Append | DumpStep::Created => {
                if matches!(dump.step, DumpStep::Append) {
                    dump.done += piece as u32;
                }
                if dump.done == dump.length {
                    return None;
                }
                dump.tries = tries;
                dump.step = DumpStep::Piece;
                let status = Status::Dump { address: dump.address, done: dump.done, length: dump.length };
                (!is_quiet).then_some(Out::Plain(Ask::Status(status)))
            }
            DumpStep::Piece => {
                let (address, count) = (dump.address.wrapping_add(dump.done), piece.div_ceil(4) as u16);
                dump.came = 0;
                dump.step = DumpStep::Read(Work::new(Job::ReadWords { port, address, count }));
                None
            }
            DumpStep::Read(ref mut work) => {
                let heard = if let Reply::Heard(heard) = reply { heard } else { 0 };
                match work.next(&mut self.probe, heard) {
                    Event::Pulses(pulses) => Some(Out::Plain(Ask::Pulses(pulses))),
                    Event::Word(word) => {
                        if let Some(place) = self.bytes.get_mut(dump.came..dump.came + 4) {
                            place.copy_from_slice(&word.to_le_bytes());
                        }
                        dump.came += 4;
                        None
                    }
                    Event::Done(Ok(_)) => {
                        self.length = piece;
                        dump.step = DumpStep::Append;
                        Some(Out::Append)
                    }
                    Event::Done(Err(_)) if dump.tries > 1 => {
                        dump.tries -= 1;
                        dump.step = DumpStep::Piece;
                        Some(Out::Plain(Ask::Wait(REST)))
                    }
                    Event::Done(Err(_)) if dump.skips => {
                        for place in self.bytes.as_chunks_mut().0 {
                            *place = UNREAD.to_le_bytes();
                        }
                        self.length = piece;
                        dump.step = DumpStep::Append;
                        Some(Out::Append)
                    }
                    Event::Done(Err(_)) if dump.takes_less && dump.done > 0 => return None,
                    Event::Done(Err(trouble)) => {
                        self.doing = Doing::Fail(Why::Wire(trouble));
                        return None;
                    }
                }
            }
        };
        self.doing = Doing::Dump(dump);
        out
    }
}

impl Ports {
    const fn new(port: u8, last: u8, is_chosen: bool) -> Self {
        Self { port, last, step: PortStep::Power, work: Work::new(Job::PowerUp), is_chosen }
    }
}
