// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Display;
use core::str::{self, FromStr};

use crate::ask::{COMMAND, Kind, Verb, one_line};
use crate::buffer::Buffer;
use crate::hold::{Hold, Says};
use crate::news::is_nothing;
use crate::{Answer, Ask, Done, Fault, News, Outside, Reader, Refused, Value};

/// How much of a line of the board is kept: a message of a socket is one.
const LINE: usize = 512;
/// The board cuts a longer message into several.
const MESSAGE: usize = 128;
/// How much of a file the board takes at once.
const PART: usize = 128;

const PING: &[u8] = b"[PING]\n";
const PONG: &[u8] = b"[PONG]";
const STOP: &[u8] = b"[SOCKET/STOP]\n";
const STOPPED: &[u8] = b"[SOCKET/STOPPED]";
const JOINED: &[u8] = b"WiFi connected to ";

/// All times are in milliseconds.
///
/// What the board says at once has no gap as long as this. So after one, a line that has no end is whole all the same: some
/// errors are sent without it.
const QUIET: u32 = 500;
/// A board that starts looks for its networks first, for ten seconds each, and answers after that.
const FINDS: u32 = 12_000;
const AGAIN: u32 = 1_000;
/// The board gives up on a server that was silent for two seconds.
const STALLS: u32 = 5_000;
/// The board waits five seconds for the next bytes of a file, and until then takes everything for them.
const HUSH: u32 = 6_000;
/// The last words of an answer, or a goodbye, come at once.
const LAST: u32 = 3_000;

/// The Flipper's side of what it and the board say to each other. The time is that of an app: milliseconds from a clock that
/// goes round.
///
/// One thing goes on at a time. [`ask`](Self::ask) begins it, and [`News::End`] is its end.
pub struct Board {
    phase: Phase,
    /// What was asked last.
    kind: Kind,
    due: Option<Due>,
    /// Stays until the board answered, because it may have to be asked in another way.
    command: Buffer<COMMAND>,
    line: Buffer<LINE>,
    hold: Hold,
    /// What was asked is over, and it was not said yet.
    end: Option<Result<Done, Fault>>,
    /// When a byte came or went last, and when one came.
    since: u32,
    heard: u32,
    /// The board may still be saying something from before, so what comes means nothing until it is quiet.
    is_behind: bool,
    /// This board cannot pass an answer on in parts.
    is_whole: bool,
    /// The board still waits for the rest of a file that does not come.
    owes_file: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Says nothing, because it would end up in a file.
    Hushed,
    /// Asks if the board is there, before anything else is sent.
    Finding {
        is_answered: bool,
    },
    Waiting,
    /// What a BW16 says instead of the first line of an answer.
    Headers(Answer),
    Body {
        left: Option<u32>,
    },
    /// Everything that comes is the answer.
    Raw {
        is_heard: bool,
    },
    Networks(List),
    PublicAddress,
    Uploading {
        left: u32,
    },
    /// All came but the last line.
    Ending {
        done: Done,
        is_blank: bool,
    },
    Open,
    Closing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Before,
    Between,
    Name,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Due {
    Ping,
    Command,
    Stop,
}

/// What to do for the board. It cannot be printed, because a command may have a password in it.
pub enum Order<'a> {
    Send(&'a [u8]),
    /// Send the next bytes of the file as they are, at most this many, and tell with [`Board::sent`] how many.
    Upload {
        most: usize,
    },
}

/// What goes on, for whoever shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Idle,
    /// Looks for the board, or waits until it is done with what was stopped.
    Finding,
    /// The board has it, and there is no answer yet.
    Waiting,
    Receiving,
    Sending,
    /// The socket is open.
    Open,
}

/// [`News`] before it is known where its bytes are.
enum What<'b> {
    Answer(Answer),
    Piece(&'b [u8]),
    Held,
    Text,
    IsJoined(bool),
    Network,
    Opened,
    Message,
    Joined,
    NotJoined(Fault),
    End(Result<Done, Fault>),
}

