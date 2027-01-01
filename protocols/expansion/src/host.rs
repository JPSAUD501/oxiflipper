// SPDX-License-Identifier: GPL-3.0-only

use core::mem;
use core::ops::RangeInclusive;

use crate::frame::{Control, Fault, Frame, Packet, Reader, Status};
use crate::port::Port;
use crate::steps::Steps;
use crate::talk::{NoSession, Sessions, Talk};
use crate::{FIRST_SPEED, SILENCE};

/// What a module may ask for, in baud. A Flipper has said yes to these so far, so a module counts on it.
const SPEEDS: RangeInclusive<u32> = 9_600..=4_000_000;
/// A module calls with a whole byte at 9600 baud, which takes 1.04 ms, and only its first edge is the call. A port that
/// opened at once would take the next edge for the start of a byte. Of three milliseconds on the clock, two are whole.
/// Momentum is slower than that by nature.
const CALL: u64 = 3;
/// How long the 5 V stay on for a module that is gone. One that only lost a byte is back in half a second: it needs a
/// quarter to notice, and so do we. It still has them then, and does not ask again.
const POWER_LINGERS: u64 = 2_000;

/// The Flipper's side: it waits for a module, and serves the one that is there.
///
/// The time is in milliseconds, of a clock that never goes back. Bytes that waited in the port are not late, so give them
/// before [`tick`](Self::tick).
///
/// With a [`Talk`] a module can open sessions. That is more than half of what a host is, so who cannot answer in one has
/// [`NoSession`].
pub struct Host<S = Talk> {
    /// What the person chose. None is to look nowhere.
    listens: Option<Port>,
    /// Something else on the device has the port.
    is_lent: bool,
    /// What the driver was told last to do with the port.
    port: PortUse,
    state: State,
    speed: u32,
    /// The heartbeat that answers a call did not go out yet.
    is_called: bool,
    reader: Reader,
    talk: S,
    /// When the last byte came, or when it was the turn of the module again.
    since: u64,
    steps: Steps<Step>,
    power: Supply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Listening,
    /// A module calls. The port opens at this time.
    Called(u64),
    /// It was answered, and has to ask for a speed.
    Answered,
    Connected,
    /// The driver is opening a session.
    Opening,
    Open,
}

/// The 5 V of the header, as far as a module asked for them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Supply {
    NotAsked,
    Asked,
    /// Its module is gone, and they go back at this time if none came back.
    Lingers(u64),
}

/// An [`Order`] that waits for its turn.
#[derive(Clone, Copy)]
enum Step {
    Heartbeat,
    Status(Status),
    Power(Power),
    Connected,
    OpenSession,
    CloseSession,
    Gone(End),
}

/// What the driver has to do, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// From now on the port is for this, once all that was sent is out.
    Port(PortUse),
    Send(Packet),
    Power(Power),
    /// A module is there, and it agreed on a speed.
    Connected,
    /// Open a session for the module, and tell with [`Host::opened`].
    OpenSession,
    CloseSession,
    /// The module that was connected is not any more.
    Gone(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortUse {
    /// Nobody needs it here, so others can have it.
    Free,
    /// Hold the line that it hears on up, and call [`Host::called`] when a module pulls it down.
    Listen(Port),
    /// 8 bits, no parity, one stop bit. Each error of the line goes to [`Host::line_error`].
    Speak { port: Port, speed: u32 },
}

/// What a module wants of pin 1, which has 5 V or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    On,
    Off,
    /// The module that switched them on is gone and did not come back, so they are what they were before.
    AsBefore,
}

/// Why a module is not connected any more. A frame has no room to tell the module, which finds out because nobody answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It said nothing for a quarter of a second. Most of the time, someone pulled it out.
    Silent,
    /// The port heard noise, or half a byte, or was not read in time.
    Line,
    Damaged(Fault),
    /// A good frame that has no place here, such as data without a session.
    OutOfTurn,
    /// It says that something of ours went wrong.
    Refused,
    /// It did not confirm what the session said, and there is more to say.
    Unconfirmed,
    /// The session did not take what the module said, and there was no room for more.
    SessionStuck,
    /// The session is over on this side.
    SessionOver,
    /// The port was lent, or the person chose another one.
    PortTaken,
}

impl Host {
    pub const fn new(listens: Option<Port>) -> Self {
        Self::with(listens, Talk::new())
    }

    /// The session that [`Order::OpenSession`] asked for is open, or there is no place for it. Then the module is told, and
    /// can ask again.
    pub fn opened(&mut self, is_open: bool, now: u64) {
        if self.state != State::Opening {
            if is_open {
                // The module was gone by then.
                self.steps.push(Step::CloseSession);
            }
            return;
        }
        self.since = now;
        self.talk.clear();
        self.state = if is_open { State::Open } else { State::Connected };
        self.reply(if is_open { Status::Done } else { Status::Failed });
    }

