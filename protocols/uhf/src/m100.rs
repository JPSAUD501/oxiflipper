// SPDX-License-Identifier: GPL-3.0-only

//! The whole of what a person does with a YRM100: finding a tag, reading all of it, changing it, locking it and killing it.
//!
//! What changes a tag is done to the one that the last [`Job::Find`] or [`Job::Read`] found, and to no other that is near.

use crate::frame::{About, Answer, Command, Frames, Label, Packet, Refusal};
use crate::tag::{Bank, Epc, Lock, Passwords, Region, Tag, Target, Words};

/// The speeds that a module can have, in baud. It starts with the last one.
pub const SPEEDS: [u32; 4] = [9600, 19_200, 38_400, 115_200];

/// How strong Momentum's app lets a module send at most, in hundredths of a dBm.
pub const STRONGEST: u16 = 2700;

/// How long a module has to answer, in milliseconds. The document does not say it: this is Assumed, from the time that a
/// tag has to write by the standard, which is 20 ms for each word.
const ANSWER: u64 = 300;
const CHANGE: u64 = 1500;

/// How often a command goes again when the tag, or the module, says nothing.
const ATTEMPTS: u8 = 10;
const CALLS: u8 = 3;

/// How many words the largest bank that is looked for has. Momentum's app looks no further either.
const LARGEST: u16 = 64;
const PIECE: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job<'a> {
    /// Whether there is a module, and what it says about itself.
    About,
    /// Waits for a tag. It ends only when there is one.
    Find,
    /// Waits for a tag, and reads all of its banks. Without a password it is 0.
    Read {
        password: u32,
    },
    Write {
        password: u32,
        changes: &'a Changes,
    },
    Lock {
        password: u32,
        target: Target,
        lock: Lock,
    },
    /// The password is the one for that. A tag whose password is 0 cannot be killed.
    Kill {
        password: u32,
    },
    Region(Region),
    /// In hundredths of a dBm.
    Power(u16),
    /// The module and the line go on at this speed.
    Speed(u32),
}

/// What of a tag is to become something else. They are written in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Changes {
    pub user: Option<Words<64>>,
    /// Few tags let anybody write this one.
    pub tid: Option<Words<64>>,
    pub kill: Option<u32>,
    pub access: Option<u32>,
    pub epc: Option<Epc>,
}

/// One of the [`Changes`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    User,
    Tid,
    KillPassword,
    AccessPassword,
    Epc,
}

impl Part {
    const ALL: [Self; 5] = [Self::User, Self::Tid, Self::KillPassword, Self::AccessPassword, Self::Epc];
}

impl Changes {
    /// The next words of a part from this one on, where they go, and how many of the part were written before.
    fn piece(&self, part: Part, at: usize) -> Option<(Bank, u16, Words<32>)> {
        let (bank, start, words) = match part {
            Part::User => (Bank::User, 0, self.user?),
            Part::Tid => (Bank::Tid, 0, self.tid?),
            Part::KillPassword => (Bank::Reserved, 0, Words::of(&self.kill?.to_be_bytes())?),
            Part::AccessPassword => (Bank::Reserved, 2, Words::of(&self.access?.to_be_bytes())?),
            Part::Epc => {
                let epc = self.epc?;
                // The word before the control is the sum, which the tag makes by itself.
                let mut bytes = [0; 64];
                bytes[..2].copy_from_slice(&epc.control().0.to_be_bytes());
                let code = epc.code().bytes();
                bytes[2..][..code.len()].copy_from_slice(code);
                (Bank::Epc, 1, Words::of(&bytes[..2 + code.len()])?)
            }
        };
        let rest = words.bytes().get(at * 2..).filter(|rest| !rest.is_empty())?;
        let piece = Words::of(&rest[..rest.len().min(PIECE * 2)])?;
        Some((bank, start + at as u16, piece))
    }
}

/// What the module wants next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step<'a> {
    /// There is no job.
    Idle,
    Send(&'a [u8]),
    /// Give to [`M100::hear`] what comes on the line, and ask again after that or at this time.
    Listen {
        until: u64,
    },
    /// Go on at this speed, once all is sent.
    Speed(u32),
    /// What was found is in [`M100::tag`] or in [`M100::about`].
    Done,
    Failed(Fault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// There is no module on the line, or not at this speed.
    Silent,
    /// No tag was found before.
    NoTag,
    Refused(Refusal),
}

#[derive(Clone, Debug)]
pub struct M100 {
    stage: Stage,
    line: Line,
    frames: Frames,
    packet: Packet,
    /// How often the command went out and nothing came of it.
    failures: u8,
    about: [Label; 3],
    tag: Option<Tag>,
    changes: Changes,
    part: Option<Part>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Free,
    Listening { until: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    About(About),
    Find(After),
    Select(Epc, Work),
    /// How big a bank is, by halves: it has at least `known` words and less than `beyond`.
    Size {
        password: u32,
        bank: Longer,
        known: u16,
        beyond: u16,
    },
    Passwords {
        password: u32,
    },
    Write {
        password: u32,
        part: Part,
        at: usize,
    },
    Tell(Command),
    Speed(u32),
    Done,
    Failed(Fault),
}

/// What follows once there is a tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum After {
    Nothing,
    Read { password: u32 },
}

/// What is done to a tag that was selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    Read { password: u32 },
    Write { password: u32 },
    Tell(Command),
}

