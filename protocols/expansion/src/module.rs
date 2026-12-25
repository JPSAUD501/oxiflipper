// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use crate::frame::{Control, Fault, Frame, Packet, Reader, Status};
use crate::steps::Steps;
use crate::talk::Talk;
use crate::{FIRST_SPEED, SILENCE};

/// Nothing may be said for this long after the speed changed, in milliseconds.
const SETTLES: u64 = 25;
/// After this much silence the module says that it is still there. The Video Game Module does it after 200 too.
const BEATS: u64 = 200;
/// A Flipper takes a quarter of a second to notice that something went wrong, and hears no call before.
const RESTS: u64 = SILENCE + 50;

/// The module's side: it calls until a Flipper answers, and keeps the connection. Whenever it is lost, it calls again.
///
/// The time and the bytes are as for [`Host`](crate::Host).
pub struct Module {
    speeds: &'static [u32],
    state: State,
    /// The one to speak at, and the one that the port was told last.
    speed: u32,
    port_speed: Option<u32>,
    /// The call did not go out yet.
    is_calling: bool,
    reader: Reader,
    talk: Talk,
    awaited: Option<Awaited>,
    /// When the last byte came, or when something went out that wants an answer.
    since: u64,
    steps: Steps<Step>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Until this time.
    Resting(u64),
    Calling,
    /// It asked for the speed in this place of the list.
    Asking(usize),
    /// Until this time.
    Settling(u64),
    Connected,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Awaited {
    Heartbeat,
    Answer(Control),
}

#[derive(Clone, Copy)]
enum Step {
    Heartbeat,
    Status(Status),
    Speed(u32),
    Control(Control),
    Connected,
    Answered(Control, Status),
    Lost(Lost),
}

/// What the program of the module has to do, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleOrder {
    /// The port goes on at this speed, once all that was sent is out.
    Speed(u32),
    /// Pull the line down for a moment: the byte `F0` does it.
    Call,
    Send(Packet),
    /// Now it can [`ask`](Module::ask).
    Connected,
    Answered(Control, Status),
    /// It starts over by itself.
    Lost(Lost),
}

/// Why the connection is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The Flipper does not answer. It may be off, or it does not look for modules.
    Silent,
    Line,
    Damaged(Fault),
    /// A good frame that has no place here.
    OutOfTurn,
    /// The Flipper takes none of the speeds, or not what the session said.
    Refused,
}

/// It waits for an answer, or this cannot be asked for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy;

impl Module {
    /// With the speeds that it can speak at, the best one first.
    pub const fn new(speeds: &'static [u32]) -> Self {
        Self {
            speeds,
            state: State::Calling,
            speed: FIRST_SPEED,
            port_speed: None,
            is_calling: true,
            reader: Reader::new(),
            talk: Talk::new(),
            awaited: None,
            since: 0,
            steps: Steps::new(),
        }
    }

    pub fn ask(&mut self, control: Control, now: u64) -> Result<(), Busy> {
        let is_its_turn = match control {
            Control::OpenSession | Control::PowerOn | Control::PowerOff => self.state == State::Connected,
            Control::CloseSession => self.state == State::Open,
        };
        if !is_its_turn || self.awaited.is_some() || !self.talk.is_confirmed() {
            return Err(Busy);
        }
        self.awaited = Some(Awaited::Answer(control));
        self.since = now;
        self.steps.push(Step::Control(control));
        Ok(())
    }

    /// As [`Host::feed`](crate::Host::feed).
    pub fn feed(&mut self, bytes: &[u8], now: u64) -> usize {
        for (place, &byte) in bytes.iter().enumerate() {
            if matches!(self.state, State::Resting(_)) {
                return bytes.len();
            }
            if !self.steps.is_empty() || self.is_calling || self.talk.is_full() || self.port_speed != Some(self.speed) {
                return place;
            }
            self.since = now;
            match self.reader.read(byte) {
                Ok(None) => {}
                Ok(Some(frame)) => self.hear(frame, now),
                Err(fault) => self.lose(Lost::Damaged(fault), now),
            }
        }
        bytes.len()
    }

    pub fn line_error(&mut self, now: u64) {
        if !matches!(self.state, State::Resting(_)) {
            self.lose(Lost::Line, now);
        }
    }