    /// The session ended by itself.
    pub fn session_over(&mut self, now: u64) {
        if self.state == State::Open {
            self.state = State::Connected;
            self.end(End::SessionOver, now);
        }
    }

    /// What the module said in the session and nobody took yet. Offer it to the session before more bytes go in, and tell
    /// with [`took`](Self::took) how much of it was taken. The module is told to go on for as long as there is room for more,
    /// and it does not wait for longer than a quarter of a second.
    pub fn heard(&self) -> &[u8] {
        self.talk.heard()
    }

    pub fn took(&mut self, length: usize, now: u64) {
        if self.talk.took(length) {
            self.since = now;
            self.reply(Status::Done);
        }
    }

    /// Asks for what the session has to say, when there is room for it. `fill` puts it in the room and gives its length.
    pub fn say(&mut self, now: u64, fill: impl FnOnce(&mut [u8]) -> usize) {
        if self.state == State::Open {
            self.talk.say(now, fill);
        }
    }
}

impl Host<NoSession> {
    pub const fn without_sessions(listens: Option<Port>) -> Self {
        Self::with(listens, NoSession)
    }
}

impl<S: Sessions> Host<S> {
    const fn with(listens: Option<Port>, talk: S) -> Self {
        Self {
            listens,
            is_lent: false,
            port: PortUse::Free,
            state: State::Listening,
            speed: FIRST_SPEED,
            is_called: false,
            reader: Reader::new(),
            talk,
            since: 0,
            steps: Steps::new(),
            power: Supply::NotAsked,
        }
    }

    /// The person chose where to look for modules. One that is connected elsewhere is dropped.
    pub fn listen(&mut self, port: Option<Port>, now: u64) {
        if port != self.listens {
            self.end(End::PortTaken, now);
            self.listens = port;
        }
    }

    /// Something else needs the port, such as a GPS. A module that is there loses it, so look at
    /// [`is_connected`](Self::is_connected) first, or ask the person. It is free after [`Order::Port`] says so.
    pub fn lend(&mut self, now: u64) {
        self.end(End::PortTaken, now);
        self.is_lent = true;
    }