/// The banks that do not have the same length in each tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Longer {
    Tid,
    User,
}

impl Default for M100 {
    fn default() -> Self {
        Self::new()
    }
}

impl M100 {
    pub fn new() -> Self {
        Self {
            stage: Stage::Idle,
            line: Line::Free,
            frames: Frames::new(),
            packet: Command::Stop.packet(),
            failures: 0,
            about: [Label::default(); 3],
            tag: None,
            changes: Changes::default(),
            part: None,
        }
    }

    /// The last tag that was found, with as much of it as was read. After a write it has the new code, and all else as it
    /// was read.
    pub const fn tag(&self) -> Option<&Tag> {
        self.tag.as_ref()
    }

    /// Takes a tag that was found before, such as a saved one, for the one to change.
    pub const fn choose(&mut self, tag: Tag) {
        self.tag = Some(tag);
    }

    /// What the module said about itself in the last [`Job::About`].
    pub fn about(&self, about: About) -> &str {
        self.about[about as usize].text()
    }

    /// The part that the last write is at, or that it failed at. The ones before it are in the tag.
    pub const fn part(&self) -> Option<Part> {
        self.part
    }

    /// Starts a job, instead of any that is not done. That is also how one is stopped before its time.
    pub fn begin(&mut self, job: Job<'_>) {
        self.line = Line::Free;
        self.failures = 0;
        self.part = None;
        let epc = self.tag.map(|tag| tag.epc);
        let to_tag = |work| epc.map_or(Stage::Failed(Fault::NoTag), |epc| Stage::Select(epc, work));
        self.stage = match job {
            Job::About => Stage::About(About::Hardware),
            Job::Find => Stage::Find(After::Nothing),
            Job::Read { password } => Stage::Find(After::Read { password }),
            Job::Write { password, changes } => {
                self.changes = *changes;
                to_tag(Work::Write { password })
            }
            Job::Lock { password, target, lock } => to_tag(Work::Tell(Command::Lock { password, target, lock })),
            Job::Kill { password } => to_tag(Work::Tell(Command::Kill { password })),
            Job::Region(region) => Stage::Tell(Command::SetRegion(region)),
            Job::Power(power) => Stage::Tell(Command::SetPower(power)),
            Job::Speed(speed) => Stage::Speed(speed),
        };
    }

    /// Ends the job where it is.
    pub const fn stop(&mut self) {
        self.stage = Stage::Idle;
        self.line = Line::Free;
    }

