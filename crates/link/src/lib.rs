// SPDX-License-Identifier: GPL-3.0-only

//! Who acts on a Flipper from outside, what they may do, and what they did.
//!
//! Bytes and the time go in, and bytes and [`Order`]s come out. It knows no hardware: whoever has the cable, the radio and
//! the card feeds a [`Link`], does what it asks for, and answers.
//!
//! ```text
//! Link::new(room, ..)
//! link.feed(session, bytes)  ->  link.next(now)  ->  do it  ->  link.say or link.reply  ->  link.take(session, ..)
//! ```

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_protocol::{
    Broken, Detail, Envelope, Frame, Full, Inbox, Kept,
    app::{AppState, AppStateResponse, DataExchangeRequest},
    gui::{InputKey, InputType, ScreenFrame, SendInputEventRequest},
    oxi::{
        ActorWay, Effect, EventHomeChangedList, EventsFollowResult, HeardMessage, HelloResult, HistoryReadResult,
        HistoryReadResultEntry, JobFound, JobState, Operation, PairResult, Problem, ProblemCode, ProblemRetry,
        RadioUsed, Reply, Request, SaidMessage,
    },
    pb::{CommandStatus, HeardMain, HeardMainContent, OXI, STORAGE_WRITE_REQUEST, SaidMainContent},
    read, system,
};

mod catalog;
mod history;
mod jobs;
mod news;
mod pairings;
mod room;
mod session;
mod stops;
mod words;

pub use catalog::{Area, Areas};
pub use history::Entry;
pub use jobs::End;
pub use oxiflipper_protocol::REFUSED_FOR;
pub use pairings::{MOST_PAIRINGS, Pairing, Program, Token, Who};
pub use room::Room;
pub use words::Words;

use catalog::Meaning;
use history::{History, PAGE};
use jobs::{Job, Jobs, MOST as MOST_JOBS};
use news::News;
use pairings::{Paired, Pairings};
use room::fill;
use session::{Session, Voice, Writing};
use stops::{Place, Stops};

/// It goes up when an operation is added.
const VERSION: u32 = 1;
/// With these arguments an app is led by the program that starts it, as every Flipper has it. With others it only runs.
const LED: &str = "RPC";
/// What an old program reads to know that this is a device that understands ours. On another firmware a message of ours
/// ends the session, so it has to look before it speaks.
const HERE_WE_ARE: system::DeviceInfoResponse<'static> =
    system::DeviceInfoResponse { key: "oxiflipper_protocol", value: "1" };

/// How long a person has to answer.
const ANSWER_WITHIN: u64 = 60_000;
/// How long the display says who acted, after something that is over at once.
const SEEN_FOR: u64 = 2_000;
/// A message is only acted on when its answer has this much room. It covers all that is answered here, except for a page
/// of the record, which waits for its own.
const ROOM_TO_ANSWER: usize = 400;

const WAYS: usize = 5;
/// How many bytes a picture for the display has: 128 by 64 dots, row by row, with the first dot in the lowest bit.
pub const PICTURE: usize = 1024;
const KEYS: [InputKey; 6] =
    [InputKey::Up, InputKey::Down, InputKey::Right, InputKey::Left, InputKey::Ok, InputKey::Back];

/// What the person set for a way to connect.
#[derive(Clone, Copy, Debug)]
pub struct Manners {
    /// A program that nobody paired has to be accepted before it does more than read what the device is. Upstream never
    /// asks. A phone that was bonded with the code on the display was accepted by that, so it is not asked for again.
    pub asks: bool,
    /// It goes on while the device is locked, and may begin there, as upstream lets the person choose. When they choose
    /// again, [`Link::lets_work_locked`] says so.
    pub works_locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionId {
    index: usize,
    /// Two sessions in the same place are not the same.
    opened: u32,
}

/// What an answer is for. It is good until the last answer, or until the program is gone or was stopped. An app that a
/// program leads keeps the one that started it, for [`Link::app_is`].
#[derive(Clone, Copy, Debug, Eq)]
pub struct Ticket {
    session: SessionId,
    command_id: u32,
    /// No two tickets have the same.
    serial: u32,
    /// Where it is in the record, or 0.
    entry: u32,
    voice: Voice,
    effect: Effect,
}

impl PartialEq for Ticket {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}

/// Something that a program asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked<'a> {
    /// In the words of every Flipper. Answer with [`Link::say`].
    Old(HeardMainContent<'a>),
    /// In ours. Answer with [`Link::reply`].
    Ours(Request<'a>),
}

/// The question that only the firmware can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    /// No two questions have the same.
    pub number: u32,
    /// With no name it is any program at the other end, such as an old one that never says what it is.
    pub who: Who,
    /// The program shows the same one.
    pub code: Option<u32>,
}

/// What the device has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order<'a> {
    /// Do it and answer. What it carries is only here until the link is touched again, so take what you need, or
    /// [`Link::keep`] it. One of ours that was kept is answered with [`Link::answer`].
    ///
    /// A file comes in parts. The same ticket comes back with each, and [`Link::go_on`] asks for the next one.
    /// Keys are pressed and let go in the order in which they come here, together with [`Order::Release`].
    Do { ticket: Ticket, who: Who, asked: Asked<'a>, has_more: bool },
    /// Start a job. Its program was answered already. Tell how it goes with [`Link::progress`] and [`Link::end`].
    Start { job: u32, who: Who, asked: Request<'a> },
    /// Stop a job as soon as it can be done cleanly, and then say so with [`Link::end`]. `code` is why, as its program is
    /// told too.
    Stop { job: u32, code: ProblemCode },
    /// Nobody waits for this any more: its program is gone, or the person stopped it. End it as soon as that leaves
    /// nothing half done, and close its file. It needs no answer.
    Abandon(Ticket),
    /// Ask the person, and tell the answer with [`Link::decide`].
    Ask(Question),
    /// Take the question away.
    AskNoMore,
    /// Let go of a key that a program held.
    Release(InputKey),
    /// Nobody leads the app any more, also one that is still starting. It stops what it does and closes, and says so with
    /// [`Link::app_is`].
    LeaveApp,
    /// Show a picture on the display that a program has. It has [`PICTURE`] bytes, and each row is whole before the next
    /// one, unlike in what [`Link::show_picture`] sends. While the device is locked its own screen stays in front.
    Draw(ScreenFrame<'a>),
    /// The display is the device's again.
    EndDisplay,
    /// The session is over, and everything that was said in it was taken.
    Close(SessionId),
}

/// What the person answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// With a new secret, out of the hardware's source of chance.
    Yes(Token),
    No,
}

/// Why an answer did not go out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSaid {
    /// There is no room. Send what waits, and say it again.
    Full,
    /// It is longer than any message, so it never goes out like this.
    TooLong,
    /// Nobody waits for it any more.
    Gone,
}

/// All the programs that are connected, at most `SESSIONS` at a time.
pub struct Link<'a, const SESSIONS: usize> {
    inboxes: [&'a mut Inbox; SESSIONS],
    /// The one whose message is in the hands of who asked for the last order.
    given: Option<(usize, Step)>,
    /// The same for an order that cannot be done yet: see [`Link::put_off`].
    is_put_off: Option<(usize, Step)>,
    /// Those whose message stays where it is until it is done, and whether more parts of it come.
    kept: [Option<(Ticket, bool)>; SESSIONS],
    state: State<'a, SESSIONS>,
}

struct State<'a, const SESSIONS: usize> {
    sessions: [&'a mut Session; SESSIONS],
    areas: Areas,
    pairings: Pairings<'a>,
    question: Option<Asking>,
    /// The question is gone, and the display does not know it yet.
    is_withdrawn: bool,
    /// The answer to a pairing, until there is room for it.
    decided: Option<(SessionId, u32, Result<Token, ProblemCode>)>,
    /// What the person said about the programs that cannot say who they are, for each way.
    strangers: [Option<bool>; WAYS],
    /// The person said no to a pairing, so that way does not ask again.
    refused: [bool; WAYS],
    /// Whom the person stopped.
    stops: Stops<'a>,
    jobs: Jobs<'a>,
    news: &'a mut News,
    history: History<'a>,
    boot: u32,
    is_locked: bool,
    /// What a program goes on having after its request was answered, until it gives it back or it is taken: the display,
    /// the keys that it holds and the app that it leads. [`State::take_back`] has to know each one.
    display: Option<Display>,
    keys: [Option<Hold>; KEYS.len()],
    app: Option<Hold>,
    /// What was taken, and the hardware does not know it yet.
    is_display_over: bool,
    is_released: [bool; KEYS.len()],
    is_app_over: bool,
    /// How many pictures there were.
    drawn: u32,
    /// The last one who did more than read, and when.
    acted: Option<(Actor, u64)>,
    serial: u32,
    /// Which session is heard first, so that none waits for another that never stops.
    turn: usize,
    now: u64,
}

struct Asking {
    session: SessionId,
    /// Of a pairing. Without it, it is about whoever is there.
    pairs: Option<u32>,
    question: Question,
    until: u64,
    is_shown: bool,
}

/// Who has something, and since which request.
#[derive(Clone, Copy)]
struct Hold {
    session: SessionId,
    since: u32,
    /// The request that gives it back. It is only given back once that was done.
    until: Option<u32>,
}

#[derive(Clone, Copy)]
struct Display {
    hold: Hold,
    wants_keys: bool,
    /// The keys that its program heard go down, and not come up.
    is_down: [bool; KEYS.len()],
}

/// A program as the person can stop it. It outlives the session.
#[derive(Clone, Copy)]
pub(crate) struct Actor {
    session: SessionId,
    paired: Option<Paired>,
    who: Who,
}

impl Actor {
    fn place(&self) -> Place {
        Place::of(self.who.way, self.paired)
    }
}

/// What comes of hearing a session.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the order in")]
enum Heard {
    /// There is nothing to hear, or it cannot be done yet.
    Waits,
    /// The message is done with.
    Done,
    /// Something had to end first. Hear the same message again.
    Again,
    Order(Step),
}

/// An [`Order`], without what is still in the inbox.
#[derive(Clone, Copy)]
enum Step {
    Do { ticket: Ticket, who: Who, has_more: bool },
    Start { job: u32, who: Who, index: usize },
    Draw { index: usize },
    Other(Order<'static>),
}

#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the order in")]
enum May {
    Go,
    /// Not before the person answered.
    Later(Heard),
    No(ProblemCode),
}

impl<'a, const SESSIONS: usize> Link<'a, SESSIONS> {
    /// With the areas that the device has, and the programs that were paired before. `boot` is another number each time
    /// that the device starts, out of the hardware's source of chance: the numbers of jobs, of events and of what was done
    /// start again then.
    ///
    /// What was in `room` before does not matter.
    pub fn new(
        room: &'a mut Room<SESSIONS>,
        areas: Areas,
        pairings: [Option<Pairing>; MOST_PAIRINGS],
        boot: u32,
    ) -> Self {
        Self {
            inboxes: fill(&mut room.inboxes, Inbox::new),
            given: None,
            is_put_off: None,
            kept: [None; SESSIONS],
            state: State {
                sessions: fill(&mut room.sessions, Session::new),
                areas,
                pairings: Pairings::new(room.pairings.write(pairings)),
                question: None,
                is_withdrawn: false,
                decided: None,
                strangers: [None; WAYS],
                refused: [false; WAYS],
                stops: Stops::new(&mut room.stops),
                jobs: Jobs::new(&mut room.jobs),
                news: room.news.write(News::new()),
                history: History::new(&mut room.history),
                boot,
                is_locked: false,
                display: None,
                keys: [None; KEYS.len()],
                app: None,
                is_display_over: false,
                is_released: [false; KEYS.len()],
                is_app_over: false,
                drawn: 0,
                acted: None,
                serial: 0,
                turn: 0,
                now: 0,
            },
        }
    }