impl Board {
    /// The port has 115200 baud, 8 bits, no parity and one stop bit.
    pub const SPEED: u32 = 115_200;

    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            kind: Kind::Presence,
            due: None,
            command: Buffer::new(),
            line: Buffer::new(),
            hold: Hold::new(),
            end: None,
            since: 0,
            heard: 0,
            is_behind: false,
            is_whole: false,
            owes_file: false,
        }
    }

    pub fn ask(&mut self, ask: &Ask<'_>, now: u32) -> Result<(), Refused> {
        if self.phase != Phase::Idle || self.end.is_some() {
            return Err(Refused::Busy);
        }
        if let Err(refused) = ask.write(self.is_whole, &mut self.command) {
            self.command.wipe();
            return Err(refused);
        }
        self.kind = ask.kind();
        self.line.close();
        (self.since, self.heard) = (now, now);
        if self.owes_file {
            self.phase = Phase::Hushed;
        } else {
            self.find();
        }
        Ok(())
    }

    /// Sends a message through the socket. It has at most 128 bytes, and is one line. The one before has to be out.
    pub fn say(&mut self, message: &dyn Display) -> Result<(), Refused> {
        if self.phase != Phase::Open {
            return Err(Refused::NotOpen);
        }
        if self.due.is_some() {
            return Err(Refused::Busy);
        }
        self.command.wipe();
        if one_line(message, &mut self.command).is_err() || self.command.bytes().len() > MESSAGE {
            return Err(Refused::TooLong);
        }
        self.command.push(b"\n");
        self.due = Some(Due::Command);
        Ok(())
    }

    /// Stops what goes on, whatever it is. A socket ends with a [`News::End`], after the last [`next`](Self::next). All else
    /// is over at once, with no news. The board cannot be stopped, so the next thing waits until it said all of this one.
    pub fn stop(&mut self) {
        match self.phase {
            Phase::Idle | Phase::Closing => {}
            Phase::Open => self.close(),
            Phase::Waiting if self.kind == Kind::Socket && self.due.is_none() => self.close(),
            phase => {
                self.owes_file |= matches!(phase, Phase::Uploading { .. });
                self.is_behind = true;
                self.rest();
            }
        }
    }

    /// The port lost bytes. What was on its way is not to be trusted.
    pub fn lost(&mut self) {
        match self.phase {
            // What the board says here is only that something went wrong with the file, and it says so.
            Phase::Idle | Phase::Hushed | Phase::Uploading { .. } | Phase::Closing => {}
            Phase::Finding { .. } | Phase::Open => self.line.mark_cut(),
            _ => self.fail_behind(Fault::Damaged),
        }
    }

    pub const fn stage(&self) -> Stage {
        match self.phase {
            Phase::Idle => Stage::Idle,
            Phase::Hushed | Phase::Finding { .. } => Stage::Finding,
            Phase::Waiting | Phase::Headers(_) | Phase::PublicAddress => Stage::Waiting,
            Phase::Body { .. } | Phase::Raw { .. } | Phase::Networks(_) | Phase::Ending { .. } => Stage::Receiving,
            Phase::Uploading { .. } => Stage::Sending,
            Phase::Open | Phase::Closing => Stage::Open,
        }
    }

    /// The next thing to do. Call it until there is nothing, after anything that went in.
    pub fn next(&mut self, now: u32) -> Option<Order<'_>> {
        let Some(due) = self.due.take() else {
            let Phase::Uploading { left } = self.phase else { return None };
            return Some(Order::Upload { most: PART.min(left as usize) });
        };
        self.since = now;
        Some(Order::Send(match due {
            Due::Ping => PING,
            Due::Command => self.command.bytes(),
            Due::Stop => STOP,
        }))
    }

    /// So many bytes of the file went out.
    pub fn sent(&mut self, count: usize, now: u32) {
        if let Phase::Uploading { left } = self.phase {
            let left = left.saturating_sub(count as u32);
            self.since = now;
            self.phase = if left == 0 { Phase::Waiting } else { Phase::Uploading { left } };
        }
    }

    /// Takes bytes up to the next news. None is that all were taken and there is none.
    pub fn feed<'a, 'b: 'a>(&'a mut self, bytes: &mut &'b [u8], now: u32) -> Option<News<'a>> {
        if !bytes.is_empty() {
            (self.since, self.heard) = (now, now);
        }
        self.hold.settle();
        let what = loop {
            if let Some(end) = self.end.take() {
                break What::End(end);
            }
            let (&byte, rest) = bytes.split_first()?;
            let what = match self.phase {
                Phase::Body { left } => self.body(left, bytes),
                Phase::Raw { .. } => self.raw(bytes),
                Phase::Networks(list) => {
                    *bytes = rest;
                    self.network(list, byte)
                }
                _ => {
                    let length = bytes.iter().position(|byte| *byte == b'\n');
                    let (line, rest) = bytes.split_at(length.unwrap_or(bytes.len()));
                    // Byte by byte, so that the beginning of a line is there when all of it does not fit.
                    line.iter().for_each(|byte| self.line.push(&[*byte]));
                    *bytes = rest.get(1..).unwrap_or_default();
                    if length.is_some() { self.line_over() } else { None }
                }
            };
            if let Some(what) = what {
                break what;
            }
        };
        Some(self.news(what))
    }

    /// When to call [`tick`](Self::tick), if nothing comes before.
    pub fn wakes(&self) -> Option<u32> {
        let after = |span| Some(self.since.wrapping_add(span));
        if self.end.is_some() {
            return after(0);
        }
        match self.phase {
            Phase::Idle | Phase::Open | Phase::Uploading { .. } => None,
            Phase::Finding { is_answered: true } => after(QUIET),
            Phase::Finding { is_answered: false } => {
                let left = FINDS.saturating_sub(self.since.wrapping_sub(self.heard));
                after(AGAIN.min(left))
            }
            Phase::Body { .. } if self.hold.says(self.verb().mark()).is_some() => after(QUIET),
            _ if self.has_open_line() => after(QUIET),
            _ => after(self.patience()),
        }
    }

    /// Tells the time. Give the bytes that came first, and call it until there is no news.
    pub fn tick(&mut self, now: u32) -> Option<News<'_>> {
        self.hold.settle();
        let what = loop {
            if let Some(end) = self.end.take() {
                break What::End(end);
            }
            let silence = now.wrapping_sub(self.since);
            let phase = self.phase;
            match phase {
                Phase::Idle | Phase::Open | Phase::Uploading { .. } => return None,
                Phase::Hushed if silence >= HUSH => {
                    (self.since, self.heard) = (now, now);
                    self.find();
                }
                Phase::Finding { is_answered: true } if silence >= QUIET => self.found(),
                Phase::Finding { is_answered: false } if now.wrapping_sub(self.heard) >= FINDS => {
                    self.fail_behind(Fault::NoBoard);
                }
                Phase::Finding { is_answered: false } if silence >= AGAIN => {
                    // Both may be answered in the end, and the second answer is not one to what is asked next.
                    self.is_behind = true;
                    self.due = Some(Due::Ping);
                    self.since = now;
                }
                Phase::Finding { .. } => return None,
                Phase::Body { left } if silence >= QUIET && self.body_over(left) => {}
                _ if self.has_open_line() && silence >= QUIET => {
                    if let Some(what) = self.line_over() {
                        break what;
                    }
                }
                _ if silence >= self.patience() => self.give_up(),
                _ => return None,
            }
        };
        Some(self.news(what))
    }

    fn news<'a>(&'a self, what: What<'a>) -> News<'a> {
        match what {
            What::Answer(answer) => News::Answer(answer),
            What::Piece(bytes) => News::Body(Outside::whole(bytes)),
            What::Held => News::Body(Outside::whole(self.hold.released())),
            What::Text => News::Text(self.line.outside()),
            What::IsJoined(is_joined) => News::IsJoined(is_joined),
            What::Network => News::Network(self.line.outside()),
            What::Opened => News::Opened,
            What::Message => News::Message(self.line.outside()),
            What::Joined => {
                let line = self.line.outside();
                News::Joined(Outside { bytes: line.bytes.get(JOINED.len()..).unwrap_or_default(), ..line })
            }
            What::NotJoined(fault) => News::NotJoined(fault),
            What::End(end) => News::End(end),
        }
    }

    fn verb(&self) -> Verb {
        match self.kind {
            Kind::Request(verb) => verb,
            Kind::Upload(_) => Verb::Post,
            _ => Verb::Get,
        }
    }

    const fn is_request(&self) -> bool {
        matches!(self.kind, Kind::Request(_) | Kind::Upload(_))
    }

    /// How long nothing may come in this phase.
    const fn patience(&self) -> u32 {
        match self.phase {
            Phase::Hushed => HUSH,
            Phase::Body { .. } => STALLS,
            Phase::Raw { is_heard: true } | Phase::Ending { .. } | Phase::Closing => LAST,
            _ => match self.kind {
                // The board first joins a network again when it has to, looks through all that it knows, and only then asks
                // the server.
                Kind::Request(_) | Kind::Upload(_) | Kind::Join | Kind::Own => 30_000,
                Kind::Save | Kind::PublicAddress | Kind::Scan | Kind::Socket => 20_000,
                _ => LAST,
            },
        }
    }

    /// A line began, and it may be whole without an end.
    fn has_open_line(&self) -> bool {
        let is_line = !matches!(self.phase, Phase::Hushed | Phase::Networks(List::Between | List::Name));
        self.line.is_open() && is_line
    }

    fn rest(&mut self) {
        self.phase = Phase::Idle;
        self.due = None;
        self.end = None;
        self.command.wipe();
        self.line.close();
    }

    fn finish(&mut self, done: Done) {
        self.rest();
        self.end = Some(Ok(done));
    }

    fn fail(&mut self, fault: Fault) {
        self.rest();
        self.end = Some(Err(fault));
    }

    fn fail_behind(&mut self, fault: Fault) {
        self.is_behind = true;
        self.fail(fault);
    }

    fn close(&mut self) {
        self.due = Some(Due::Stop);
        self.phase = Phase::Closing;
    }

    fn give_up(&mut self) {
        self.is_behind = true;
        match self.phase {
            Phase::Raw { is_heard: true } | Phase::Closing => self.finish(Done::Done),
            Phase::Ending { done, .. } => self.finish(done),
            Phase::Body { left } => {
                let held = self.hold.bytes().len() as u32;
                self.fail(Fault::Cut { missing: left.map(|left| left.saturating_add(held)) });
            }
            Phase::Networks(_) => self.fail(Fault::Cut { missing: None }),
            _ => self.fail(Fault::Unanswered),
        }
    }

    fn find(&mut self) {
        self.owes_file = false;
        self.phase = Phase::Finding { is_answered: false };
        self.due = Some(Due::Ping);
    }

    /// The board is there and hears.
    fn found(&mut self) {
        self.is_behind = false;
        self.line.close();
        if self.kind == Kind::Presence {
            return self.finish(Done::Done);
        }
        self.due = Some(Due::Command);
        self.phase = match self.kind {
            Kind::Commands | Kind::Own => Phase::Raw { is_heard: false },
            _ => Phase::Waiting,
        };
    }

    fn line_over(&mut self) -> Option<What<'static>> {
        let is_returned = self.line.bytes().ends_with(b"\r");
        self.line.drop_last(usize::from(is_returned));
        self.line.close();
        match self.phase {
            Phase::Idle | Phase::Hushed if Fault::read(self.line.bytes()) == Some(Fault::UploadLate) => {
                self.owes_file = false;
                if self.phase == Phase::Hushed {
                    self.find();
                }
            }
            Phase::Hushed => {}
            Phase::Idle => return self.by_itself(),
            Phase::Finding { .. } => {
                // Something without an end can be before it on the same line.
                let is_answered = self.line.bytes().ends_with(PONG);
                self.phase = Phase::Finding { is_answered };
                if self.is_behind {
                    return None;
                }
                if !is_answered {
                    return self.by_itself();
                }
                self.found();
            }
            Phase::Waiting => return self.first_line(),
            Phase::Headers(answer) => return self.header(answer),
            Phase::Networks(_) => match self.line.bytes() {
                [] => {}
                line => match Fault::read(line) {
                    Some(fault) => self.fail(fault),
                    None if line == end_of(Verb::Get) => self.finish(Done::Done),
                    None => {}
                },
            },
            Phase::PublicAddress => match self.line.bytes() {
                [] => {}
                line => {
                    if let Some(fault) = Fault::read(line) {
                        self.fail(fault);
                        return None;
                    }
                    self.phase = Phase::Ending { done: Done::Done, is_blank: false };
                    return Some(What::Text);
                }
            },
            Phase::Ending { done, is_blank } => self.last_line(done, is_blank, is_returned),
            Phase::Uploading { .. } => {
                if let Some(fault) = Fault::read(self.line.bytes()) {
                    self.fail(fault);
                }
            }
            Phase::Open => match self.line.bytes() {
                [] => {}
                STOPPED => self.finish(Done::Done),
                _ => return Some(What::Message),
            },
            Phase::Closing => {
                let line = self.line.bytes();
                if line == STOPPED || Fault::read(line).is_some() {
                    self.finish(Done::Done);
                }
            }
            Phase::Body { .. } | Phase::Raw { .. } => {}
        }
        None
    }

    /// What the board says when it starts.
    fn by_itself(&self) -> Option<What<'static>> {
        let line = self.line.bytes();
        if line.starts_with(JOINED) {
            return Some(What::Joined);
        }
        Fault::read(line)
            .filter(|fault| matches!(fault, Fault::NotJoined | Fault::NoneKept | Fault::BoardStorage))
            .map(What::NotJoined)
    }

    fn first_line(&mut self) -> Option<What<'static>> {
        let line = self.line.bytes();
        if line.is_empty() {
            return None;
        }
        if let Some(fault) = Fault::read(line) {
            match self.kind {
                Kind::Request(verb) if fault == Fault::NotOnThisBoard && !self.is_whole => {
                    // The same with another word, which is one letter shorter.
                    self.is_whole = true;
                    let tag: &[u8] = if verb == Verb::Post { b"[POST/HTTP]" } else { b"[GET/HTTP]" };
                    self.command.begin_with(1, tag);
                    self.due = Some(Due::Command);
                }
                _ => self.fail(fault),
            }
            return None;
        }
        if self.kind != Kind::Text && line.starts_with(JOINED) {
            return Some(What::Joined);
        }
        match self.kind {
            Kind::Text => {
                self.finish(Done::Done);
                return Some(What::Text);
            }
            Kind::IsJoined if matches!(line, b"true" | b"false") => {
                let is_joined = line == b"true";
                self.finish(Done::Done);
                return Some(What::IsJoined(is_joined));
            }
            Kind::Restart if line.starts_with(b"Rebooting") => self.finish(Done::Done),
            Kind::Leave if line.starts_with(b"[DISCONNECTED]") => self.finish(Done::Done),
            Kind::Join if line.starts_with(b"[INFO] Already connected") => self.finish(Done::AlreadyJoined),
            Kind::Save if line == b"[SUCCESS] WiFi settings saved." => self.finish(Done::Kept),
            Kind::Join | Kind::Save | Kind::Light if line.starts_with(b"[SUCCESS]") => self.finish(Done::Done),
            Kind::Scan if line.starts_with(b"[GET/SUCCESS]") => self.phase = Phase::Networks(List::Before),
            Kind::PublicAddress if line.starts_with(b"[GET/SUCCESS]") => self.phase = Phase::PublicAddress,
            Kind::Socket if line == b"[SOCKET/CONNECTED]" => {
                self.command.wipe();
                self.phase = Phase::Open;
                return Some(What::Opened);
            }
            Kind::Upload(size) if line == b"[FILE/READY]" => {
                self.phase = if size == 0 { Phase::Waiting } else { Phase::Uploading { left: size } };
            }
            Kind::Request(_) | Kind::Upload(_) => return self.answer(),
            _ => {}
        }
        None
    }

    fn answer(&mut self) -> Option<What<'static>> {
        let line = self.line.bytes();
        if let Some(status) = line.strip_prefix(b"HTTP/") {
            let status = status.split(|byte| *byte == b' ').nth(1).and_then(number).unwrap_or(0);
            self.phase = Phase::Headers(Answer { status, length: None });
            return None;
        }
        let name = self.verb().name().as_bytes();
        let mut fields =
            line.strip_prefix(b"[").and_then(|line| line.strip_prefix(name)?.strip_prefix(b"/SUCCESS]"))?;
        let mut reader = Reader::<2, 16>::new(["Status-Code", "Content-Length"]);
        let (mut status, mut length) = (None, None);
        while let Some(found) = reader.next(&mut fields) {
            match (found.path, found.value) {
                (0, Value::Number(digits)) => status = number(digits.bytes),
                // -1 is that the server did not say it.
                (_, Value::Number(digits)) => length = number(digits.bytes),
                _ => {}
            }
        }
        let Some(status) = status else {
            self.fail_behind(Fault::Unknown);
            return None;
        };
        Some(self.answered(Answer { status, length }))
    }

    fn header(&mut self, mut answer: Answer) -> Option<What<'static>> {
        const LENGTH: &[u8] = b"content-length:";
        let line = self.line.bytes();
        if line.is_empty() {
            return Some(self.answered(answer));
        }
        if let Some((name, value)) = line.split_at_checked(LENGTH.len())
            && name.eq_ignore_ascii_case(LENGTH)
        {
            answer.length = number(value.trim_ascii());
        }
        self.phase = Phase::Headers(answer);
        None
    }

    fn answered(&mut self, answer: Answer) -> What<'static> {
        self.command.wipe();
        self.hold = Hold::new();
        self.phase = match answer.length {
            Some(0) => Phase::Ending { done: Done::Empty, is_blank: false },
            left => Phase::Body { left },
        };
        What::Answer(answer)
    }

    fn body<'b>(&mut self, left: Option<u32>, bytes: &mut &'b [u8]) -> Option<What<'b>> {
        let most = left.map_or(bytes.len(), |left| bytes.len().min(left as usize));
        let plain = self.hold.plain(&bytes[..most]);
        let (piece, rest) = bytes.split_at(plain.max(1));
        *bytes = rest;
        let left = left.map(|left| left - piece.len() as u32);
        self.phase = match left {
            Some(0) => Phase::Ending { done: Done::Whole, is_blank: false },
            left => Phase::Body { left },
        };
        if plain > 0 {
            self.hold.pass();
            return Some(What::Piece(piece));
        }
        let mark = self.verb().mark();
        let is_released = piece.iter().any(|byte| self.hold.push(*byte, mark));
        if left == Some(0) {
            self.hold.release();
            return Some(What::Held);
        }
        is_released.then_some(What::Held)
    }

    /// Nothing follows what is held back. True when that means that the body is over.
    fn body_over(&mut self, left: Option<u32>) -> bool {
        let Some(says) = self.hold.says(self.verb().mark()) else { return false };
        let held = self.hold.bytes();
        let missing = left.map(|left| left.saturating_add(held.len() as u32));
        match (says, missing) {
            (Says::Error, None) if is_nothing(held) => self.finish(Done::Empty),
            (Says::Error, _) if !is_nothing(held) => self.fail(Fault::read(held).unwrap_or(Fault::Unknown)),
            (_, Some(_)) => self.fail(Fault::Cut { missing }),
            (_, None) => self.finish(if self.hold.is_first() { Done::Empty } else { Done::Unmeasured }),
        }
        true
    }

    fn last_line(&mut self, done: Done, is_blank: bool, is_returned: bool) {
        let line = self.line.bytes();
        let is_measured = self.is_request() && done == Done::Whole;
        if line.is_empty() {
            // Without the other half of the end of a line, the first half was taken for the last byte of the body.
            if is_measured && !is_blank && !is_returned {
                self.fail(Fault::Damaged);
            } else {
                self.phase = Phase::Ending { done, is_blank: true };
            }
        } else if line == end_of(self.verb()) {
            if is_measured && !is_blank { self.fail(Fault::Damaged) } else { self.finish(done) }
        } else if done == Done::Empty && is_nothing(line) {
            self.finish(done);
        } else if self.is_request() {
            self.fail_behind(Fault::read(line).unwrap_or(Fault::Damaged));
        }
    }

    fn raw<'b>(&mut self, bytes: &mut &'b [u8]) -> Option<What<'b>> {
        self.phase = Phase::Raw { is_heard: true };
        let all = core::mem::take(bytes);
        if self.kind != Kind::Commands {
            return Some(What::Piece(all));
        }
        // All of them are in one line.
        if let Some(end) = all.iter().position(|byte| *byte == b'\n') {
            *bytes = &all[end + 1..];
            self.finish(Done::Done);
        }
        let piece = all.split(|byte| matches!(byte, b'\r' | b'\n')).next().unwrap_or_default();
        (!piece.is_empty()).then_some(What::Piece(piece))
    }

    /// Read: the board puts the names between quotes as they are, so one that has a quote is not JSON. What ends a name is
    /// what is between two of them.
    fn network(&mut self, list: List, byte: u8) -> Option<What<'static>> {
        match (list, byte) {
            (List::Before, b'\n') => return self.line_over(),
            (List::Before, _) => {
                self.line.push(&[byte]);
                if self.line.bytes().ends_with(b":[") {
                    self.line.close();
                    self.phase = Phase::Networks(List::Between);
                }
            }
            (List::Between, b'"') => {
                self.line.push(&[]);
                self.phase = Phase::Networks(List::Name);
            }
            (List::Between, b']') => self.phase = Phase::Ending { done: Done::Done, is_blank: false },
            (List::Between, b' ' | b',') => {}
            (List::Between, _) => self.fail_behind(Fault::Damaged),
            (List::Name, _) => {
                self.line.push(&[byte]);
                let is_last = self.line.bytes().ends_with(b"\"]}");
                if is_last || self.line.bytes().ends_with(b"\",\"") {
                    self.line.drop_last(3);
                    self.line.close();
                    if is_last {
                        self.phase = Phase::Ending { done: Done::Done, is_blank: false };
                    }
                    return Some(What::Network);
                }
                if self.line.is_cut() {
                    self.fail_behind(Fault::Damaged);
                }
            }
        }
        None
    }
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

/// The last line of an answer, without the empty one before it.
fn end_of(verb: Verb) -> &'static [u8] {
    verb.mark().trim_ascii()
}

/// None when it is no number from 0 on.
fn number<T: FromStr>(digits: &[u8]) -> Option<T> {
    str::from_utf8(digits).ok()?.parse().ok()
}