    /// The next thing to do. Call it until there is nothing, after anything that went in.
    pub fn next(&mut self, now: u64) -> Option<ModuleOrder> {
        if let Some(step) = self.steps.pop() {
            return Some(match step {
                Step::Heartbeat => ModuleOrder::Send(Frame::Heartbeat.packet()),
                Step::Status(status) => ModuleOrder::Send(Frame::Status(status).packet()),
                Step::Speed(speed) => ModuleOrder::Send(Frame::Speed(speed).packet()),
                Step::Control(control) => ModuleOrder::Send(Frame::Control(control).packet()),
                Step::Connected => ModuleOrder::Connected,
                Step::Answered(control, status) => ModuleOrder::Answered(control, status),
                Step::Lost(why) => ModuleOrder::Lost(why),
            });
        }
        if self.port_speed != Some(self.speed) {
            self.port_speed = Some(self.speed);
            return Some(ModuleOrder::Speed(self.speed));
        }
        if mem::take(&mut self.is_calling) {
            self.since = now;
            return Some(ModuleOrder::Call);
        }
        if self.state != State::Open || self.awaited.is_some() || self.talk.is_full() {
            return None;
        }
        let data = self.talk.next(now)?;
        self.since = now;
        Some(ModuleOrder::Send(Frame::Data(data).packet()))
    }

    /// What the Flipper said in the session, as [`Host::heard`](crate::Host::heard).
    pub fn heard(&self) -> &[u8] {
        self.talk.heard()
    }

    pub fn took(&mut self, length: usize, now: u64) {
        if self.talk.took(length) {
            self.since = now;
            self.steps.push(Step::Status(Status::Done));
        }
    }

    /// As [`Host::say`](crate::Host::say).
    pub fn say(&mut self, now: u64, fill: impl FnOnce(&mut [u8]) -> usize) {
        if self.state == State::Open {
            self.talk.say(now, fill);
        }
    }

    pub fn wakes_at(&self) -> Option<u64> {
        match self.state {
            State::Resting(until) | State::Settling(until) => Some(until),
            _ if self.talk.is_full() => None,
            _ => Some(self.since + self.patience()),
        }
    }

    pub fn tick(&mut self, now: u64) {
        if self.wakes_at().is_none_or(|until| now < until) {
            return;
        }
        match self.state {
            State::Resting(_) => {
                self.state = State::Calling;
                self.is_calling = true;
                self.since = now;
            }
            State::Settling(_) => {
                self.state = State::Connected;
                self.since = now;
                self.steps.push(Step::Connected);
            }
            State::Connected | State::Open if !self.waits() => {
                self.awaited = Some(Awaited::Heartbeat);
                self.since = now;
                self.steps.push(Step::Heartbeat);
            }
            _ => self.lose(Lost::Silent, now),
        }
    }

    fn waits(&self) -> bool {
        self.awaited.is_some() || !self.talk.is_confirmed()
    }

    fn patience(&self) -> u64 {
        match self.state {
            State::Connected | State::Open if !self.waits() => BEATS,
            _ => SILENCE,
        }
    }

    fn hear(&mut self, frame: Frame, now: u64) {
        match (self.state, frame) {
            (State::Calling, Frame::Heartbeat) => self.ask_for_speed(0, now),
            (State::Asking(place), Frame::Status(Status::WrongSpeed)) => self.ask_for_speed(place + 1, now),
            (State::Asking(place), Frame::Status(Status::Done)) => {
                self.speed = self.speeds[place];
                self.state = State::Settling(now + SETTLES);
            }
            (State::Connected | State::Open, Frame::Heartbeat) => {
                self.awaited.take_if(|awaited| *awaited == Awaited::Heartbeat);
            }
            (State::Connected | State::Open, Frame::Status(status @ (Status::Done | Status::Failed))) => {
                if let Some(Awaited::Answer(control)) = self.awaited {
                    self.awaited = None;
                    self.answered(control, status);
                } else if status == Status::Done {
                    self.talk.confirm();
                } else {
                    self.lose(Lost::Refused, now);
                }
            }
            (State::Open, Frame::Data(data)) => {
                if self.talk.hear(data) {
                    self.steps.push(Step::Status(Status::Done));
                }
            }
            _ => self.lose(Lost::OutOfTurn, now),
        }
    }

    fn ask_for_speed(&mut self, place: usize, now: u64) {
        match self.speeds.get(place) {
            Some(&speed) => {
                self.state = State::Asking(place);
                self.since = now;
                self.steps.push(Step::Speed(speed));
            }
            None => self.lose(Lost::Refused, now),
        }
    }

    fn answered(&mut self, control: Control, status: Status) {
        match (control, status) {
            (Control::OpenSession, Status::Done) => self.state = State::Open,
            (Control::CloseSession, Status::Done) => {
                self.state = State::Connected;
                self.talk.clear();
            }
            _ => {}
        }
        self.steps.push(Step::Answered(control, status));
    }

    fn lose(&mut self, why: Lost, now: u64) {
        self.steps.push(Step::Lost(why));
        self.state = State::Resting(now + RESTS);
        self.speed = FIRST_SPEED;
        self.is_calling = false;
        self.reader = Reader::new();
        self.talk.clear();
        self.awaited = None;
    }
}