    /// Someone connected. None when there is no room for one more. One that may not work on a locked device is told so, and
    /// goes on once that is open.
    ///
    /// What comes by [`ActorWay::App`] goes through the hands of an app, so nothing that the person said before counts
    /// there, also not that a program is paired. They are asked each time.
    pub fn open(&mut self, way: ActorWay, manners: Manners) -> Option<SessionId> {
        self.release();
        let index = self.state.sessions.iter().position(|session| session.is_free())?;
        if way == ActorWay::App {
            self.ask_again(way);
        }
        self.state.serial += 1;
        let opened = self.state.serial;
        self.is_put_off.take_if(|(other, _)| *other == index);
        self.kept[index] = None;
        self.inboxes[index].clear();
        *self.state.sessions[index] = Session::open(opened, way, manners);
        Some(SessionId { index, opened })
    }

    /// The cable is out, or the phone is gone.
    pub fn close(&mut self, session: SessionId) {
        if self.state.session(session).is_some() {
            self.state.end(session);
        }
    }

    /// Takes bytes that came, and says how many. The rest has to come again after [`Link::next`] has nothing more to do.
    pub fn feed(&mut self, session: SessionId, bytes: &[u8]) -> usize {
        self.release();
        match self.state.session(session) {
            Some(open) if !open.is_ending => self.inboxes[session.index].feed(bytes),
            // Nobody hears it any more, and it must not hold up who sends it.
            _ => bytes.len(),
        }
    }

    /// Gives the next bytes to send, and says how many.
    pub fn take(&mut self, session: SessionId, room: &mut [u8]) -> usize {
        self.state.session(session).map_or(0, |session| session.outbox.take(room))
    }

    /// The next thing to do. Call it until there is nothing, after anything that went in: bytes, an answer, room to send
    /// or the time of [`Link::wakes_at`]. `now` is in milliseconds, and only goes up.
    pub fn next(&mut self, now: u64) -> Option<Order<'_>> {
        self.release();
        self.state.now = now;
        let step = self.step()?;
        let index = match step {
            Step::Do { ticket, .. } => ticket.session.index,
            Step::Start { index, .. } | Step::Draw { index } => index,
            Step::Other(order) => return Some(order),
        };
        Some(self.give(index, step))
    }

    /// The order that [`Link::next`] just gave cannot be done yet, because the code for it comes from the card first. Its
    /// message stays here, and nothing more is heard of its program, until [`Link::again`] gives it once more. It is
    /// answered or ended like any other when that never happens.
    pub fn put_off(&mut self) {
        self.is_put_off = self.given.take();
    }

    /// The order that was put off, as it was. None when nobody waits for it any more.
    pub fn again(&mut self) -> Option<Order<'_>> {
        self.release();
        let (index, step) = self.is_put_off.take()?;
        Some(self.give(index, step))
    }