    pub fn take_back(&mut self) {
        self.is_lent = false;
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.state, State::Connected | State::Opening | State::Open)
    }

    /// The line went down while the port listened.
    pub fn called(&mut self, now: u64) {
        if self.state == State::Listening && matches!(self.port, PortUse::Listen(_)) && self.port == self.wanted() {
            self.state = State::Called(now + CALL);
        }
    }

    /// Takes bytes that came, and says how many. The rest has to come again after [`next`](Self::next) has nothing to do.
    pub fn feed(&mut self, bytes: &[u8], now: u64) -> usize {
        for (place, &byte) in bytes.iter().enumerate() {
            if matches!(self.state, State::Listening | State::Called(_)) {
                // Nobody spoke yet, so it is what is left of a module that is gone.
                return bytes.len();
            }
            if self.is_busy() {
                return place;
            }
            self.since = now;
            match self.reader.read(byte) {
                Ok(None) => {}
                Ok(Some(frame)) => self.hear(frame, now),
                Err(fault) => self.end(End::Damaged(fault), now),
            }
        }
        bytes.len()
    }

    /// The port heard something that is no byte, or lost one.
    pub fn line_error(&mut self, now: u64) {
        self.end(End::Line, now);
    }

    /// The next thing to do. Call it until there is nothing, after anything that went in.
    pub fn next(&mut self, now: u64) -> Option<Order> {
        if let Some(step) = self.steps.pop() {
            return Some(match step {
                Step::Heartbeat => Order::Send(Frame::Heartbeat.packet()),
                Step::Status(status) => Order::Send(Frame::Status(status).packet()),
                Step::Power(power) => Order::Power(power),
                Step::Connected => Order::Connected,
                Step::OpenSession => Order::OpenSession,
                Step::CloseSession => Order::CloseSession,
                Step::Gone(end) => Order::Gone(end),
            });
        }
        let wanted = self.wanted();
        if self.port != wanted {
            self.port = wanted;
            return Some(Order::Port(wanted));
        }
        if mem::take(&mut self.is_called) {
            return Some(Order::Send(Frame::Heartbeat.packet()));
        }
        if self.state != State::Open {
            return None;
        }
        self.talk.next(now).map(|data| Order::Send(Frame::Data(data).packet()))
    }

    /// When to call [`tick`](Self::tick), if nothing comes before.
    pub fn wakes_at(&self) -> Option<u64> {
        let state = match self.state {
            State::Listening => match self.power {
                Supply::Lingers(until) => Some(until),
                Supply::NotAsked | Supply::Asked => None,
            },
            State::Opening => None,
            State::Called(until) => Some(until),
            State::Answered | State::Connected | State::Open => Some(self.since + SILENCE),
        };
        [state, self.talk.gives_up_at()].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: u64) {
        match self.state {
            // Not while one calls: it may be the module that needs them.
            State::Listening if matches!(self.power, Supply::Lingers(until) if now >= until) => {
                self.power = Supply::NotAsked;
                self.steps.push(Step::Power(Power::AsBefore));
            }
            State::Called(until) if now >= until => {
                self.state = State::Answered;
                self.speed = FIRST_SPEED;
                self.is_called = true;
                self.since = now;
            }
            State::Answered | State::Connected | State::Open if now >= self.since + SILENCE => {
                let is_stuck = self.talk.is_owed();
                self.end(if is_stuck { End::SessionStuck } else { End::Silent }, now);
            }
            _ => {}
        }
        if self.talk.gives_up_at().is_some_and(|until| now >= until) {
            self.end(End::Unconfirmed, now);
        }
    }

    fn wanted(&self) -> PortUse {
        match self.listens {
            Some(port) if !self.is_lent => match self.state {
                State::Listening | State::Called(_) => PortUse::Listen(port),
                _ => PortUse::Speak { port, speed: self.speed },
            },
            _ => PortUse::Free,
        }
    }

    /// Something has to be done before the next byte means anything.
    fn is_busy(&self) -> bool {
        !self.steps.is_empty() || self.is_called || self.state == State::Opening || self.port != self.wanted()
    }

    fn reply(&mut self, status: Status) {
        self.steps.push(Step::Status(status));
    }

    fn hear(&mut self, frame: Frame, now: u64) {
        if S::ARE_POSSIBLE && self.state == State::Open {
            return self.hear_in_session(frame, now);
        }
        match (self.state, frame) {
            (State::Answered, Frame::Speed(speed)) => {
                // It leaves at the old speed: the port changes after it.
                if SPEEDS.contains(&speed) {
                    self.reply(Status::Done);
                    self.steps.push(Step::Connected);
                    self.speed = speed;
                    self.state = State::Connected;
                    if matches!(self.power, Supply::Lingers(_)) {
                        self.power = Supply::Asked;
                    }
                } else {
                    self.reply(Status::WrongSpeed);
                }
            }
            (State::Connected, Frame::Heartbeat) => self.steps.push(Step::Heartbeat),
            (State::Connected, Frame::Control(Control::OpenSession)) => {
                if S::ARE_POSSIBLE {
                    self.state = State::Opening;
                    self.steps.push(Step::OpenSession);
                } else {
                    self.reply(Status::Failed);
                }
            }
            (State::Connected, Frame::Control(Control::PowerOn)) => {
                self.power = Supply::Asked;
                self.steps.push(Step::Power(Power::On));
                self.reply(Status::Done);
            }
            (State::Connected, Frame::Control(Control::PowerOff)) => {
                self.power = Supply::NotAsked;
                self.steps.push(Step::Power(Power::Off));
                self.reply(Status::Done);
            }
            (State::Connected, Frame::Status(Status::Done)) if !self.talk.is_confirmed() => self.talk.confirm(),
            _ => self.end(End::OutOfTurn, now),
        }
    }

    fn hear_in_session(&mut self, frame: Frame, now: u64) {
        match frame {
            Frame::Heartbeat => self.steps.push(Step::Heartbeat),
            Frame::Control(Control::CloseSession) => {
                self.state = State::Connected;
                self.talk.close();
                self.steps.push(Step::CloseSession);
                self.reply(Status::Done);
            }
            Frame::Data(data) if !self.talk.is_owed() => {
                if self.talk.hear(&data) {
                    self.reply(Status::Done);
                }
            }
            Frame::Status(Status::Done) => self.talk.confirm(),
            Frame::Status(_) => self.end(End::Refused, now),
            Frame::Control(_) | Frame::Speed(_) | Frame::Data(_) => self.end(End::OutOfTurn, now),
        }
    }

    fn end(&mut self, why: End, now: u64) {
        if self.state == State::Open {
            self.steps.push(Step::CloseSession);
        }
        if self.is_connected() {
            self.steps.push(Step::Gone(why));
        }
        if self.power == Supply::Asked {
            self.power = Supply::Lingers(now + POWER_LINGERS);
        }
        self.state = State::Listening;
        self.is_called = false;
        self.reader = Reader::new();
        self.talk.clear();
    }
}