    /// What to do now. `now` is in milliseconds, from any start.
    pub fn next(&mut self, now: u64) -> Step<'_> {
        if let Line::Listening { until } = self.line {
            if now < until {
                return Step::Listen { until };
            }
            self.again(Fault::Silent, CALLS);
        }
        self.line = Line::Free;
        if let Some(command) = self.command() {
            let time = match command {
                Command::Write { .. } | Command::Lock { .. } | Command::Kill { .. } => CHANGE,
                _ => ANSWER,
            };
            self.line = Line::Listening { until: now + time };
            self.frames = Frames::new();
            self.packet = command.packet();
            return Step::Send(self.packet.bytes());
        }
        match self.stage {
            Stage::Speed(speed) if self.failures == 0 => {
                // This one gets no answer, so the count of what failed says that it was sent.
                self.failures = 1;
                self.packet = Command::Speed(speed).packet();
                Step::Send(self.packet.bytes())
            }
            Stage::Speed(speed) => {
                self.stage = Stage::Done;
                Step::Speed(speed)
            }
            Stage::Done => {
                self.stage = Stage::Idle;
                Step::Done
            }
            Stage::Failed(fault) => {
                self.stage = Stage::Idle;
                Step::Failed(fault)
            }
            _ => Step::Idle,
        }
    }

    fn command(&self) -> Option<Command> {
        let read = |password, bank, count| Command::Read { password, bank, address: 0, count };
        Some(match self.stage {
            Stage::About(about) => Command::About(about),
            Stage::Find(_) => Command::Poll,
            Stage::Select(epc, _) => Command::Select(*epc.code()),
            Stage::Size { password, bank, known, beyond } => {
                let bank = match bank {
                    Longer::Tid => Bank::Tid,
                    Longer::User => Bank::User,
                };
                read(password, bank, known.midpoint(beyond))
            }
            Stage::Passwords { password } => read(password, Bank::Reserved, 4),
            Stage::Write { password, part, at } => {
                let (bank, address, words) = self.changes.piece(part, at)?;
                Command::Write { password, bank, address, words }
            }
            Stage::Tell(command) => command,
            Stage::Idle | Stage::Speed(_) | Stage::Done | Stage::Failed(_) => return None,
        })
    }

    /// Takes what came on the line.
    pub fn hear(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if self.line == Line::Free {
                return;
            }
            if let Some(answer) = self.frames.feed(*byte) {
                self.answered(answer);
            }
        }
    }

    fn answered(&mut self, answer: Answer) {
        let stage = match (self.stage, answer) {
            (Stage::About(about), Answer::About(which, label)) if about == which => {
                self.about[about as usize] = label;
                let next = About::ALL.into_iter().nth(about as usize + 1);
                next.map_or(Stage::Done, Stage::About)
            }
            (Stage::Find(after), Answer::Seen { epc, strength }) => {
                self.tag = Some(Tag { epc, strength, tid: Words::new(), user: Words::new(), passwords: None });
                match after {
                    After::Nothing => Stage::Done,
                    After::Read { password } => Stage::Select(epc, Work::Read { password }),
                }
            }
            // There is none yet.
            (Stage::Find(_), Answer::Refused(Refusal::NoTag | Refusal::Busy)) => self.stage,
            (Stage::Select(_, work), Answer::Did(0x0C)) => match work {
                Work::Read { password } => size(password, Longer::Tid),
                Work::Write { password } => written(password, &self.changes, Part::User, 0),
                Work::Tell(command) => Stage::Tell(command),
            },
            (Stage::Size { password, bank, known, beyond }, answer) => {
                let count = known.midpoint(beyond);
                let (known, beyond) = match answer {
                    Answer::Read { words, .. } if words.count() == usize::from(count) => {
                        if let Some(tag) = &mut self.tag {
                            match bank {
                                Longer::Tid => tag.tid = words,
                                Longer::User => tag.user = words,
                            }
                        }
                        (count, beyond)
                    }
                    // Some tags have no word for it, and only say that it is wrong.
                    Answer::Refused(Refusal::Overrun | Refusal::Tag(_)) => (known, count),
                    // It cannot be read, whatever its size.
                    Answer::Refused(Refusal::Locked) => (known, known + 1),
                    answer => return self.disappointed(answer),
                };
                match bank {
                    _ if beyond - known > 1 => Stage::Size { password, bank, known, beyond },
                    Longer::Tid => size(password, Longer::User),
                    Longer::User => Stage::Passwords { password },
                }
            }
            (Stage::Passwords { .. }, Answer::Read { words, .. }) => {
                let half = |at: usize| words.bytes().get(at..)?.first_chunk().copied().map(u32::from_be_bytes);
                let passwords = half(0).zip(half(4)).map(|(kill, access)| Passwords { kill, access });
                if let Some(tag) = &mut self.tag {
                    tag.passwords = passwords;
                }
                Stage::Done
            }
            (Stage::Passwords { .. }, Answer::Refused(Refusal::Overrun | Refusal::Locked | Refusal::Tag(_))) => {
                Stage::Done
            }
            (Stage::Write { password, part, at }, Answer::Did(0x49)) => {
                let password = match part {
                    // From here on the tag wants the new one.
                    Part::AccessPassword => self.changes.access.unwrap_or(password),
                    _ => password,
                };
                if let (Part::Epc, Some(tag), Some(epc)) = (part, &mut self.tag, self.changes.epc) {
                    tag.epc = epc;
                }
                written(password, &self.changes, part, at + PIECE)
            }
            (Stage::Tell(command), Answer::Did(code)) if command.code() == code => Stage::Done,
            (_, answer) => return self.disappointed(answer),
        };
        if let Stage::Write { part, .. } = stage {
            self.part = Some(part);
        }
        self.stage = stage;
        self.line = Line::Free;
        self.failures = 0;
    }

    /// It is not what was asked for. What is not an answer to that is passed over.
    fn disappointed(&mut self, answer: Answer) {
        if let Answer::Refused(refusal) = answer {
            // Only what may be better the next time is worth another.
            let attempts = if refusal == Refusal::Unanswered { ATTEMPTS } else { 1 };
            self.again(Fault::Refused(refusal), attempts);
            self.line = Line::Free;
        }
    }

    fn again(&mut self, fault: Fault, attempts: u8) {
        self.failures += 1;
        if self.failures >= attempts {
            self.stage = Stage::Failed(fault);
        }
    }
}

const fn size(password: u32, bank: Longer) -> Stage {
    Stage::Size { password, bank, known: 0, beyond: LARGEST + 1 }
}

/// Where a write goes on: with the rest of a part, or with the next one that there is.
fn written(password: u32, changes: &Changes, part: Part, at: usize) -> Stage {
    if changes.piece(part, at).is_some() {
        return Stage::Write { password, part, at };
    }
    let mut rest = Part::ALL.into_iter().skip(part as usize + 1);
    match rest.find(|part| changes.piece(*part, 0).is_some()) {
        Some(part) => Stage::Write { password, part, at: 0 },
        None => Stage::Done,
    }
}