    fn give(&mut self, index: usize, step: Step) -> Order<'_> {
        self.given = Some((index, step));
        // It was read a moment ago, to know what to do with it.
        let asked = asked(&*self.inboxes[index]).unwrap_or(Asked::Ours(Request::Unknown));
        let ours = if let Asked::Ours(request) = asked { request } else { Request::Unknown };
        match step {
            Step::Do { ticket, who, has_more } => Order::Do { ticket, who, asked, has_more },
            Step::Start { job, who, .. } => Order::Start { job, who, asked: ours },
            Step::Draw { .. } => match asked {
                Asked::Old(HeardMainContent::GuiScreenFrame(picture)) => Order::Draw(picture),
                _ => Order::Draw(ScreenFrame::default()),
            },
            Step::Other(order) => order,
        }
    }

    /// Leaves the request of this [`Order::Do`] where it is, for whoever takes a while with it: a file that goes to the
    /// card comes from there, and nobody holds the link meanwhile. [`Link::kept`] reads it, until [`Link::let_go`] or until
    /// nobody waits for it any more. Nothing else of that program is heard before.
    pub fn keep(&mut self, ticket: Ticket, has_more: bool) {
        if let Some((index, _)) = self.given.take_if(|(index, _)| *index == ticket.session.index) {
            self.kept[index] = Some((ticket, has_more));
        }
    }

    /// What [`Link::keep`] kept of the program in this place, and whether another part of it comes.
    pub fn kept(&self, place: usize) -> Option<(Ticket, Asked<'_>, bool)> {
        let (ticket, has_more) = (*self.kept.get(place)?)?;
        let asked = asked(&*self.inboxes[place])?;
        self.waits_for(ticket).then_some((ticket, asked, has_more))
    }

    /// Answers a request of ours that was kept, with all that it carries at hand. `answer` hears who asked, and gives the
    /// answer once. It is not called before there is room for the longest one, so it does what was asked for only once.
    /// True when there was such a request, and then it is over.
    pub fn answer(&mut self, place: usize, answer: impl FnOnce(Who, &Request<'_>, &mut dyn FnMut(Reply<'_>))) -> bool {
        let Some((ticket, _)) = self.kept.get(place).copied().flatten() else { return false };
        if !self.waits_for(ticket) || !self.state.sessions[place].outbox.is_empty() {
            return false;
        }
        let Some(Asked::Ours(request)) = asked(&*self.inboxes[place]) else { return false };
        let who = self.state.who(place);
        let state = &mut self.state;
        let mut result = Err(NotSaid::TooLong);
        answer(who, &request, &mut |reply| result = state.reply(ticket, reply));
        if result == Err(NotSaid::TooLong) {
            // What does not fit in any message is a mistake of the device, and its program does not wait for it forever.
            let _ = self.state.reply(ticket, Reply::Problem(problem(ProblemCode::Failed)));
        }
        self.let_go(ticket);
        true
    }

    /// What was kept of this request was used, and the next one of that program can come once this one is answered.
    pub fn let_go(&mut self, ticket: Ticket) {
        let place = ticket.session.index;
        if self.kept[place].take_if(|(kept, _)| *kept == ticket).is_some() {
            self.inboxes[place].clear();
        }
    }

    /// Whether anybody still waits for the answer, or for the next part of the file.
    pub fn waits_for(&self, ticket: Ticket) -> bool {
        self.state.waits_for(ticket)
    }

    fn release(&mut self) {
        if let Some((index, _)) = self.given.take() {
            self.inboxes[index].clear();
        }
        self.drop_kept();
    }

    /// Lets go of the messages that were kept or put off and have their end.
    fn drop_kept(&mut self) {
        if let Some((index, _)) = self.is_put_off.take_if(|(_, step)| !self.state.is_wanted(step)) {
            self.inboxes[index].clear();
        }
        for place in 0..SESSIONS {
            if let Some((ticket, _)) = self.kept[place]
                && !self.waits_for(ticket)
            {
                self.let_go(ticket);
            }
        }
    }

    fn step(&mut self) -> Option<Step> {
        loop {
            if let Some(order) = self.state.urgent() {
                return Some(Step::Other(order));
            }
            self.drop_kept();
            let mut went_on = false;
            for offset in 0..SESSIONS {
                let index = (self.state.turn + offset) % SESSIONS;
                let stays = self.kept[index].is_some() || self.is_put_off.is_some_and(|(other, _)| other == index);
                let frame = if stays { Frame::Coming } else { self.inboxes[index].frame() };
                let heard = self.state.hear(index, frame).unwrap_or(Heard::Waits);
                match heard {
                    Heard::Waits => continue,
                    Heard::Done => self.inboxes[index].clear(),
                    Heard::Again => {}
                    Heard::Order(step) => {
                        self.state.turn = index + 1;
                        return Some(step);
                    }
                }
                self.state.turn = index + 1;
                went_on = true;
                break;
            }
            if !went_on {
                self.state.tell();
                return None;
            }
        }
    }

    /// When [`Link::next`] has something to do even if nothing goes in.
    pub fn wakes_at(&self) -> Option<u64> {
        let question = self.state.question.as_ref().map(|asking| asking.until);
        let seen = self.state.acted.map(|(_, at)| at + SEEN_FOR).filter(|until| *until > self.state.now);
        [question, self.state.jobs.ends_at(), seen].into_iter().flatten().min()
    }

    /// Answers an old message. With `has_more` there is another part of the answer to come.
    pub fn say(
        &mut self,
        ticket: Ticket,
        status: CommandStatus,
        content: SaidMainContent<'_>,
        has_more: bool,
    ) -> Result<(), NotSaid> {
        let session = self.state.session(ticket.session).ok_or(NotSaid::Gone)?;
        if session.runs != Some(ticket) {
            return Err(NotSaid::Gone);
        }
        session.say(ticket.command_id, status, has_more, content).map_err(|full| session.not_said(full))?;
        if has_more {
            return Ok(());
        }
        session.finish(ticket);
        let state = &mut self.state;
        if status == CommandStatus::Ok {
            for hold in &mut state.keys {
                hold.take_if(|hold| hold.until == Some(ticket.serial));
            }
        } else {
            state.history.went_wrong(ticket.entry, ProblemCode::Failed);
            // It did not get what it asked for.
            state.display.take_if(|display| display.hold.since == ticket.serial);
            state.app.take_if(|hold| hold.since == ticket.serial);
            // Another program may have pressed it before.
            for (hold, is_released) in state.keys.iter_mut().zip(&mut state.is_released) {
                *is_released |= hold.take_if(|hold| hold.since == ticket.serial).is_some();
            }
        }
        Ok(())
    }

    /// This part of a file is written, and the next one can come.
    pub fn go_on(&mut self, ticket: Ticket) {
        if let Some(session) = self.state.session(ticket.session)
            && matches!(session.writing, Some(Writing::Open { ticket: file, is_last: false }) if file == ticket)
        {
            session.runs.take_if(|runs| *runs == ticket);
        }
    }

    /// Answers a request of ours, in any order.
    pub fn reply(&mut self, ticket: Ticket, reply: Reply<'_>) -> Result<(), NotSaid> {
        self.state.reply(ticket, reply)
    }

    /// Answers with a reply that was written down first, because what was asked for lies in the memory of the link until
    /// it is answered: the bytes of a [`Reply`]. A problem goes through [`Link::reply`], or the record would not have it.
    pub fn reply_kept(&mut self, ticket: Ticket, reply: Kept<'_>) -> Result<(), NotSaid> {
        let session = self.state.session(ticket.session).ok_or(NotSaid::Gone)?;
        if !session.pending.contains(&Some(ticket)) {
            return Err(NotSaid::Gone);
        }
        session.reply_kept(ticket.command_id, reply).map_err(|full| session.not_said(full))?;
        session.finish(ticket);
        Ok(())
    }

    /// The app that a program leads is ready for it, or closed. `start` is what asked for it, and its program hears this
    /// though it did not ask. Gone when the app started and nobody leads it any more, and then it closes. An app that a
    /// program only runs, with other arguments than "RPC", has nobody to tell.
    pub fn app_is(&mut self, start: Ticket, app: AppState) -> Result<(), NotSaid> {
        if app == AppState::AppStarted && !self.is_led(start) {
            return Err(NotSaid::Gone);
        }
        self.say_unasked(start.session, SaidMainContent::AppStateResponse(AppStateResponse { state: app }))?;
        if app == AppState::AppClosed {
            self.state.app.take_if(|hold| hold.since == start.serial);
        }
        Ok(())
    }

    /// The app has something for the program that leads it. Up to 1,024 bytes fit in one message.
    pub fn app_says(&mut self, start: Ticket, data: &[u8]) -> Result<(), NotSaid> {
        if !self.is_led(start) {
            return Err(NotSaid::Gone);
        }
        self.say_unasked(start.session, SaidMainContent::AppDataExchangeRequest(DataExchangeRequest { data }))
    }

    /// The app does something for the program that leads it, and goes on with it after its answer: it holds a button, or
    /// is a card. It is a job of that program like any other, so it ends when the person stops the program, when the
    /// device locks and, if it sends, with the connection. Without a longest time it goes on until something ends it.
    ///
    /// [`ProblemCode::Busy`] is that another one is not over yet, and [`ProblemCode::Stopped`] that nobody leads the app
    /// any more.
    pub fn begin_for_app(
        &mut self,
        start: Ticket,
        operation: Operation,
        longest_ms: Option<u32>,
    ) -> Result<u32, ProblemCode> {
        if !self.is_led(start) {
            return Err(ProblemCode::Stopped);
        }
        let state = &mut self.state;
        if state.jobs.in_the_way(operation.effect(), false).is_some() {
            return Err(ProblemCode::Busy);
        }
        let by = state.actor(start.session.index);
        // What the program asked for is in the record already, in its own words.
        let (job, lost) = state.jobs.start(operation, by, 0, longest_ms, state.now);
        state.news.lose(lost);
        state.job_changed(job);
        Ok(job)
    }

    fn is_led(&self, start: Ticket) -> bool {
        self.state.app.is_some_and(|hold| hold.since == start.serial)
    }

    fn say_unasked(&mut self, session: SessionId, content: SaidMainContent<'_>) -> Result<(), NotSaid> {
        let session = self.state.session(session).ok_or(NotSaid::Gone)?;
        session.say(0, CommandStatus::Ok, false, content).map_err(|full| session.not_said(full))
    }

    /// The person started a job with the keys. This gives its number, which the programs see too, or the number of the job
    /// that is in the way. One that only listens or reads is in nobody's way here, and whoever does the work ends it when
    /// this one needs the same part of the device. `operation` says what it is, as in `infrared.learn`, and `effect` is
    /// the strongest thing it does.
    ///
    /// Tell how it goes with [`Link::progress`] and [`Link::end`], as with any other. A program can ask to stop it, which
    /// comes as an [`Order::Stop`], unless it is [`Effect::Critical`]. Back, the lock and a key that is let go are not of
    /// the link to know.
    pub fn begin(&mut self, operation: &str, effect: Effect) -> Result<u32, u32> {
        let state = &mut self.state;
        if let Some(job) = state.jobs.in_the_way(effect, true) {
            return Err(job.number);
        }
        let (job, lost) = state.jobs.start_for_person(operation, effect, state.now);
        state.news.lose(lost);
        state.job_changed(job);
        Ok(job)
    }

    /// How far a job is. A `total` of 0 says that nobody knows how much there is.
    pub fn progress(&mut self, job: u32, done: u32, total: u32) {
        if self.state.jobs.progress(job, done, total) {
            self.state.job_changed(job);
        }
    }

    /// So many bytes more are needed for what this job saves. It is said before its end, which is [`ProblemCode::Full`].
    pub fn lacks(&mut self, job: u32, bytes: u64) {
        self.state.jobs.lacks(job, u32::try_from(bytes.div_ceil(1000)).unwrap_or(u32::MAX));
    }

    /// More about why this job goes wrong than its code says. It is said before its end, which is [`End::Failed`].
    pub fn explain(&mut self, job: u32, detail: Detail<'_>) {
        self.state.jobs.explain(job, detail);
    }

    /// A job ended, with what it found until then.
    pub fn end(&mut self, job: u32, end: End, found: JobFound<'_>) {
        if self.state.jobs.end(job, end, found) {
            self.state.job_changed(job);
            if let Some(job) = self.state.jobs.get(job) {
                self.state.history.went_wrong(job.entry, job.code);
            }
        }
    }

    /// The person answered the [`Question`] with this number. It changes nothing when that was taken away by then.
    pub fn decide(&mut self, question: u32, decision: Decision) {
        let state = &mut self.state;
        let Some(asking) = state.question.take_if(|asking| asking.question.number == question) else { return };
        let way = asking.question.who.way as usize;
        let Some(command_id) = asking.pairs else {
            let is_yes = matches!(decision, Decision::Yes(_));
            state.strangers[way] = Some(is_yes);
            for index in 0..SESSIONS {
                let session = &state.sessions[index];
                let is_meant = session.way as usize == way && session.paired.is_none() && session.manners.asks;
                if is_meant && !is_yes {
                    state.revoke(index, ProblemCode::Refused);
                }
            }
            return;
        };
        let outcome = match decision {
            Decision::No => {
                state.refused[way] = true;
                Err(ProblemCode::Refused)
            }
            Decision::Yes(token) => {
                let program = asking.question.who.program;
                // A name is of one program, so the one that had it is not paired any more.
                state.forget(&program);
                let paired = state.pairings.add(Pairing { program, token });
                state.becomes(asking.session.index, paired);
                // They said yes after all that they stopped.
                state.stops.clear(state.place(asking.session.index));
                paired.map(|_| token).ok_or(ProblemCode::Full)
            }
        };
        state.decided = Some((asking.session, command_id, outcome));
    }

    /// The programs that are paired, to show them and to keep them.
    pub const fn pairings(&self) -> &[Option<Pairing>; MOST_PAIRINGS] {
        self.state.pairings.list()
    }

    /// Whether this one is paired and connected now.
    pub fn is_here(&self, program: &Program) -> bool {
        let is_it = |paired| self.state.pairings.get(paired).is_some_and(|pairing| pairing.program == *program);
        self.state.sessions.iter().any(|session| session.is_open && session.paired.is_some_and(is_it))
    }

    /// The person took a pairing back. What that program does stops now, and it sees nothing more.
    pub fn forget(&mut self, program: &Program) {
        self.state.forget(program);
    }

    /// The person plugged the cable in again, or opened the screen of the connection. What they said no to can ask once
    /// more, and what they said yes to for as long as the cable was in has to.
    pub fn ask_again(&mut self, way: ActorWay) {
        self.state.strangers[way as usize] = None;
        self.state.refused[way as usize] = false;
        for session in self.state.sessions.iter_mut().filter(|session| session.way == way) {
            session.is_unanswered = false;
        }
    }

    /// The person pressed Back while [`Link::acting`] said that someone acts. What that program does stops, what it has is
    /// taken back on every connection that it has, and for [`REFUSED_FOR`] it can do no more than read. It is told, and once
    /// more when it only comes back after that time.
    ///
    /// False when there was nothing to stop, and then Back is a key like any other. So it is for a program that was stopped
    /// already, whose time only starts again when it still ends its job or tried a moment ago: it must not keep the key
    /// from the person. And so it is for an old program that never said what it is, unless it has a job: an app that it leads
    /// has Back on its own screen. Only the display is taken from that one too, as nothing else on it would say how to
    /// get it back.
    pub fn stop(&mut self, now: u64) -> bool {
        let state = &mut self.state;
        state.now = now;
        if let Some((by, true)) = state.acting() {
            state.stop(&by);
            return true;
        }
        state.stop_again();
        false
    }

    /// Who acts now, or did so a moment ago. The display says it. Of several it is the one that [`Link::stop`] stops.
    pub fn acting(&self) -> Option<Who> {
        self.state.acting().map(|(by, _)| by.who)
    }

    /// What a program has that may not work while the device is locked is taken back, and until it is unlocked it hears of
    /// nothing that changes. A question goes away, as whoever has a locked device may not answer it.
    pub fn set_locked(&mut self, is_locked: bool) {
        let state = &mut self.state;
        if state.is_locked == is_locked {
            return;
        }
        state.is_locked = is_locked;
        state.news.lock(is_locked, state.now);
        for session in state.sessions.iter_mut().filter(|session| session.follows_lock) {
            session.is_owed_lock = true;
        }
        if !is_locked {
            return;
        }
        state.withdraw(ProblemCode::Locked);
        state.shut_out();
    }

    /// The person chose whether what connects this way goes on while the device is locked, and may begin there. It counts for
    /// those that are connected, too.
    pub fn lets_work_locked(&mut self, way: ActorWay, is_let: bool) {
        for session in self.state.sessions.iter_mut().filter(|session| session.way == way) {
            session.manners.works_locked = is_let;
        }
        if self.state.is_locked {
            self.state.shut_out();
        }
    }

    /// The screen says something else.
    pub fn screen_changed(&mut self, revision: u32) {
        self.state.news.screen(revision, self.state.now);
    }

    pub fn card_changed(&mut self, has_card: bool) {
        self.state.news.card(has_card, self.state.now);
    }

    /// The favorites, the menu or the arrows are other ones, whoever changed them.
    pub fn home_changed(&mut self, list: EventHomeChangedList, revision: u32) {
        let number = self.state.news.next();
        self.state.news.home.list(number, self.state.now, list, revision);
    }

    /// The dolphin has another level, or waits to go up to the next one.
    pub fn dolphin_changed(&mut self, level: u8, is_ready: bool) {
        let number = self.state.news.next();
        self.state.news.home.dolphin(number, self.state.now, level, is_ready);
    }

    /// A notice with a screen of this name waits for the person, or does not any more.
    pub fn notice_changed(&mut self, name: &str, is_there: bool) {
        let number = self.state.news.next();
        let lost = self.state.news.home.notice(number, self.state.now, name, is_there);
        self.state.news.lose(lost);
    }

    /// The battery has so much, in percent. Whoever has the gauge says it when the number is another one.
    pub fn battery_changed(&mut self, percent: u8, is_charging: bool) {
        let number = self.state.news.next();
        self.state.news.home.battery(number, self.state.now, percent, is_charging);
    }

    /// A setting has this value now, and stays there.
    pub fn setting_changed(&mut self, key: &str, value: &str) {
        self.state.news.setting(key, value, self.state.now);
    }

    /// An alarm rings, set to this hour and minute, or none does. Also when the list of them is another one.
    pub fn alarms_changed(&mut self, rings: Option<(u8, u8)>) {
        self.state.news.alarms(rings, self.state.now);
    }

    /// There is a new picture on the display, also one that says the same.
    pub fn drawn(&mut self) {
        self.state.drawn += 1;
    }

    /// Someone who mirrors the display is ready for a picture that it does not have. Answers go first, so a slow link gets
    /// fewer pictures, and not later answers.
    pub fn wants_picture(&self) -> bool {
        self.state.sessions.iter().any(|session| self.state.is_ready_for_picture(session))
    }

    pub fn show_picture(&mut self, picture: ScreenFrame<'_>) {
        for index in 0..SESSIONS {
            if self.state.is_ready_for_picture(self.state.sessions[index]) {
                let session = &mut self.state.sessions[index];
                // The outbox is empty, so it fits.
                let _ = session.say(0, CommandStatus::Ok, false, SaidMainContent::GuiScreenFrame(picture));
                session.mirrors = Some(self.state.drawn);
            }
        }
    }

    /// A key of the device, for the program that has the display and wants the keys. True when it was for that, and then it
    /// is not for the device. While the device is locked every key is the device's, or the passcode would go to the program:
    /// it only hears that a key came up that it saw go down. Back is never for it, as that takes the display from it with
    /// [`Link::stop`].
    pub fn key(&mut self, key: InputKey, r#type: InputType) -> Result<bool, NotSaid> {
        let Some(display) = self.state.display.filter(|display| display.wants_keys) else { return Ok(false) };
        let is_end = r#type == InputType::Release && display.is_down[key as usize];
        if key == InputKey::Back || self.state.is_locked && !is_end {
            return Ok(false);
        }
        let event = SendInputEventRequest { key, r#type };
        self.say_unasked(display.hold.session, SaidMainContent::GuiSendInputEventRequest(event))?;
        if let Some(display) = &mut self.state.display {
            display.is_down[key as usize] = r#type != InputType::Release;
        }
        Ok(true)
    }

    /// Whether a program is connected this way, for the marks of the status line.
    pub fn is_connected(&self, way: ActorWay) -> bool {
        self.state.sessions.iter().any(|session| session.is_open && !session.is_ending && session.way == way)
    }

    /// Whether the person let whoever is there act, as long as the cable is in. It is a program that cannot say who it is.
    pub fn is_allowed(&self, way: ActorWay) -> bool {
        self.state.strangers[way as usize] == Some(true)
    }

    /// The person takes that yes back. What those programs do ends now, and the next one has to ask.
    pub fn disallow(&mut self, way: ActorWay) {
        self.ask_again(way);
        for index in 0..SESSIONS {
            let session = &self.state.sessions[index];
            if session.is_open && session.way == way && session.paired.is_none() && session.manners.asks {
                self.state.revoke(index, ProblemCode::NotPaired);
            }
        }
    }

    /// How the program in this session calls itself, or how it did when the person let it in. None when it never said it.
    pub fn program(&self, session: SessionId) -> Option<Program> {
        let index = self.state.sessions.iter().position(|open| open.is(session))?;
        Some(self.state.who(index).program).filter(|program| !program.is_empty())
    }

    /// The way by which the program with this place in [`Link::pairings`] is connected, if it is.
    pub fn way_of(&self, pairing: usize) -> Option<ActorWay> {
        let is_it =
            |session: &Session| session.is_open && !session.is_ending && session.paired == Some(Paired(pairing));
        self.state.sessions.iter().find(|session| is_it(session)).map(|session| session.way)
    }

    /// Whether a job of the program with this name is not over yet.
    pub fn has_job(&self, program: &str) -> bool {
        self.state.jobs.running().filter_map(|job| job.by.as_ref()).any(|by| by.who.program.as_str() == program)
    }

    /// Whether what an [`Entry`] tells of still goes on.
    pub fn goes_on(&self, entry: &Entry) -> bool {
        self.state.jobs.running().any(|job| job.entry == entry.number)
    }

    /// Whether a program wants to hear when something changes, such as the screen.
    pub fn is_followed(&self) -> bool {
        self.state.sessions.iter().any(|session| session.is_open && session.follows.is_some())
    }

    /// Whether a program gets the pictures of the display as they come. The person has to see that.
    pub fn is_watched(&self) -> bool {
        let is_locked = self.state.is_locked;
        let watches = |session: &Session| session.mirrors.is_some() && !session.is_shut_out(is_locked);
        self.state.sessions.iter().any(|session| session.is_open && !session.is_ending && watches(session))
    }

    /// What was done from outside, or went wrong, after an [`Entry::change`], in the order in which that came. It is how
    /// the device keeps them on the card. One that comes again has the same number and takes the place of the one before.
    pub fn history(&self, after: u32) -> impl Iterator<Item = &Entry> {
        self.state.history.changed_after(after)
    }
}

impl<const SESSIONS: usize> State<'_, SESSIONS> {
    fn session(&mut self, id: SessionId) -> Option<&mut Session> {
        self.sessions.get_mut(id.index).map(|session| &mut **session).filter(|session| session.is(id))
    }

    fn reply(&mut self, ticket: Ticket, mut reply: Reply<'_>) -> Result<(), NotSaid> {
        let is_locked = self.is_locked;
        let job = self.jobs.first().map_or(0, |job| job.number);
        let session = self.session(ticket.session).ok_or(NotSaid::Gone)?;
        if let Reply::Status(status) = &mut reply {
            let is_shut_out = session.is_shut_out(is_locked);
            status.is_locked = is_locked;
            status.job = if is_shut_out { 0 } else { job };
            status.has_card &= !is_shut_out;
        }
        if !session.pending.contains(&Some(ticket)) {
            return Err(NotSaid::Gone);
        }
        session.reply(ticket.command_id, reply).map_err(|full| session.not_said(full))?;
        session.finish(ticket);
        if let Reply::Problem(problem) = reply {
            self.history.went_wrong(ticket.entry, problem.code);
        }
        Ok(())
    }

    fn id(&self, index: usize) -> SessionId {
        SessionId { index, opened: self.sessions[index].opened }
    }

    fn who(&self, index: usize) -> Who {
        let session = &self.sessions[index];
        // What the person accepted counts, and not what it says now.
        let accepted = session.paired.and_then(|paired| self.pairings.get(paired)).map(|pairing| pairing.program);
        Who { way: session.way, program: accepted.unwrap_or(session.program) }
    }

    fn waits_for(&self, ticket: Ticket) -> bool {
        let session = &self.sessions[ticket.session.index];
        session.is(ticket.session) && session.tickets().contains(&Some(ticket))
    }

    /// Whether somebody still waits for this.
    fn is_wanted(&self, step: &Step) -> bool {
        match step {
            Step::Do { ticket, .. } => self.waits_for(*ticket),
            Step::Start { job, .. } => self.jobs.get(*job).is_some_and(|job| job.state == JobState::Running),
            Step::Draw { .. } | Step::Other(_) => false,
        }
    }

    /// What the device has to do before anything else is heard.
    fn urgent(&mut self) -> Option<Order<'static>> {
        while let Some(job) = self.jobs.stop_when_too_long(self.now) {
            self.job_changed(job);
        }
        if let Some((job, code)) = self.jobs.next_to_tell() {
            return Some(Order::Stop { job, code });
        }
        if let Some(ticket) = self.sessions.iter_mut().find_map(|session| session.next_abandoned()) {
            return Some(Order::Abandon(ticket));
        }
        if let Some(key) = KEYS.into_iter().find(|key| core::mem::take(&mut self.is_released[*key as usize])) {
            return Some(Order::Release(key));
        }
        if core::mem::take(&mut self.is_app_over) {
            return Some(Order::LeaveApp);
        }
        if core::mem::take(&mut self.is_display_over) {
            return Some(Order::EndDisplay);
        }
        if self.question.as_ref().is_some_and(|asking| self.now >= asking.until) {
            self.withdraw(ProblemCode::NotAnswered);
        }
        if core::mem::take(&mut self.is_withdrawn) {
            return Some(Order::AskNoMore);
        }
        let asking = self.question.as_mut().filter(|asking| !asking.is_shown)?;
        asking.is_shown = true;
        Some(Order::Ask(asking.question))
    }

    /// Takes the question away before its answer. An old program did not hear anything yet: its message is still in the
    /// inbox.
    fn withdraw(&mut self, code: ProblemCode) {
        let Some(asking) = self.question.take() else { return };
        self.is_withdrawn |= asking.is_shown;
        if let Some(command_id) = asking.pairs {
            self.decided = Some((asking.session, command_id, Err(code)));
        } else if let Some(session) = self.session(asking.session) {
            session.is_unanswered = code == ProblemCode::NotAnswered;
        }
    }

    /// Hears what is in the inbox of a session. With [`Full`] it is heard again when there is room.
    fn hear(&mut self, index: usize, frame: Frame<'_>) -> Result<Heard, Full> {
        let (id, place) = (self.id(index), self.place(index));
        let session = &mut self.sessions[index];
        if !session.is_open {
            return Ok(Heard::Waits);
        }
        session.answer_abandoned(|code| self.stops.explain(code, place, self.now))?;
        if session.is_ending {
            if !session.outbox.is_empty() {
                return Ok(Heard::Waits);
            }
            self.end(id);
            return Ok(Heard::Order(Step::Other(Order::Close(id))));
        }
        if !session.outbox.has_room_for(ROOM_TO_ANSWER) {
            return Ok(Heard::Waits);
        }
        let message = match frame {
            Frame::Coming => return Ok(Heard::Waits),
            Frame::Broken => return self.give_up(index),
            Frame::TooLong(start) => return self.not_understood(index, Envelope::read(start), ProblemCode::Invalid),
            Frame::Whole(message) => message,
        };
        let mut main = HeardMain::default();
        match read(message, &mut main) {
            Ok(()) => {}
            Err(Broken::Wire) => return self.give_up(index),
            Err(Broken::Value) => {
                return self.not_understood(index, Envelope::read(message), ProblemCode::Invalid);
            }
        }
        session.speaks_ours |= matches!(main.content, HeardMainContent::Oxi(_));
        match main.content {
            HeardMainContent::Unknown => match Envelope::read(message) {
                // As upstream: a message with nothing in it means that both sides lost each other.
                Envelope { content: None, .. } => self.give_up(index),
                envelope => self.not_understood(index, envelope, ProblemCode::Unsupported),
            },
            HeardMainContent::Oxi(HeardMessage::Request(request)) => self.hear_ours(index, main.command_id, request),
            HeardMainContent::Oxi(HeardMessage::Unknown) => {
                self.not_understood(index, Envelope::read(message), ProblemCode::Unsupported)
            }
            _ => self.hear_old(index, &main),
        }
    }

    /// There is no way to know where the next message starts.
    fn give_up(&mut self, index: usize) -> Result<Heard, Full> {
        let session = &mut self.sessions[index];
        session.status(0, CommandStatus::ErrorDecode)?;
        session.is_ending = true;
        Ok(Heard::Done)
    }

    /// The message is lost, and the session is not.
    fn not_understood(&mut self, index: usize, envelope: Envelope, code: ProblemCode) -> Result<Heard, Full> {
        let session = &mut self.sessions[index];
        if envelope.content == Some(OXI) {
            session.refuse(envelope.command_id, Voice::Ours, problem(code))?;
            return Ok(Heard::Done);
        }
        // The old ones are answered in their order.
        if session.runs.is_some() {
            return Ok(Heard::Waits);
        }
        if envelope.content == Some(STORAGE_WRITE_REQUEST) {
            return self.refuse_part(index, envelope.command_id, envelope.has_next, code);
        }
        session.refuse(envelope.command_id, Voice::Old(Area::Link), problem(code))?;
        Ok(Heard::Done)
    }

    /// A file with a part that is lost is lost. It is closed, answered once, and what still comes of it is of no use.
    fn refuse_part(&mut self, index: usize, command_id: u32, has_next: bool, code: ProblemCode) -> Result<Heard, Full> {
        match self.sessions[index].writing {
            Some(Writing::Open { ticket, .. }) if ticket.command_id == command_id => self.abandon(index, ticket, code),
            Some(Writing::Over { command_id: over }) if over == command_id => {}
            _ => {
                self.interrupt_file(index)?;
                let why = self.why_not(index, code);
                self.sessions[index].refuse(command_id, Voice::Old(Area::Storage), why)?;
            }
        }
        self.sessions[index].writing = has_next.then_some(Writing::Over { command_id });
        Ok(Heard::Done)
    }

    /// Another file comes before this one was whole.
    fn interrupt_file(&mut self, index: usize) -> Result<(), Full> {
        let session = &mut self.sessions[index];
        if let Some(Writing::Open { ticket, .. }) = session.writing {
            session.status(ticket.command_id, CommandStatus::ErrorContinuousCommandInterrupted)?;
            session.abandon(ticket, None);
            self.history.went_wrong(ticket.entry, ProblemCode::Failed);
        }
        self.sessions[index].writing = None;
        Ok(())
    }

    /// Ends a request before its time, and its program hears why.
    fn abandon(&mut self, index: usize, ticket: Ticket, code: ProblemCode) {
        self.sessions[index].abandon(ticket, Some(code));
        self.history.went_wrong(ticket.entry, code);
    }

    /// Takes from a session all that it has, and ends what it asked for and does more than `spared`.
    fn take_back(&mut self, index: usize, spared: Option<Effect>, code: ProblemCode) {
        let id = self.id(index);
        let tickets = self.sessions[index].tickets().into_iter().flatten();
        for ticket in tickets.filter(|ticket| Some(ticket.effect) > spared) {
            self.abandon(index, ticket, code);
        }
        for (hold, is_released) in self.keys.iter_mut().zip(&mut self.is_released) {
            *is_released |= hold.take_if(|hold| hold.session == id).is_some();
        }
        self.is_display_over |= self.display.take_if(|display| display.hold.session == id).is_some();
        self.is_app_over |= self.app.take_if(|hold| hold.session == id).is_some();
    }

    /// Takes back what those have on the locked device that may not work there, and stops their jobs.
    fn shut_out(&mut self) {
        for index in 0..SESSIONS {
            if !self.sessions[index].manners.works_locked {
                self.take_back(index, Some(Effect::Open), ProblemCode::Locked);
            }
        }
        self.stop_jobs(ProblemCode::Locked, |state, job| {
            let works =
                |id: SessionId| state.sessions[id.index].is(id) && state.sessions[id.index].manners.works_locked;
            job.by.is_some_and(|by| !works(by.session))
        });
    }

    /// What the person said yes to does not count for a session any more. All that it was given for that ends, also what it
    /// sees.
    fn revoke(&mut self, index: usize, code: ProblemCode) {
        self.take_back(index, Some(Effect::Open), code);
        let id = self.id(index);
        self.stop_jobs(code, |_, job| job.is_by(id));
        let session = &mut self.sessions[index];
        (session.paired, session.mirrors, session.follows) = (None, None, None);
    }

    /// A session is of this program from now on, or of nobody. What it had as another one ends. What it began before it said
    /// who it is becomes that program's, and so does the Back that stopped it.
    fn becomes(&mut self, index: usize, paired: Option<Paired>) {
        let before = self.place(index);
        let session = &mut self.sessions[index];
        let was_paired = session.paired.is_some();
        let is_stopped = core::mem::take(&mut session.is_stopped);
        if session.paired.is_some_and(|before| paired != Some(before)) {
            self.revoke(index, ProblemCode::NotPaired);
        }
        self.sessions[index].paired = paired;
        let now = self.actor(index);
        for by in self.jobs.owners().chain(self.acted.as_mut().map(|(by, _)| by)) {
            if by.session == now.session && by.paired.is_none() {
                *by = now;
            }
        }
        if now.place() == before {
            self.sessions[index].is_stopped = is_stopped;
        } else if (was_paired || is_stopped) && self.stops.carry(now.session, before, now.place(), self.now) {
            self.sessions[index].is_stopped = paired.is_none();
            if !was_paired {
                self.stops.leave(now.session, before);
            }
        }
        if self.stops.is_stopped(now.place(), self.now) {
            self.end_all_of(now.place());
        }
    }

    /// A pairing is gone, and all that its program does and has.
    fn forget(&mut self, program: &Program) {
        let Some(paired) = self.pairings.remove(program) else { return };
        for index in 0..SESSIONS {
            if self.sessions[index].paired == Some(paired) {
                let before = self.place(index);
                self.revoke(index, ProblemCode::NotPaired);
                self.sessions[index].is_stopped = self.stops.carry(self.id(index), before, self.place(index), self.now);
            }
        }
        self.stop_jobs(ProblemCode::NotPaired, |_, job| job.by.is_some_and(|by| by.paired == Some(paired)));
        // The next program that is paired can get its place.
        self.stops.clear(Place::of(ActorWay::Usb, Some(paired)));
        self.jobs.forget(paired);
        self.acted.take_if(|(by, _)| by.paired == Some(paired));
    }

    /// Ends what a program does and has, as the person stopped it.
    fn end_all_of(&mut self, place: Place) {
        let code = ProblemCode::StoppedByPerson;
        self.stop_jobs(code, |_, job| job.by.is_some_and(|by| by.place() == place));
        for index in 0..SESSIONS {
            if self.sessions[index].is_open && self.place(index) == place {
                self.take_back(index, Some(Effect::Reads), code);
            }
        }
        if self.question.as_ref().is_some_and(|asking| self.place(asking.session.index) == place) {
            self.withdraw(code);
        }
    }

    fn place(&self, index: usize) -> Place {
        Place::of(self.sessions[index].way, self.sessions[index].paired)
    }

    /// What a program hears when it may not do something.
    fn why_not(&mut self, index: usize, code: ProblemCode) -> Problem<'static> {
        let place = self.place(index);
        if code == ProblemCode::StoppedByPerson {
            self.stops.refused(place, self.sessions[index].speaks_ours, self.now);
        }
        self.stops.explain(code, place, self.now)
    }

    fn may(&mut self, index: usize, meaning: &Meaning<'_>, voice: Voice) -> May {
        if !self.areas.has(meaning.area) {
            return May::No(ProblemCode::Unsupported);
        }
        if meaning.effect == Effect::Open {
            return May::Go;
        }
        let session = &self.sessions[index];
        if session.is_shut_out(self.is_locked) {
            return May::No(ProblemCode::Locked);
        }
        let is_stopped =
            meaning.effect > Effect::Reads && self.stops.refuses(self.place(index), session.speaks_ours, self.now);
        if session.paired.is_none() && session.manners.asks {
            match (voice, self.strangers[session.way as usize]) {
                (Voice::Ours, _) => return May::No(ProblemCode::NotPaired),
                (Voice::Old(_), Some(false)) => return May::No(ProblemCode::Refused),
                (Voice::Old(_), Some(true)) => {}
                // They are not asked about one that they stopped.
                (Voice::Old(_), None) if is_stopped => {}
                (Voice::Old(_), None) if session.is_unanswered => return May::No(ProblemCode::NotAnswered),
                (Voice::Old(_), None) if self.is_locked => return May::No(ProblemCode::Locked),
                (Voice::Old(_), None) => {
                    if self.question.is_some() {
                        return May::Later(Heard::Waits);
                    }
                    self.ask(index, None, self.who(index), None);
                    return May::Later(Heard::Again);
                }
            }
        }
        if is_stopped { May::No(ProblemCode::StoppedByPerson) } else { May::Go }
    }

    fn ask(&mut self, index: usize, pairs: Option<u32>, who: Who, code: Option<u32>) {
        self.serial += 1;
        let question = Question { number: self.serial, who, code };
        let until = self.now + ANSWER_WITHIN;
        self.question = Some(Asking { session: self.id(index), pairs, question, until, is_shown: false });
    }

    /// Keeps what is about to be done, if it does more than read, and gives its place in the record.
    fn write_down(&mut self, index: usize, meaning: &Meaning<'_>) -> u32 {
        if meaning.effect <= Effect::Listens {
            return 0;
        }
        let by = self.actor(index);
        self.acted = Some((by, self.now));
        self.history.add(self.now, by.who, meaning.name, meaning.target)
    }

    fn actor(&self, index: usize) -> Actor {
        Actor { session: self.id(index), paired: self.sessions[index].paired, who: self.who(index) }
    }

    fn ticket(&mut self, index: usize, command_id: u32, meaning: &Meaning<'_>, voice: Voice) -> Ticket {
        self.serial += 1;
        let entry = self.write_down(index, meaning);
        Ticket { session: self.id(index), command_id, serial: self.serial, entry, voice, effect: meaning.effect }
    }

    fn hear_old(&mut self, index: usize, main: &HeardMain<'_>) -> Result<Heard, Full> {
        let Some(meaning) = catalog::of_old(&main.content) else { return Ok(Heard::Done) };
        let id = self.id(index);
        let command_id = main.command_id;
        let voice = Voice::Old(meaning.area);
        let session = &mut self.sessions[index];
        if session.runs.is_some() {
            return Ok(Heard::Waits);
        }
        let is_write = matches!(main.content, HeardMainContent::StorageWriteRequest(_));
        let mut goes_on = None;
        match session.writing {
            Some(Writing::Open { ticket, .. }) if is_write && ticket.command_id == command_id => goes_on = Some(ticket),
            Some(Writing::Over { command_id: over }) if is_write && over == command_id => {
                session.writing.take_if(|_| !main.has_next);
                return Ok(Heard::Done);
            }
            Some(_) if matches!(meaning.area, Area::Storage | Area::Files | Area::Backup) => {
                self.interrupt_file(index)?;
                return Ok(Heard::Again);
            }
            _ => {}
        }
        if main.has_next && !is_write {
            session.refuse(command_id, voice, problem(ProblemCode::Invalid))?;
            return Ok(Heard::Done);
        }
        match self.may(index, &meaning, voice) {
            May::Go => {}
            May::Later(heard) => return Ok(heard),
            May::No(code) if is_write => return self.refuse_part(index, command_id, main.has_next, code),
            May::No(code) => {
                let why = self.why_not(index, code);
                self.sessions[index].refuse(command_id, voice, why)?;
                return Ok(Heard::Done);
            }
        }
        if self.answer_old(index, main)? {
            return Ok(Heard::Done);
        }
        if let HeardMainContent::GuiScreenFrame(picture) = main.content {
            // Without a display to draw on it is ignored, as upstream does. One of another size is too: no program waits
            // for the answer to a picture.
            let has_display = self.display.is_some_and(|display| display.hold.session == id);
            return Ok(if has_display && picture.data.len() == PICTURE {
                Heard::Order(Step::Draw { index })
            } else {
                Heard::Done
            });
        }

        let ticket = match goes_on {
            Some(ticket) => ticket,
            None => self.ticket(index, command_id, &meaning, voice),
        };
        let session = &mut self.sessions[index];
        session.runs = Some(ticket);
        let hold = Hold { session: id, since: ticket.serial, until: None };
        match &main.content {
            HeardMainContent::StorageWriteRequest(_) => {
                session.writing = Some(Writing::Open { ticket, is_last: !main.has_next });
            }
            HeardMainContent::GuiSendInputEventRequest(event) => {
                let place = &mut self.keys[event.key as usize];
                match (event.r#type, place) {
                    // Also when another program holds it. It goes up once for both.
                    (InputType::Press, place) => *place = Some(hold),
                    (InputType::Release, Some(held)) => held.until = Some(ticket.serial),
                    _ => {}
                }
            }
            HeardMainContent::AppStartRequest(asked) if asked.args == LED => self.app = self.app.or(Some(hold)),
            HeardMainContent::GuiStartVirtualDisplayRequest(asked) => {
                self.display = Some(Display { hold, wants_keys: asked.send_input, is_down: [false; _] });
            }
            _ => {}
        }
        Ok(Heard::Order(Step::Do { ticket, who: self.who(index), has_more: main.has_next }))
    }

    /// Answers what needs nothing of the device. True when that was all.
    fn answer_old(&mut self, index: usize, main: &HeardMain<'_>) -> Result<bool, Full> {
        let id = self.id(index);
        let command_id = main.command_id;
        let session = &mut self.sessions[index];
        match &main.content {
            HeardMainContent::SystemPingRequest(ping) => {
                let pong = SaidMainContent::SystemPingResponse(system::PingResponse { data: ping.data });
                session.say(command_id, CommandStatus::Ok, false, pong)?;
            }
            HeardMainContent::SystemProtobufVersionRequest => {
                let version = system::ProtobufVersionResponse { major: 0, minor: 25 };
                let version = SaidMainContent::SystemProtobufVersionResponse(version);
                session.say(command_id, CommandStatus::Ok, false, version)?;
            }
            HeardMainContent::StopSession => {
                session.status(command_id, CommandStatus::Ok)?;
                session.is_ending = true;
            }
            HeardMainContent::DesktopIsLockedRequest => {
                // Upstream says yes with a success, and no with an error.
                let status = if self.is_locked { CommandStatus::Ok } else { CommandStatus::Error };
                session.status(command_id, status)?;
            }
            // Only the person opens it.
            HeardMainContent::DesktopUnlockRequest => {
                let status = if self.is_locked { CommandStatus::ErrorBusy } else { CommandStatus::Ok };
                session.status(command_id, status)?;
            }
            HeardMainContent::DesktopStatusSubscribeRequest | HeardMainContent::DesktopStatusUnsubscribeRequest => {
                let wants = matches!(main.content, HeardMainContent::DesktopStatusSubscribeRequest);
                let status = if session.follows_lock == wants { CommandStatus::Error } else { CommandStatus::Ok };
                session.status(command_id, status)?;
                session.follows_lock = wants;
            }
            HeardMainContent::GuiStartScreenStreamRequest => match session.mirrors {
                Some(_) => session.status(command_id, CommandStatus::ErrorVirtualDisplayAlreadyStarted)?,
                None => {
                    session.status(command_id, CommandStatus::Ok)?;
                    // It has none, so the one that is there now goes out.
                    session.mirrors = Some(self.drawn.wrapping_sub(1));
                }
            },
            HeardMainContent::GuiStopScreenStreamRequest => {
                session.status(command_id, CommandStatus::Ok)?;
                session.mirrors = None;
            }
            HeardMainContent::GuiStartVirtualDisplayRequest(asked)
                if asked.first_frame.is_some_and(|picture| ![0, PICTURE].contains(&picture.data.len())) =>
            {
                session.status(command_id, CommandStatus::ErrorInvalidParameters)?;
            }
            HeardMainContent::GuiStartVirtualDisplayRequest(_) if self.display.is_some() => {
                session.status(command_id, CommandStatus::ErrorVirtualDisplayAlreadyStarted)?;
            }
            HeardMainContent::GuiStopVirtualDisplayRequest => {
                let is_its_own = self.display.is_some_and(|display| display.hold.session == id);
                if is_its_own {
                    session.status(command_id, CommandStatus::Ok)?;
                    self.display = None;
                    self.is_display_over = true;
                } else {
                    session.status(command_id, CommandStatus::ErrorVirtualDisplayNotStarted)?;
                }
            }
            HeardMainContent::AppExitRequest
            | HeardMainContent::AppLoadFileRequest(_)
            | HeardMainContent::AppButtonPressRequest(_)
            | HeardMainContent::AppButtonReleaseRequest
            | HeardMainContent::AppButtonPressReleaseRequest(_)
            | HeardMainContent::AppDataExchangeRequest(_)
                if self.app.is_none_or(|hold| hold.session != id) =>
            {
                session.status(command_id, CommandStatus::ErrorAppNotRunning)?;
            }
            HeardMainContent::GuiSendAsciiEventRequest(asked) if asked.value > 0xFF => {
                session.status(command_id, CommandStatus::ErrorInvalidParameters)?;
            }
            HeardMainContent::SystemDeviceInfoRequest => {
                let here = SaidMainContent::SystemDeviceInfoResponse(HERE_WE_ARE);
                session.say(command_id, CommandStatus::Ok, true, here)?;
                return Ok(false);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn refuse(&mut self, index: usize, command_id: u32, code: ProblemCode) -> Result<Heard, Full> {
        let why = self.why_not(index, code);
        self.sessions[index].refuse(command_id, Voice::Ours, why)?;
        Ok(Heard::Done)
    }

    /// Why a test that takes the cable or the Bluetooth radio may not begin: whoever asks is there and would not come back
    /// to it, or another program is.
    fn cuts_off(&self, index: usize, request: &Request<'_>) -> Option<ProblemCode> {
        // What sends ends with the connection of who asked for it, so nobody can wait for the rest of that.
        let (way, comes_back) = match request {
            // What a computer finds is another device meanwhile, so nobody can count on coming back.
            Request::UsbSet(_) | Request::CardFollow(_) => (ActorWay::Usb, false),
            Request::RadioListen(asked) if asked.radio == RadioUsed::Bluetooth => {
                (ActorWay::Bluetooth, asked.longest_ms > 0)
            }
            Request::RadioSend(asked) if asked.radio == RadioUsed::Bluetooth => (ActorWay::Bluetooth, false),
            _ => return None,
        };
        let is_there = |session: &Session| session.is_open && !session.is_ending && session.way == way;
        if is_there(self.sessions[index]) && !comes_back {
            return Some(ProblemCode::Invalid);
        }
        let mut others = self.sessions.iter().enumerate().filter(|(at, _)| *at != index);
        others.any(|(_, session)| is_there(session)).then_some(ProblemCode::Busy)
    }

    fn hear_ours(&mut self, index: usize, command_id: u32, request: Request<'_>) -> Result<Heard, Full> {
        let (Some(meaning), Some(operation)) = (catalog::of_ours(&request), request.operation()) else {
            return self.refuse(index, command_id, ProblemCode::Unsupported);
        };
        let may = match self.may(index, &meaning, Voice::Ours) {
            // Whoever may act may also end it, whatever the person said since.
            May::No(ProblemCode::StoppedByPerson) if matches!(request, Request::JobStop(_)) => May::Go,
            may => may,
        };
        match may {
            May::Go => {}
            May::Later(heard) => return Ok(heard),
            May::No(code) => return self.refuse(index, command_id, code),
        }
        // What the person has to say yes to waits for them, and so does the lock.
        if self.is_locked && (operation.needs_yes() || request == Request::LockOpen) {
            return self.refuse(index, command_id, ProblemCode::Locked);
        }
        if let Some(code) = self.cuts_off(index, &request) {
            return self.refuse(index, command_id, code);
        }
        // What the person has to say yes to waits for them, and so does the lock.
        if self.is_locked && (operation.needs_yes() || request == Request::LockOpen) {
            return self.refuse(index, command_id, ProblemCode::Locked);
        }
        if operation.longest_ms().is_some() {
            if let Some(job) = self.jobs.in_the_way(operation.effect(), false) {
                let in_the_way = Problem { job: job.number, ..problem(ProblemCode::Busy) };
                self.sessions[index].reply(command_id, Reply::Problem(in_the_way))?;
                return Ok(Heard::Done);
            }
            let entry = self.write_down(index, &meaning);
            let by = self.actor(index);
            let (job, lost) = self.jobs.start(operation, by, entry, operation.longest_ms(), self.now);
            self.news.lose(lost);
            self.job_changed(job);
            if let Some(started) = self.jobs.get(job) {
                self.sessions[index]
                    .reply(command_id, Reply::Job(started.as_message(by.place(), &self.stops, self.now)))?;
            }
            return Ok(Heard::Order(Step::Start { job, who: by.who, index }));
        }
        match request {
            Request::Hello(hello) => {
                let Some(program) = name(hello.program) else {
                    return self.refuse(index, command_id, ProblemCode::Invalid);
                };
                let is_direct = self.sessions[index].way != ActorWay::App;
                let paired = self.pairings.find(hello.token).filter(|_| is_direct);
                let is_paired = paired.is_some();
                let result = HelloResult { version: VERSION, is_paired, is_locked: self.is_locked, boot: self.boot };
                self.sessions[index].reply(command_id, Reply::Hello(result))?;
                self.sessions[index].program = program;
                self.becomes(index, paired);
            }
            Request::Pair(pair) => {
                let program = name(pair.program).filter(|_| pair.code <= 9999);
                let Some(program) = program else { return self.refuse(index, command_id, ProblemCode::Invalid) };
                let session = &mut self.sessions[index];
                if let Some(pairing) = session.paired.and_then(|paired| self.pairings.get(paired)) {
                    session.reply(command_id, Reply::Pair(PairResult { token: &pairing.token }))?;
                    return Ok(Heard::Done);
                }
                session.program = program;
                let way = session.way;
                if self.is_locked {
                    return self.refuse(index, command_id, ProblemCode::Locked);
                }
                if self.refused[way as usize] {
                    return self.refuse(index, command_id, ProblemCode::Refused);
                }
                if self.question.is_some() || self.decided.is_some() {
                    return self.refuse(index, command_id, ProblemCode::Busy);
                }
                if !self.pairings.has_room_for(&program) {
                    return self.refuse(index, command_id, ProblemCode::Full);
                }
                self.ask(index, Some(command_id), Who { way, program }, Some(pair.code));
            }
            Request::JobGet(asked) => {
                let Some(job) = self.jobs.get(asked.job) else {
                    return self.refuse(index, command_id, ProblemCode::NotFound);
                };
                self.sessions[index]
                    .reply(command_id, Reply::JobGet(job.as_message(self.place(index), &self.stops, self.now)))?;
            }
            Request::JobStop(asked) => {
                let Some(job) = self.jobs.get(asked.job) else {
                    return self.refuse(index, command_id, ProblemCode::NotFound);
                };
                if job.state == JobState::Running {
                    self.write_down(index, &meaning);
                    self.stop_jobs(ProblemCode::Stopped, |_, job| job.number == asked.job);
                }
                let place = self.place(index);
                let job = self.jobs.get(asked.job).map(|job| job.as_message(place, &self.stops, self.now));
                self.sessions[index].reply(command_id, Reply::JobStop(job.unwrap_or_default()))?;
            }
            Request::EventsFollow(asked) => {
                let newest = self.news.last();
                let session = &mut self.sessions[index];
                session.reply(command_id, Reply::EventsFollow(EventsFollowResult { newest }))?;
                // One that is not there yet is from before the device started again.
                session.follows = Some(if asked.after > newest { 0 } else { asked.after });
            }
            Request::EventsLeave => {
                let session = &mut self.sessions[index];
                session.reply(command_id, Reply::EventsLeave)?;
                session.follows = None;
            }
            Request::ConnectionLeave => {
                let paired = self.sessions[index].paired.and_then(|paired| self.pairings.get(paired));
                let Some(pairing) = paired else { return self.refuse(index, command_id, ProblemCode::NotPaired) };
                self.write_down(index, &meaning);
                // Before the pairing goes, as all that waits for an answer goes with it.
                self.sessions[index].reply(command_id, Reply::ConnectionLeave)?;
                self.forget(&pairing.program);
            }
            Request::HistoryRead(asked) => {
                let mut entries = [HistoryReadResultEntry::default(); PAGE];
                let mut older = self.history.before(asked.before);
                let mut count = 0;
                for (place, entry) in entries.iter_mut().zip(&mut older) {
                    *place = history::as_message(entry, self.now);
                    count += 1;
                }
                let page = HistoryReadResult { entries: &entries[..count], has_more: older.next().is_some() };
                self.sessions[index].reply(command_id, Reply::HistoryRead(page))?;
            }
            Request::Unknown
            | Request::Status
            | Request::ScreenLook(_)
            | Request::ScreenImage
            | Request::ScreenChoose(_)
            | Request::ScreenPress(_)
            | Request::ScreenType(_)
            | Request::TagRead(_)
            | Request::SignalSend(_)
            | Request::CardFormat(_)
            | Request::AppGet(_)
            | Request::AppInstall(_)
            | Request::AppDelete(_)
            | Request::ConnectionList(_)
            | Request::ConnectionForget(_)
            | Request::LoginRead
            | Request::LoginOpen
            | Request::SettingsList(_)
            | Request::SettingsGet(_)
            | Request::SettingsSet(_)
            | Request::AlarmList
            | Request::AlarmSave(_)
            | Request::AlarmDelete(_)
            | Request::AlarmAnswer(_)
            | Request::DeviceOff
            | Request::BatteryRead
            | Request::CardRead
            | Request::CardRelease
            | Request::CardUse
            | Request::CardMeasure
            | Request::DeviceReset
            | Request::DeviceWipe
            | Request::UpdateList(_)
            | Request::UpdateCheck(_)
            | Request::UpdateInstall(_)
            | Request::UpdateRepair(_)
            | Request::UpdateLast
            | Request::SettingsSave(_)
            | Request::SettingsRestore(_)
            | Request::DeviceRecovery(_)
            | Request::PartsList
            | Request::PartsRepair(_)
            | Request::FindRead
            | Request::FindStart
            | Request::FindStop
            | Request::FindSave(_)
            | Request::PinsLook
            | Request::PinsSet(_)
            | Request::PinsPower(_)
            | Request::PinsWatch(_)
            | Request::SerialOpen(_)
            | Request::ChipsFind
            | Request::ChipsRead(_)
            | Request::ChipsWrite(_)
            | Request::SfpRead
            | Request::DoorRead(_)
            | Request::ModulesLook
            | Request::SerialWrite(_)
            | Request::SerialRead(_)
            | Request::SerialPass(_)
            | Request::BadusbCheck(_)
            | Request::BadusbType(_)
            | Request::BadusbLayouts
            | Request::BadusbAssign(_)
            | Request::BadusbShuffle
            | Request::ScriptRun(_)
            | Request::ScriptTry(_)
            | Request::ScriptGoOn(_)
            | Request::ScriptEnd
            | Request::ScriptList(_)
            | Request::ScriptCheck(_)
            | Request::ScriptOutput
            | Request::RegistersRead(_)
            | Request::MemoryRead
            | Request::TasksRead(_)
            | Request::LogRead(_)
            | Request::LightSet(_)
            | Request::VibrationSet(_)
            | Request::SoundPlay(_)
            | Request::KeysFollow(_)
            | Request::DisplayTest(_)
            | Request::RadioListen(_)
            | Request::RadioSend(_)
            | Request::InfraredTest
            | Request::FieldSet(_)
            | Request::UsbLook
            | Request::UsbSet(_)
            | Request::CardFollow(_)
            | Request::FileFind(_)
            | Request::FileTree(_)
            | Request::FileCopy(_)
            | Request::FileMove(_)
            | Request::FileUnpack(_)
            | Request::FileDelete(_)
            | Request::TrashList(_)
            | Request::TrashRestore(_)
            | Request::TrashEmpty(_)
            | Request::FilePack(_)
            | Request::DiskLend(_)
            | Request::DiskMake(_)
            | Request::LookThemes(_)
            | Request::LookCheck(_)
            | Request::LookUse(_)
            | Request::FavoritesList(_)
            | Request::FavoritesAdd(_)
            | Request::FavoritesMove(_)
            | Request::FavoritesRemove(_)
            | Request::MenuList(_)
            | Request::MenuAdd(_)
            | Request::MenuMove(_)
            | Request::MenuRemove(_)
            | Request::MenuReset(_)
            | Request::ArrowsList
            | Request::ArrowsSet(_)
            | Request::ArrowsReset
            | Request::HomeOpen(_)
            | Request::AppList(_)
            | Request::AppFind(_)
            | Request::AppStart(_)
            | Request::AppStatus
            | Request::AppExit
            | Request::AppSignal(_)
            | Request::LockRead
            | Request::LockNow(_)
            | Request::LockOpen
            | Request::DolphinRead
            | Request::DolphinSet(_)
            | Request::DolphinGoUp
            | Request::NoticeList
            | Request::CrashList(_)
            | Request::CrashRead(_)
            | Request::CrashDelete(_)
            | Request::ComputerConnect(_)
            | Request::ComputerPress(_)
            | Request::ComputerType(_)
            | Request::ComputerPoint(_)
            | Request::ComputerClick(_)
            | Request::ComputerKeepAwake(_)
            | Request::MeetingPress(_)
            | Request::ComputerRead
            | Request::ComputerLeave
            | Request::TagFacts(_)
            | Request::TagSave(_)
            | Request::TagEdit(_)
            | Request::TagContents(_)
            | Request::TagUse(_)
            | Request::TagCopy(_)
            | Request::IbuttonKinds
            | Request::IbuttonSearch(_)
            | Request::RfidKinds(_)
            | Request::RfidUnlock(_)
            | Request::RfidRecord(_)
            | Request::RfidSend(_)
            | Request::RfidAnalyze(_)
            | Request::NfcUndo(_)
            | Request::NfcKinds
            | Request::NfcEdit(_)
            | Request::NfcLog
            | Request::NfcOpen(_)
            | Request::NfcListen(_)
            | Request::NfcScan(_)
            | Request::NfcSend(_)
            | Request::PageRead(_)
            | Request::PageWrite(_)
            | Request::SubghzListen(_)
            | Request::SubghzFacts(_)
            | Request::SubghzSave(_)
            | Request::SubghzEdit(_)
            | Request::SubghzRecord(_)
            | Request::SubghzDecode(_)
            | Request::SubghzFrequencies(_)
            | Request::InfraredFacts(_)
            | Request::InfraredSend(_)
            | Request::InfraredTry(_)
            | Request::InfraredListen(_)
            | Request::InfraredSave(_)
            | Request::InfraredEdit(_)
            | Request::InfraredLibraries(_)
            | Request::SubghzFind(_)
            | Request::SubghzRepeat(_)
            | Request::SubghzStatus
            | Request::SubghzKinds(_)
            | Request::SubghzCreate(_)
            | Request::SubghzSteps(_)
            | Request::SubghzRegion
            | Request::SubghzEncrypt(_)
            | Request::SubghzKeep(_)
            | Request::SubghzSend(_) => {
                let Some(place) = self.sessions[index].pending.iter().position(Option::is_none) else {
                    return self.refuse(index, command_id, ProblemCode::Busy);
                };
                let ticket = self.ticket(index, command_id, &meaning, Voice::Ours);
                self.sessions[index].pending[place] = Some(ticket);
                return Ok(Heard::Order(Step::Do { ticket, who: self.who(index), has_more: false }));
            }
        }
        Ok(Heard::Done)
    }

    /// Says what nobody asked for just now, when there is room after the answers.
    fn tell(&mut self) {
        if let Some((id, command_id, outcome)) = self.decided {
            let outcome = outcome.map_err(|code| self.stops.explain(code, self.place(id.index), self.now));
            let said = self.session(id).map_or(Ok(()), |session| match &outcome {
                Ok(token) => session.reply(command_id, Reply::Pair(PairResult { token })),
                Err(why) => session.refuse(command_id, Voice::Ours, *why),
            });
            if said.is_ok() {
                self.decided = None;
            }
        }
        for session in self.sessions.iter_mut().filter(|session| session.is_open && !session.is_ending) {
            if session.is_owed_lock {
                let status = oxiflipper_protocol::desktop::Status { locked: self.is_locked };
                let said = session.say(0, CommandStatus::Ok, false, SaidMainContent::DesktopStatus(status));
                session.is_owed_lock = said.is_err();
            }
            let until = if session.is_shut_out(self.is_locked) { self.news.locked_at() } else { u32::MAX };
            let place = Place::of(session.way, session.paired);
            let next = |last| self.news.after(last, &self.jobs, &self.stops, place, self.now);
            while let Some(event) = session.follows.and_then(next) {
                if event.number > until || !session.outbox.has_room_for(ROOM_TO_ANSWER) {
                    break;
                }
                let message = SaidMainContent::Oxi(SaidMessage::Event(event));
                if session.say(0, CommandStatus::Ok, false, message).is_err() {
                    break;
                }
                session.follows = Some(event.number);
            }
        }
    }

    fn is_ready_for_picture(&self, session: &Session) -> bool {
        let is_new = session.mirrors.is_some_and(|last| last != self.drawn);
        session.is_open
            && is_new
            && !session.is_ending
            && session.outbox.is_empty()
            && !session.is_shut_out(self.is_locked)
    }

    /// Who acts, and whether Back stops it. Before all others is the one that the person sees, as it has the display. Then
    /// comes one that Back can stop, so that a program that takes its time to end does not keep the person from the next.
    fn acting(&self) -> Option<(Actor, bool)> {
        if let Some(display) = &self.display {
            return Some((self.actor(display.hold.session.index), true));
        }
        let mut first = None;
        for place in 0..SESSIONS + 3 {
            let Some((by, is_over)) = self.acting_at(place) else { continue };
            // An old program does not say what it is. Back goes on being a key for it.
            if place == 0 || !is_over && !by.who.program.is_empty() {
                return Some((by, true));
            }
            first = first.or(Some((by, false)));
        }
        first
    }

    /// The owner of a job, then each session, the one that did something a moment ago, and last the owner of a job that is
    /// only getting to its end, with whether the person ended that already. Of those the one that they did not end comes
    /// first.
    fn acting_at(&self, place: usize) -> Option<(Actor, bool)> {
        match place {
            0 => {
                let mut begun = self.jobs.running().filter(|job| job.state == JobState::Running);
                begun.find_map(|job| job.by).map(|by| (by, false))
            }
            _ if place <= SESSIONS => self.is_at_work(place - 1).then(|| (self.actor(place - 1), false)),
            _ if place == SESSIONS + 1 => {
                let (by, at) = self.acted?;
                (self.now < at + SEEN_FOR).then_some((by, false))
            }
            _ => {
                let is_over = |job| self.is_ending_for_person(job) || job.code == ProblemCode::NotPaired;
                let ending = self.jobs.running().filter_map(|job| Some((job.by?, is_over(job))));
                ending.min_by_key(|(_, is_over)| *is_over)
            }
        }
    }

    /// It asked for something that is not over, or it has something that was not given back.
    fn is_at_work(&self, index: usize) -> bool {
        let id = self.id(index);
        let mut held =
            self.keys.iter().chain([&self.app]).flatten().chain(self.display.as_ref().map(|display| &display.hold));
        self.sessions[index].is_acting() || held.any(|hold| hold.session == id)
    }

    /// The person stopped it, in all of its sessions.
    fn stop(&mut self, by: &Actor) {
        let place = by.place();
        let event = self.news.next();
        self.stops.stop(place, by.session, event, self.now);
        if by.paired.is_none()
            && let Some(session) = self.session(by.session)
        {
            session.is_stopped = true;
        }
        self.acted.take_if(|(acted, _)| acted.place() == place);
        self.end_all_of(place);
    }

    /// The person presses Back once more on those that they stopped, and that do not rest.
    fn stop_again(&mut self) {
        for place in Place::all() {
            let mut ending = self.jobs.running().filter(|job| self.is_ending_for_person(job));
            let is_ending = ending.any(|job| job.by.is_some_and(|by| by.place() == place));
            if is_ending || self.stops.tried_lately(place, self.now) {
                let event = self.news.next();
                self.stops.stop_again(place, event, self.now);
            }
        }
    }

    /// The person stopped the owner of a job that gets to its end. That may have begun before, for another reason.
    fn is_ending_for_person(&self, job: &Job) -> bool {
        job.code == ProblemCode::StoppedByPerson || job.by.is_some_and(|by| self.stops.is_stopped(by.place(), self.now))
    }

    /// Tells each of these to stop.
    fn stop_jobs(&mut self, code: ProblemCode, is_it: impl Fn(&Self, &Job) -> bool) {
        let mut numbers = [0; MOST_JOBS];
        for (place, job) in numbers.iter_mut().zip(self.jobs.running().filter(|job| is_it(self, job))) {
            *place = job.number;
        }
        for number in numbers {
            if self.jobs.stop(number, code) {
                self.job_changed(number);
            }
        }
    }

    fn job_changed(&mut self, number: u32) {
        let event = self.news.next();
        if let Some(job) = self.jobs.get_mut(number) {
            (job.event, job.changed_at) = (event, self.now);
        }
    }

    /// A program is gone. What it held is let go, and what it sent stops.
    fn end(&mut self, id: SessionId) {
        if self.session(id).is_none() {
            return;
        }
        self.take_back(id.index, None, ProblemCode::LinkLost);
        self.sessions[id.index].close();
        if self.question.as_ref().is_some_and(|asking| asking.session == id) {
            self.withdraw(ProblemCode::LinkLost);
        }
        self.stop_jobs(ProblemCode::LinkLost, |_, job| job.sends_for(id));
    }
}

/// What is in there, once all of it came.
fn asked(inbox: &Inbox) -> Option<Asked<'_>> {
    let Frame::Whole(message) = inbox.frame() else { return None };
    let mut main = HeardMain::default();
    read(message, &mut main).ok()?;
    Some(match main.content {
        HeardMainContent::Oxi(HeardMessage::Request(request)) => Asked::Ours(request),
        content => Asked::Old(content),
    })
}

/// A name that can be shown in a question. One that is empty, or that has letters that look like others, cannot.
fn name(program: &str) -> Option<Program> {
    let is_plain =
        program.bytes().all(|letter| matches!(letter, b' '..=b'~')) && program.bytes().any(|letter| letter != b' ');
    is_plain.then(|| Program::end_of(program))
}

/// Why something was not done, with whether it is worth asking again.
pub const fn problem(code: ProblemCode) -> Problem<'static> {
    let retry = match code {
        ProblemCode::None
        | ProblemCode::Unsupported
        | ProblemCode::Refused
        | ProblemCode::Invalid
        | ProblemCode::Region => ProblemRetry::Never,
        ProblemCode::NotAnswered
        | ProblemCode::Busy
        | ProblemCode::Stopped
        | ProblemCode::TooLong
        | ProblemCode::LinkLost
        | ProblemCode::Failed
        | ProblemCode::OtherStopped
        | ProblemCode::OtherNotPaired => ProblemRetry::Later,
        ProblemCode::NotPaired
        | ProblemCode::StoppedByPerson
        | ProblemCode::Locked
        | ProblemCode::NotFound
        | ProblemCode::Exists
        | ProblemCode::TooManyOpen
        | ProblemCode::Changed
        | ProblemCode::NoCard
        | ProblemCode::CardUnreadable
        | ProblemCode::Full
        | ProblemCode::FolderFull
        | ProblemCode::Protected
        | ProblemCode::FileInUse
        | ProblemCode::CardLocked
        | ProblemCode::InTheWay
        | ProblemCode::Damaged
        | ProblemCode::Silent
        | ProblemCode::PartMissing => ProblemRetry::AfterChange,
    };
    Problem::new(code, retry)
}
