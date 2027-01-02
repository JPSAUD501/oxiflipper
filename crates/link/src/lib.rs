// SPDX-License-Identifier: GPL-3.0-only

//! Who acts on a Flipper from outside, what they may do, and what they did.
//!
//! Bytes and the time go in, and bytes and what there is [`Todo`] come out. It knows no hardware: whoever has the cable,
//! the radio and the card feeds a [`Link`], does what it asks for, and answers.
//!
//! ```text
//! Link::new(room, ..)
//! link.feed(session, bytes)  ->  link.next(now)  ->  do it  ->  link.say or link.reply  ->  link.take(session, ..)
//! ```

#![no_std]
#![forbid(unsafe_code)]

use core::{
    iter,
    mem::{self, MaybeUninit},
};

use oxiflipper_protocol::{
    Detail, Frame, Full, Inbox, Kept, KeptDetail, Letter, Outbox, Write, Writer, Written,
    app::{AppState, AppStateResponse, DataExchangeRequest, StartRequest},
    desktop::Status,
    gui::{InputKey, InputType, ScreenFrame, SendAsciiEventRequest, SendInputEventRequest, StartVirtualDisplayRequest},
    oxi::{
        ActorWay, Effect, EventHomeChangedList, EventsFollowResult, Hello, HelloResult, JobFound, JobGet, JobState,
        Operation, Pair, PairResult, Problem, ProblemCode, ProblemRetry, RadioListen, RadioUsed, Reply, SaidMessage,
        StatusResult,
    },
    pb::{CommandStatus, OXI, SaidMain},
    system::{DeviceInfoResponse, PingRequest, PingResponse, ProtobufVersionResponse},
};

mod catalog;
mod heard;
mod record;
pub mod typed;
mod words;

pub use catalog::{Area, Areas, say};
pub use heard::Heard;
pub use oxiflipper_protocol::INSIDE;
pub use oxiflipper_protocol::REFUSED_FOR;
pub use record::{End, Entry};
pub use words::Words;

use heard::{Fault, Values};
use record::{Job, MOST_JOBS, Record, Thing, place_of, places, write_problem};

/// It goes up when an operation is added.
const VERSION: u32 = 1;
/// With these arguments an app is led by the program that starts it, as every Flipper has it. With others it only runs.
const LED: &str = "RPC";

/// How long a person has to answer.
const ANSWER_WITHIN: u64 = 60_000;
/// How long the display says who acted, after something that is over at once.
const SEEN_FOR: u64 = 2_000;
/// A message is only acted on when its answer has this much room. What can be longer waits for all of it.
const ROOM_TO_ANSWER: usize = 400;

const WAYS: usize = 5;
/// How many bytes a picture for the display has: 128 by 64 dots, row by row, with the first dot in the lowest bit.
pub const PICTURE: usize = 1024;
/// The keys, and what happens to one, by the numbers that a program gives them.
pub const KEYS: [InputKey; 6] =
    [InputKey::Up, InputKey::Down, InputKey::Right, InputKey::Left, InputKey::Ok, InputKey::Back];
pub const TOUCHES: [InputType; 5] =
    [InputType::Press, InputType::Release, InputType::Short, InputType::Long, InputType::Repeat];

/// How many programs can be paired. The person removes one to make room.
pub const MOST_PAIRINGS: usize = 8;

/// What a program calls itself. Nothing proves it.
pub type Program = Words<32>;

/// What only a paired program has. It is random, and comes from the hardware.
pub type Token = [u8; 16];

/// A program that the person accepted on the device. It goes in the internal memory, and never on the card: whoever reads
/// the token can do all that the person can.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pairing {
    pub program: Program,
    pub token: Token,
}

/// Who acts on the device from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Who {
    pub way: ActorWay,
    /// Empty for one that never said what it is.
    pub program: Program,
}

impl Who {
    pub const NOBODY: Self = Self { way: ActorWay::Usb, program: Program::EMPTY };
}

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

/// No two sessions have the same, also not one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionId(u32);

impl SessionId {
    const NONE: Self = Self(0);
}

/// What an answer is for. It is good until the last answer, or until the program is gone or was stopped. An app that a
/// program leads keeps the one that started it, for [`Link::app_is`].
#[derive(Clone, Copy, Debug, Eq)]
pub struct Ticket {
    /// No two tickets have the same.
    serial: u32,
    session: SessionId,
}

impl Ticket {
    /// Nobody waits for it.
    pub const NONE: Self = Self { serial: 0, session: SessionId::NONE };
}

impl PartialEq for Ticket {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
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

/// What the device has to do. What there is to know of it is in the link until the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Todo {
    Nothing,
    /// Do what [`Link::heard`] says, and answer [`Link::ticket`]. Its message stays until [`Link::let_go`], or until nobody
    /// waits for it any more, and nothing else of that program is heard before. So it can be done later too.
    ///
    /// A file comes in parts. The same ticket comes back with each, and [`Link::go_on`] asks for the next one.
    /// Keys are pressed and let go in the order in which they come here, together with [`Todo::Release`].
    Do,
    /// Start the job [`Link::number`]. Its program was answered already. Tell how it goes with [`Link::progress`] and
    /// [`Link::end`].
    Start,
    /// Stop a job as soon as it can be done cleanly, and then say so with [`Link::end`]. The code is why, as its program is
    /// told too.
    Stop(ProblemCode),
    /// Nobody waits for [`Link::ticket`] any more: its program is gone, or the person stopped it. End it as soon as that
    /// leaves nothing half done, and close its file. It needs no answer.
    Abandon,
    /// Ask the person the [`Link::question`], and tell the answer with [`Link::decide`].
    Ask,
    /// Take the question away.
    AskNoMore,
    /// Let go of a key that a program held.
    Release(InputKey),
    /// Nobody leads the app any more, also one that is still starting. It stops what it does and closes, and says so with
    /// [`Link::app_is`].
    LeaveApp,
    /// Show a picture on the display that a program has, which is field 1. It has [`PICTURE`] bytes, and each row is whole
    /// before the next one, unlike in what [`Link::show_picture`] sends. While the device is locked its own screen stays in
    /// front.
    Draw,
    /// The display is the device's again.
    EndDisplay,
    /// The [`Link::session`] is over, and everything that was said in it was taken.
    Close,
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

/// The memory of a [`Link`], which is too large for a stack. [`Link::new`] makes it in its place, so a new one costs neither
/// flash nor time, and the firmware may take any block of memory with the size and the alignment of this for one.
pub struct Room<const SESSIONS: usize> {
    inboxes: MaybeUninit<[Letterbox; SESSIONS]>,
    state: MaybeUninit<State<SESSIONS>>,
}

impl<const SESSIONS: usize> Room<SESSIONS> {
    pub const fn new() -> Self {
        Self { inboxes: MaybeUninit::uninit(), state: MaybeUninit::uninit() }
    }
}

impl<const SESSIONS: usize> Default for Room<SESSIONS> {
    fn default() -> Self {
        Self::new()
    }
}

/// All the programs that are connected, at most `SESSIONS` at a time.
pub struct Link<'a, const SESSIONS: usize> {
    inboxes: &'a mut [Letterbox; SESSIONS],
    state: &'a mut State<SESSIONS>,
}

/// A program as the person can stop it. It outlives the session.
#[derive(Clone, Copy)]
struct Actor {
    session: SessionId,
    /// Its place in the pairings, from 1 on, or 0.
    paired: u8,
    /// What the person accepted counts, and not what it says now.
    who: Who,
}

impl Actor {
    const NOBODY: Self = Self { session: SessionId::NONE, paired: 0, who: Who::NOBODY };

    fn place(&self) -> usize {
        place_of(self.who.way, self.paired)
    }
}

/// How far a request is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Free,
    /// Its answer is due.
    Waits,
    /// It ended before its time, and the hardware does not know it yet.
    Ended,
    /// The same, and its program has to hear it.
    Told,
}

#[derive(Clone, Copy)]
struct Task {
    serial: u32,
    command: u32,
    /// Where it is in the record, or 0.
    entry: u32,
    stage: Stage,
    voice: Voice,
    effect: Effect,
    /// What its program hears when it ended before its time. None when it knows.
    code: ProblemCode,
}

/// The places in [`Session::tasks`]: the file that is open, the old message that is being done, and then ours.
const FILE: usize = 0;
const OLD: usize = 1;
const FIRST_OF_OURS: usize = 2;
const MOST_TASKS: usize = 6;

/// How a request was said, and so how it is refused.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Voice {
    Old,
    /// The same, about files.
    OldFiles,
    Ours,
}

/// What of a session waits in its inbox until it was used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    Nothing,
    /// A request, until this ticket ended.
    Request(u32),
    /// What started a job, until that ends.
    Job(u32),
    Picture,
}

/// A program at the other end of a link, from the first byte to the last.
struct Session {
    /// With no session in it, the place is free once the hardware knows all that ended.
    by: Actor,
    /// What it says that it is.
    said: Program,
    manners: Manners,
    /// It said something of ours, so it knows our answers too.
    speaks_ours: bool,
    /// Back stopped it here before it showed who it is.
    is_stopped: bool,
    /// The person did not answer whether it may act.
    is_unanswered: bool,
    /// It gets what waits, and then it ends.
    is_ending: bool,
    /// A part of its file is being written.
    is_writing: bool,
    /// The part that came last says that there is no other.
    is_last: bool,
    /// A file that was answered before its last part. What still comes of it is of no use.
    over: Option<u32>,
    mirrors: bool,
    /// The last picture that it has.
    shown: u32,
    follows_lock: bool,
    /// The lock changed, and it was not told yet.
    is_owed_lock: bool,
    follows: bool,
    /// The last event that it has.
    event: u32,
    holds: Holds,
    tasks: [Task; MOST_TASKS],
    outbox: Outbox,
}

impl Session {
    const EMPTY: Self = Self {
        by: Actor::NOBODY,
        said: Program::EMPTY,
        manners: Manners { asks: false, works_locked: false },
        speaks_ours: false,
        is_stopped: false,
        is_unanswered: false,
        is_ending: false,
        is_writing: false,
        is_last: false,
        over: None,
        mirrors: false,
        shown: 0,
        follows_lock: false,
        is_owed_lock: false,
        follows: false,
        event: 0,
        holds: Holds::Nothing,
        tasks: [Task {
            serial: 0,
            command: 0,
            entry: 0,
            stage: Stage::Free,
            voice: Voice::Old,
            effect: Effect::Open,
            code: ProblemCode::None,
        }; MOST_TASKS],
        outbox: Outbox::new(),
    };

    fn is_open(&self) -> bool {
        self.by.session != SessionId::NONE
    }

    /// It is there, and goes on.
    fn is_here(&self) -> bool {
        self.is_open() && !self.is_ending
    }

    /// The person did not let it work while the device is locked.
    fn is_shut_out(&self, is_locked: bool) -> bool {
        is_locked && !self.manners.works_locked
    }

    fn has_file(&self) -> bool {
        self.tasks[FILE].stage == Stage::Waits
    }

    /// An old message is being done. The next one waits, as its program expects.
    fn is_busy(&self) -> bool {
        self.tasks[OLD].stage == Stage::Waits || self.is_writing
    }

    fn task(&self, serial: u32) -> Option<usize> {
        self.tasks.iter().position(|task| task.stage == Stage::Waits && task.serial == serial)
    }

    /// Nothing more comes of this one.
    fn finish(&mut self, at: usize) {
        self.tasks[at].stage = Stage::Free;
        if at == FILE {
            self.is_writing = false;
            self.over = (!self.is_last).then_some(self.tasks[at].command);
        }
    }

    /// An answer of the old protocol, as far as what it carries.
    fn letter(&mut self, command: u32, status: CommandStatus, has_next: bool) -> Letter<'_> {
        let mut letter = self.outbox.letter();
        letter.to.uint32(SaidMain::COMMAND_ID, command).uint32(SaidMain::COMMAND_STATUS, status as u32);
        letter.to.uint32(SaidMain::HAS_NEXT, u32::from(has_next));
        letter
    }

    /// An answer that carries nothing. There is room for it.
    fn status(&mut self, command: u32, status: CommandStatus) {
        let mut letter = self.letter(command, status, false);
        letter.open(SaidMain::EMPTY);
        let _ = letter.send();
    }

    /// An answer of ours, by the number of what was asked.
    fn answer(&mut self, command: u32, number: u32) -> Letter<'_> {
        let mut letter = self.letter(command, CommandStatus::Ok, false);
        letter.open(OXI);
        letter.open(SaidMessage::REPLY);
        letter.open(number);
        letter
    }

    /// The old protocol has few words for why not, so a program that knows ours gets those too.
    fn refuse(&mut self, command: u32, voice: Voice, problem: &Problem<'_>) {
        let status = match (voice, problem.code) {
            (Voice::Ours, _) => CommandStatus::Ok,
            (_, ProblemCode::Unsupported) => CommandStatus::ErrorNotImplemented,
            (_, ProblemCode::Invalid) => CommandStatus::ErrorInvalidParameters,
            (_, ProblemCode::Busy) => CommandStatus::ErrorBusy,
            // It knows nothing of a pairing, so it hears that it has no access to its files, or that the device has no time.
            (Voice::OldFiles, _) => CommandStatus::ErrorStorageDenied,
            (Voice::Old, _) => CommandStatus::ErrorBusy,
        };
        if voice != Voice::Ours && !self.speaks_ours {
            self.status(command, status);
            return;
        }
        let mut letter = self.letter(command, status, false);
        letter.open(OXI);
        letter.open(SaidMessage::REPLY);
        write_problem(&mut letter.to, Reply::PROBLEM, problem);
        let _ = letter.send();
    }

    /// Why something did not go out. What does not fit when nothing waits never will.
    fn sent(&self, sent: Result<(), Full>) -> Result<(), NotSaid> {
        sent.map_err(|_| if self.outbox.is_empty() { NotSaid::TooLong } else { NotSaid::Full })
    }
}

struct Asking {
    session: SessionId,
    /// Of a pairing. Without it, it is about whoever is there.
    pairs: Option<u32>,
    until: u64,
    is_shown: bool,
    /// There is none when its number is 0.
    question: Question,
}

/// The answer to a pairing, until there is room for it.
struct Decided {
    session: SessionId,
    command: u32,
    is_due: bool,
    code: ProblemCode,
    token: Token,
}

/// Who has something, and since which request, or 0. A program goes on having it after that was answered, until it gives it
/// back or it is taken. [`State::take_back`] has to know each one.
#[derive(Clone, Copy)]
struct Hold {
    session: SessionId,
    since: u32,
    /// The request that gives it back. It is only given back once that was done.
    until: u32,
}

impl Hold {
    const NONE: Self = Self { session: SessionId::NONE, since: 0, until: 0 };
}

struct State<const SESSIONS: usize> {
    record: Record,
    serial: u32,
    boot: u32,
    areas: Areas,
    /// What the last [`Todo`] is about.
    ticket: Ticket,
    number: u32,
    /// Which session is heard, and its command.
    at: usize,
    command: u32,
    /// Which session is heard next, so that none waits for another that never stops.
    turn: usize,
    is_locked: bool,
    /// The question is gone, and the display does not know it yet.
    is_withdrawn: bool,
    question: Asking,
    decided: Decided,
    /// What the person said about the programs that cannot say who they are, for each way.
    strangers: [Said; WAYS],
    /// The person said no to a pairing, so that way does not ask again.
    refused: [bool; WAYS],
    display: Hold,
    wants_keys: bool,
    /// The keys that the program with the display heard go down, and not come up.
    is_down: u8,
    keys: [Hold; KEYS.len()],
    app: Hold,
    /// What was taken, and the hardware does not know it yet.
    is_display_over: bool,
    is_released: u8,
    is_app_over: bool,
    /// How many pictures there were.
    drawn: u32,
    /// The last one who did more than read, and until when the display says so.
    acted: Actor,
    acted_until: u64,
    pairings: [Option<Pairing>; MOST_PAIRINGS],
    /// As [`Link::pairing_number`] says.
    pairing_numbers: [u32; MOST_PAIRINGS],
    last_pairing: u32,
    sessions: [Session; SESSIONS],
}

/// What comes of hearing a session.
enum Next {
    /// There is nothing to hear, or it cannot be done yet.
    Waits,
    /// The message is done with.
    Done,
    /// Something had to end first. Hear the same message again.
    Again,
    Go(Todo),
}

enum May {
    Go,
    /// Not before the person answered.
    Waits,
    Again,
    No(ProblemCode),
}

/// Which jobs have to stop.
#[derive(Clone, Copy)]
enum Which {
    Number(u32),
    Of(SessionId),
    /// Those that send for a program that has to be there. What reads may finish and waits for the program to come back,
    /// and what writes a tag must not leave half of it.
    SendsFor(SessionId),
    Paired(u8),
    Place(usize),
    /// Those whose session may not work while the device is locked.
    ShutOut,
}

/// The way back to who asked for something, with all that it asked at hand.
pub struct Answer<'l, const SESSIONS: usize> {
    state: &'l mut State<SESSIONS>,
    ticket: Ticket,
    /// The number of what was asked, which the answer has too.
    number: u32,
    result: Result<u32, NotSaid>,
}

impl<const SESSIONS: usize> Answer<'_, SESSIONS> {
    /// Answers with the message of what was asked for.
    pub fn give(&mut self, message: &dyn Write) {
        self.give_reply(&Numbered(self.number, message));
    }

    /// With a whole reply, as an area has it.
    pub fn give_reply(&mut self, reply: &dyn Write) {
        self.result = self.state.reply(self.ticket, reply);
    }

    /// What the device is. What the link knows better is filled in here.
    pub fn status(&mut self, status: StatusResult<'_>) {
        let status = self.state.status(self.ticket, status);
        self.give(&status);
    }

    pub fn problem(&mut self, problem: &Problem<'_>) {
        self.give_reply(&Numbered(100, problem));
        if let Ok(entry) = self.result {
            self.state.record.went_wrong(entry, problem.code);
        }
    }

    /// What does not fit in any message is a mistake of the device, and its program does not wait for it forever.
    pub fn end(mut self) {
        if self.result == Err(NotSaid::TooLong) {
            self.problem(&problem(ProblemCode::Failed));
        }
    }
}

/// A message as a field of another one.
pub(crate) struct Numbered<'a>(u32, &'a dyn Write);

impl Write for Numbered<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        to.message(self.0, self.1);
    }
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
        let inboxes =
            room.inboxes.write([const { Letterbox { values: Values::EMPTY, inbox: Inbox::new() } }; SESSIONS]);
        let state = room.state.write(State::EMPTY);
        (state.areas, state.pairings, state.boot) = (areas, pairings, boot);
        for place in (0..MOST_PAIRINGS).filter(|place| pairings[*place].is_some()) {
            state.number_pairing(place);
        }
        Self { inboxes, state }
    }

    /// Someone connected. None when there is no room for one more. One that may not work on a locked device is told so, and
    /// goes on once that is open.
    ///
    /// What comes by [`ActorWay::App`] goes through the hands of an app, so nothing that the person said before counts
    /// there, also not that a program is paired. They are asked each time.
    pub fn open(&mut self, way: ActorWay, manners: Manners) -> Option<SessionId> {
        let is_free =
            |session: &Session| !session.is_open() && session.tasks.iter().all(|task| task.stage == Stage::Free);
        let index = self.state.sessions.iter().position(is_free)?;
        if way == ActorWay::App {
            self.ask_again(way);
        }
        self.state.serial += 1;
        let id = SessionId(self.state.serial);
        self.inboxes[index].inbox.clear();
        let session = &mut self.state.sessions[index];
        *session = Session::EMPTY;
        (session.by.session, session.by.who.way, session.manners) = (id, way, manners);
        Some(id)
    }

    /// The cable is out, or the phone is gone.
    pub fn close(&mut self, session: SessionId) {
        if let Some(index) = self.state.find(session) {
            self.state.end(index);
        }
    }

    /// Takes bytes that came, and says how many. The rest has to come again after [`Link::next`] has nothing more to do.
    pub fn feed(&mut self, session: SessionId, bytes: &[u8]) -> usize {
        match self.state.find(session) {
            Some(index) if self.state.sessions[index].is_here() => self.inboxes[index].inbox.feed(bytes),
            // Nobody hears it any more, and it must not hold up who sends it.
            _ => bytes.len(),
        }
    }

    /// Gives the next bytes to send, and says how many.
    pub fn take(&mut self, session: SessionId, room: &mut [u8]) -> usize {
        self.state.find(session).map_or(0, |index| self.state.sessions[index].outbox.take(room))
    }

    /// The next thing to do. Call it until there is nothing, after anything that went in: bytes, an answer, room to send
    /// or the time of [`Link::wakes_at`]. `now` is in milliseconds, and only goes up.
    pub fn next(&mut self, now: u64) -> Todo {
        let Self { state, inboxes } = self;
        state.record.now = now;
        loop {
            let todo = state.urgent();
            if todo != Todo::Nothing {
                return todo;
            }
            for (index, Letterbox { inbox, .. }) in inboxes.iter_mut().enumerate() {
                if !state.still_holds(index) {
                    state.sessions[index].holds = Holds::Nothing;
                    inbox.clear();
                }
            }
            let mut waiting = 0;
            while waiting < SESSIONS {
                let index = state.turn % SESSIONS;
                state.turn = index + 1;
                state.at = index;
                match state.hear(&mut inboxes[index]) {
                    Next::Waits => {
                        waiting += 1;
                        continue;
                    }
                    Next::Done => inboxes[index].inbox.clear(),
                    Next::Again => {}
                    Next::Go(todo) => return todo,
                }
                break;
            }
            if waiting == SESSIONS {
                state.tell();
                return Todo::Nothing;
            }
        }
    }

    /// What the last [`Todo`] is about, where it has one of these.
    pub fn ticket(&self) -> Ticket {
        self.state.ticket
    }

    pub fn session(&self) -> SessionId {
        self.state.ticket.session
    }

    pub fn number(&self) -> u32 {
        self.state.number
    }

    pub fn question(&self) -> &Question {
        &self.state.question.question
    }

    /// Who asked for the last [`Todo::Do`], [`Todo::Start`] or [`Todo::Draw`].
    pub fn who(&self) -> &Who {
        &self.state.sessions[self.state.at].by.who
    }

    /// What they asked for.
    pub fn heard(&self) -> Heard<'_> {
        self.heard_at(self.state.at)
    }

    /// Whether another part of it comes.
    pub fn has_more(&self) -> bool {
        self.inboxes[self.state.at].values.has_next
    }

    fn heard_at(&self, place: usize) -> Heard<'_> {
        self.inboxes[place].heard()
    }

    /// What the program in this place asked for and was not [let go](Link::let_go), and whether another part of it comes.
    pub fn kept(&self, place: usize) -> Option<(Ticket, Heard<'_>, bool)> {
        let session = self.state.sessions.get(place)?;
        let Holds::Request(serial) = session.holds else { return None };
        session.task(serial)?;
        Some((
            Ticket { serial, session: session.by.session },
            self.heard_at(place),
            self.inboxes[place].values.has_next,
        ))
    }

    /// The same of one of ours, with the way to answer it. Only when there is room for the longest answer, so that who has
    /// it does what was asked for only once. [`Link::answered`] has to hear of it.
    pub fn asks(&mut self, place: usize) -> Option<(Heard<'_>, Answer<'_, SESSIONS>)> {
        let session = &self.state.sessions[place];
        let Holds::Request(serial) = session.holds else { return None };
        if session.task(serial)? < FIRST_OF_OURS || !session.outbox.is_empty() {
            return None;
        }
        let ticket = Ticket { serial, session: session.by.session };
        let heard = self.inboxes[place].heard();
        Some((heard, Answer { state: &mut *self.state, ticket, number: heard.values.number, result: Ok(0) }))
    }

    /// What [`Link::asks`] gave was answered.
    pub fn answered(&mut self, place: usize) {
        self.read(place);
    }

    /// What was kept of this request was used, and the next one of that program can come once this one is answered.
    pub fn let_go(&mut self, ticket: Ticket) {
        if let Some(index) = self.state.find(ticket.session)
            && self.state.sessions[index].holds == Holds::Request(ticket.serial)
        {
            self.read(index);
        }
    }

    /// The same for what the last [`Todo`] came with.
    pub fn done(&mut self) {
        self.read(self.state.at);
    }

    fn read(&mut self, index: usize) {
        self.state.sessions[index].holds = Holds::Nothing;
        self.inboxes[index].inbox.clear();
    }

    /// Whether anybody still waits for the answer, or for the next part of the file.
    pub fn waits_for(&self, ticket: Ticket) -> bool {
        self.state.find(ticket.session).is_some_and(|index| self.state.sessions[index].task(ticket.serial).is_some())
    }

    /// When [`Link::next`] has something to do even if nothing goes in.
    pub fn wakes_at(&self) -> Option<u64> {
        let state = &*self.state;
        let mut at = state.record.jobs_end_at();
        if state.question.question.number != 0 {
            at = at.min(state.question.until);
        }
        if state.acted_until > state.record.now {
            at = at.min(state.acted_until);
        }
        (at != u64::MAX).then_some(at)
    }

    /// Answers an old message, with what it carries by its number. With `has_more` there is another part of the answer to
    /// come.
    pub fn say(
        &mut self,
        ticket: Ticket,
        status: CommandStatus,
        number: u32,
        message: &dyn Write,
        has_more: bool,
    ) -> Result<(), NotSaid> {
        let state = &mut *self.state;
        let Some((index, at)) = state.running(ticket) else { return Err(NotSaid::Gone) };
        let session = &mut state.sessions[index];
        if at == FILE && !session.is_writing || at >= FIRST_OF_OURS {
            return Err(NotSaid::Gone);
        }
        let Task { command, entry, .. } = session.tasks[at];
        let mut letter = session.letter(command, status, has_more);
        letter.to.message(number, message);
        let sent = letter.send();
        session.sent(sent)?;
        if has_more {
            return Ok(());
        }
        session.finish(at);
        let (serial, is_done) = (ticket.serial, status == CommandStatus::Ok);
        for (key, hold) in state.keys.iter_mut().enumerate() {
            // Another program may have pressed it before.
            if !is_done && hold.since == serial {
                state.is_released |= 1 << key;
                *hold = Hold::NONE;
            }
            if is_done && hold.until == serial {
                *hold = Hold::NONE;
            }
        }
        if !is_done {
            // It did not get what it asked for.
            state.record.went_wrong(entry, ProblemCode::Failed);
            for hold in [&mut state.display, &mut state.app] {
                if hold.since == serial {
                    *hold = Hold::NONE;
                }
            }
        }
        Ok(())
    }

    /// The same with nothing in it.
    pub fn say_status(&mut self, ticket: Ticket, status: CommandStatus) -> Result<(), NotSaid> {
        self.say(ticket, status, 4, &Empty, false)
    }

    /// This part of a file is written, and the next one can come.
    pub fn go_on(&mut self, ticket: Ticket) {
        if let Some((index, FILE)) = self.state.running(ticket) {
            let session = &mut self.state.sessions[index];
            session.is_writing &= session.is_last;
        }
    }

    /// Answers a request of ours, in any order.
    pub fn reply(&mut self, ticket: Ticket, reply: &Written<Reply<'_>>) -> Result<(), NotSaid> {
        let entry = self.state.reply(ticket, reply)?;
        if let Reply::Problem(problem) = &reply.message {
            self.state.record.went_wrong(entry, problem.code);
        }
        Ok(())
    }

    /// Answers with a reply that was written down first, because what was asked for lies in the memory of the link until
    /// it is answered: the bytes of a [`Reply`]. A problem goes through [`Link::reply`], or the record would not have it.
    pub fn reply_kept(&mut self, ticket: Ticket, reply: Kept<'_>) -> Result<(), NotSaid> {
        self.state.reply(ticket, &reply).map(|_| ())
    }

    /// The app that a program leads is ready for it, or closed. `start` is what asked for it, and its program hears this
    /// though it did not ask. Gone when the app started and nobody leads it any more, and then it closes. An app that a
    /// program only runs, with other arguments than "RPC", has nobody to tell.
    pub fn app_is(&mut self, start: Ticket, app: AppState) -> Result<(), NotSaid> {
        let has_started = app == AppState::AppStarted;
        if has_started && !self.is_led(start) {
            return Err(NotSaid::Gone);
        }
        self.say_unasked(start.session, 58, &AppStateResponse { state: app })?;
        if !has_started && self.is_led(start) {
            self.state.app = Hold::NONE;
        }
        Ok(())
    }

    /// The app has something for the program that leads it. Up to 1,024 bytes fit in one message.
    pub fn app_says(&mut self, start: Ticket, data: &[u8]) -> Result<(), NotSaid> {
        if !self.is_led(start) {
            return Err(NotSaid::Gone);
        }
        self.say_unasked(start.session, say::APP_DATA, &DataExchangeRequest { data })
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
        let Some(index) = self.state.find(start.session).filter(|_| self.is_led(start)) else {
            return Err(ProblemCode::Stopped);
        };
        let State { record, sessions, .. } = &mut *self.state;
        let effect = operation.effect();
        if record.in_the_way(effect, false).is_some() {
            return Err(ProblemCode::Busy);
        }
        // What the program asked for is in the record already, in its own words.
        Ok(record.start_job(operation.name(), effect, &sessions[index].by, 0, longest_ms.unwrap_or(0)))
    }

    fn is_led(&self, start: Ticket) -> bool {
        self.state.app.since == start.serial
    }

    fn say_unasked(&mut self, session: SessionId, number: u32, message: &dyn Write) -> Result<(), NotSaid> {
        let index = self.state.find(session).ok_or(NotSaid::Gone)?;
        let session = &mut self.state.sessions[index];
        let mut letter = session.outbox.letter();
        letter.to.message(number, message);
        let sent = letter.send();
        session.sent(sent)
    }

    /// The person started a job with the keys. This gives its number, which the programs see too, or the number of the job
    /// that is in the way. One that only listens or reads is in nobody's way here, and whoever does the work ends it when
    /// this one needs the same part of the device. `operation` says what it is, as in `infrared.learn`, and `effect` is
    /// the strongest thing it does.
    ///
    /// Tell how it goes with [`Link::progress`] and [`Link::end`], as with any other. A program can ask to stop it, which
    /// comes as a [`Todo::Stop`], unless it is [`Effect::Critical`]. Back, the lock and a key that is let go are not of
    /// the link to know.
    pub fn begin(&mut self, operation: &str, effect: Effect) -> Result<u32, u32> {
        let record = &mut self.state.record;
        match record.in_the_way(effect, true) {
            Some(job) => Err(job.number),
            None => Ok(record.start_job(operation, effect, &Actor::NOBODY, 0, 0)),
        }
    }

    /// How far a job is. A `total` of 0 says that nobody knows how much there is.
    pub fn progress(&mut self, job: u32, done: u32, total: u32) {
        self.state.record.progress(job, done, total);
    }

    /// So many bytes more are needed for what this job saves. It is said before its end, which is [`ProblemCode::Full`].
    pub fn lacks(&mut self, job: u32, bytes: u64) {
        if let Some(job) = self.state.record.running(job) {
            job.missing_kb = u32::try_from(bytes.div_ceil(1000)).unwrap_or(u32::MAX);
        }
    }

    /// More about why this job goes wrong than its code says. It is said before its end, which is [`End::Failed`].
    pub fn explain(&mut self, job: u32, detail: Detail<'_>) {
        self.state.record.explain_job(job, detail);
    }

    /// A job ended, with what it found until then.
    pub fn end(&mut self, job: u32, end: End, found: &Written<JobFound<'_>>) {
        let record = &mut self.state.record;
        let Some(Job { state, code, detail, found: room, found_length, entry, .. }) = record.running(job) else {
            return;
        };
        (*state, *code) = match end {
            End::Done => (JobState::Done, ProblemCode::None),
            End::Stopped if *code == ProblemCode::None => (JobState::Stopped, ProblemCode::Stopped),
            End::Stopped => (JobState::Stopped, *code),
            End::Failed(code) => (JobState::Failed, code),
        };
        if *state != JobState::Failed {
            *detail = KeptDetail::NONE;
        }
        // What is longer than the definition allows is cut when it is written, so all of it fits.
        let mut writer = Writer::new(room);
        found.write(&mut writer);
        *found_length = writer.finish().unwrap_or(0);
        let (entry, code) = (*entry, *code);
        record.job_changed(job);
        record.went_wrong(entry, code);
    }

    /// The person answered the [`Question`] with this number. It changes nothing when that was taken away by then.
    pub fn decide(&mut self, question: u32, decision: Decision) {
        let state = &mut *self.state;
        let Asking { session, pairs, question: Question { number, who, .. }, .. } = state.question;
        if number != question || number == 0 {
            return;
        }
        state.question.question.number = 0;
        let way = who.way as usize;
        let Some(command) = pairs else {
            let is_yes = decision != Decision::No;
            state.strangers[way] = if is_yes { Said::Yes } else { Said::No };
            if !is_yes {
                state.revoke_strangers(who.way, ProblemCode::Refused);
            }
            return;
        };
        let (mut code, mut token) = (ProblemCode::Refused, Token::default());
        if let Decision::Yes(new) = decision {
            token = new;
            // A name is of one program, so the one that had it is not paired any more.
            state.forget(&who.program);
            let free = state.pairings.iter().position(Option::is_none);
            if let Some(index) = state.find(session) {
                code = ProblemCode::Full;
                if let Some(place) = free {
                    state.pairings[place] = Some(Pairing { program: who.program, token });
                    state.number_pairing(place);
                    code = ProblemCode::None;
                }
                state.becomes(index, free.map_or(0, |place| place as u8 + 1));
                // They said yes after all that they stopped.
                state.record.clear(state.sessions[index].by.place());
            }
        } else {
            state.refused[way] = true;
        }
        state.decided = Decided { session, command, is_due: true, code, token };
    }

    /// Whether the person let this program in for good.
    pub fn is_paired(&self, program: &Program) -> bool {
        self.state.pairings.iter().flatten().any(|pairing| pairing.program == *program)
    }

    /// The programs that are paired, to show them and to keep them.
    pub const fn pairings(&self) -> &[Option<Pairing>; MOST_PAIRINGS] {
        &self.state.pairings
    }

    /// The number of the pairing in this place, from 1 on. No two have the same while the device is on, also not one that
    /// has the name and the place of another one that is gone.
    pub fn pairing_number(&self, place: usize) -> Option<u32> {
        self.state.pairings.get(place)?.as_ref()?;
        self.state.pairing_numbers.get(place).copied()
    }

    /// Whether this one is paired and connected now.
    pub fn is_here(&self, program: &Program) -> bool {
        self.state.paired(program).is_some_and(|paired| {
            self.state.sessions.iter().any(|session| session.is_open() && session.by.paired == paired)
        })
    }

    /// The person took a pairing back. What that program does stops now, and it sees nothing more.
    pub fn forget(&mut self, program: &Program) {
        self.state.forget(program);
    }

    /// The person plugged the cable in again, or opened the screen of the connection. What they said no to can ask once
    /// more, and what they said yes to for as long as the cable was in has to.
    pub fn ask_again(&mut self, way: ActorWay) {
        self.state.strangers[way as usize] = Said::Nothing;
        self.state.refused[way as usize] = false;
        for session in &mut self.state.sessions {
            session.is_unanswered &= session.by.who.way != way;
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
        let state = &mut *self.state;
        state.record.now = now;
        if let Some((by, true)) = state.acting() {
            let by = *by;
            state.stop(&by);
            return true;
        }
        // Once more on those that they stopped, and that do not rest.
        for place in places() {
            let is_ending =
                |job: &Job| job.is_of_program() && job.by.place() == place && state.is_ending_for_person(job);
            if state.record.jobs.iter().any(is_ending) || state.record.tried_lately(place) {
                state.record.stop_again(place);
            }
        }
        false
    }

    /// Who acts now, or did so a moment ago. The display says it. Of several it is the one that [`Link::stop`] stops.
    pub fn acting(&self) -> Option<&Who> {
        self.state.acting().map(|(by, _)| &by.who)
    }

    /// What a program has that may not work while the device is locked is taken back, and until it is unlocked it hears of
    /// nothing that changes. A question goes away, as whoever has a locked device may not answer it.
    pub fn set_locked(&mut self, is_locked: bool) {
        let state = &mut *self.state;
        if state.is_locked == is_locked {
            return;
        }
        state.is_locked = is_locked;
        state.record.changed(Thing::Lock, [u32::from(is_locked), 0, 0]);
        for session in &mut state.sessions {
            session.is_owed_lock |= session.follows_lock;
        }
        if is_locked {
            state.withdraw(ProblemCode::Locked);
            state.shut_out();
        }
    }

    /// The person chose whether what connects this way goes on while the device is locked, and may begin there. It counts for
    /// those that are connected, too.
    pub fn lets_work_locked(&mut self, way: ActorWay, is_let: bool) {
        for session in self.state.sessions.iter_mut().filter(|session| session.by.who.way == way) {
            session.manners.works_locked = is_let;
        }
        if self.state.is_locked {
            self.state.shut_out();
        }
    }

    /// The screen says something else.
    pub fn screen_changed(&mut self, revision: u32) {
        self.state.record.changed(Thing::Screen, [revision, 0, 0]);
    }

    pub fn card_changed(&mut self, has_card: bool) {
        self.state.record.changed(Thing::Card, [u32::from(has_card), 0, 0]);
    }

    /// The favorites, the menu or the arrows are other ones, whoever changed them.
    pub fn home_changed(&mut self, list: EventHomeChangedList, revision: u32) {
        let thing = match list {
            EventHomeChangedList::Favorites => Thing::Favorites,
            EventHomeChangedList::Menu => Thing::Menu,
            EventHomeChangedList::Arrows => Thing::Arrows,
        };
        self.state.record.changed(thing, [list as u32, revision, 0]);
    }

    /// The dolphin has another level, or waits to go up to the next one.
    pub fn dolphin_changed(&mut self, level: u8, is_ready: bool) {
        self.state.record.changed(Thing::Dolphin, [level.into(), is_ready.into(), 0]);
    }

    /// A notice with a screen of this name waits for the person, or does not any more.
    pub fn notice_changed(&mut self, name: &str, is_there: bool) {
        self.state.record.notice_changed(name, is_there);
    }

    /// The battery has so much, in percent. Whoever has the gauge says it when the number is another one.
    pub fn battery_changed(&mut self, percent: u8, is_charging: bool) {
        self.state.record.changed(Thing::Battery, [percent.into(), is_charging.into(), 0]);
    }

    /// A setting has this value now, and stays there.
    pub fn setting_changed(&mut self, key: &str, value: &str) {
        self.state.record.setting_changed(key, value);
    }

    /// An alarm rings, set to this hour and minute, or none does. Also when the list of them is another one.
    pub fn alarms_changed(&mut self, rings: Option<(u8, u8)>) {
        let (hour, minute) = rings.unwrap_or_default();
        self.state.record.changed(Thing::Alarms, [rings.is_some().into(), hour.into(), minute.into()]);
    }

    /// There is a new picture on the display, also one that says the same.
    pub fn drawn(&mut self) {
        self.state.drawn += 1;
    }

    /// Someone who mirrors the display is ready for a picture that it does not have. Answers go first, so a slow link gets
    /// fewer pictures, and not later answers.
    pub fn wants_picture(&self) -> bool {
        (0..SESSIONS).any(|index| self.state.is_ready_for_picture(index))
    }

    pub fn show_picture(&mut self, picture: &ScreenFrame<'_>) {
        for index in 0..SESSIONS {
            if self.state.is_ready_for_picture(index) {
                let session = &mut self.state.sessions[index];
                session.shown = self.state.drawn;
                // Nothing else waits, so it fits.
                let _ = self.say_unasked(self.state.sessions[index].by.session, say::PICTURE, picture);
            }
        }
    }

    /// A key of the device, for the program that has the display and wants the keys. True when it was for that, and then it
    /// is not for the device. While the device is locked every key is the device's, or the passcode would go to the program:
    /// it only hears that a key came up that it saw go down. Back is never for it, as that takes the display from it with
    /// [`Link::stop`].
    pub fn key(&mut self, key: InputKey, r#type: InputType) -> Result<bool, NotSaid> {
        let state = &*self.state;
        let bit = 1 << key as u8;
        let is_up = r#type == InputType::Release;
        if state.display.since == 0
            || !state.wants_keys
            || key == InputKey::Back
            || state.is_locked && !(is_up && state.is_down & bit != 0)
        {
            return Ok(false);
        }
        self.say_unasked(state.display.session, say::KEY, &SendInputEventRequest { key, r#type })?;
        self.state.is_down = self.state.is_down & !bit | if is_up { 0 } else { bit };
        Ok(true)
    }

    /// Whether a program is connected this way, for the marks of the status line.
    pub fn is_connected(&self, way: ActorWay) -> bool {
        self.state.sessions.iter().any(|session| session.is_here() && session.by.who.way == way)
    }

    /// Whether the person let whoever is there act, as long as the cable is in. It is a program that cannot say who it is.
    pub fn is_allowed(&self, way: ActorWay) -> bool {
        self.state.strangers[way as usize] == Said::Yes
    }

    /// The person takes that yes back. What those programs do ends now, and the next one has to ask.
    pub fn disallow(&mut self, way: ActorWay) {
        self.ask_again(way);
        self.state.revoke_strangers(way, ProblemCode::NotPaired);
    }

    /// How the program in this session calls itself, or how it did when the person let it in. None when it never said it.
    pub fn program(&self, session: SessionId) -> Option<Program> {
        let program = self.state.sessions[self.state.find(session)?].by.who.program;
        (!program.is_empty()).then_some(program)
    }

    /// The way by which the program with this place in [`Link::pairings`] is connected, if it is.
    pub fn way_of(&self, pairing: usize) -> Option<ActorWay> {
        let is_it = |session: &&Session| session.is_here() && usize::from(session.by.paired) == pairing + 1;
        self.state.sessions.iter().find(is_it).map(|session| session.by.who.way)
    }

    /// Whether a job of the program with this name is not over yet.
    pub fn has_job(&self, program: &str) -> bool {
        self.state.record.jobs.iter().any(|job| job.is_of_program() && job.by.who.program.as_str() == program)
    }

    /// Whether what an [`Entry`] tells of still goes on.
    pub fn goes_on(&self, entry: &Entry) -> bool {
        self.state.record.jobs.iter().any(|job| job.runs() && job.entry == entry.number)
    }

    /// Whether a program wants to hear when something changes, such as the screen.
    pub fn is_followed(&self) -> bool {
        self.state.sessions.iter().any(|session| session.is_open() && session.follows)
    }

    /// Whether a program gets the pictures of the display as they come. The person has to see that.
    pub fn is_watched(&self) -> bool {
        let watches = |session: &Session| session.mirrors && !session.is_shut_out(self.state.is_locked);
        self.state.sessions.iter().any(|session| session.is_here() && watches(session))
    }

    /// The first of what was done from outside, or went wrong, after an [`Entry::change`]. It is how the device keeps them
    /// on the card. One that comes again has the same number and takes the place of the one before.
    pub fn entry_after(&self, change: u32) -> Option<&Entry> {
        self.state.record.entry_after(change)
    }

    /// All of those, in the order in which they came.
    pub fn history(&self, after: u32) -> impl Iterator<Item = &Entry> {
        iter::successors(self.entry_after(after), |entry| self.entry_after(entry.change))
    }
}

/// Where a message is, and what it says once it was read.
struct Letterbox {
    values: Values,
    inbox: Inbox,
}

impl Letterbox {
    fn heard(&self) -> Heard<'_> {
        Heard { values: &self.values, message: self.inbox.message() }
    }
}

/// What the person said about those who cannot say who they are. Nothing is 0, as in all of [`State::EMPTY`]: a single value
/// there that is not would keep the whole of it in the flash.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Said {
    Nothing,
    No,
    Yes,
}

/// A message with no fields.
pub struct Empty;

impl Write for Empty {
    fn write(&self, _: &mut Writer<'_>) {}
}

impl<const SESSIONS: usize> State<SESSIONS> {
    const EMPTY: Self = Self {
        record: Record::EMPTY,
        serial: 0,
        boot: 0,
        areas: Areas::EMPTY,
        ticket: Ticket::NONE,
        number: 0,
        at: 0,
        command: 0,
        turn: 0,
        is_locked: false,
        is_withdrawn: false,
        question: Asking {
            session: SessionId::NONE,
            pairs: None,
            until: 0,
            is_shown: false,
            question: Question { number: 0, who: Who::NOBODY, code: None },
        },
        decided: Decided {
            session: SessionId::NONE,
            command: 0,
            is_due: false,
            code: ProblemCode::None,
            token: [0; 16],
        },
        strangers: [Said::Nothing; WAYS],
        refused: [false; WAYS],
        display: Hold::NONE,
        wants_keys: false,
        is_down: 0,
        keys: [Hold::NONE; KEYS.len()],
        app: Hold::NONE,
        is_display_over: false,
        is_released: 0,
        is_app_over: false,
        drawn: 0,
        acted: Actor::NOBODY,
        acted_until: 0,
        pairings: [None; MOST_PAIRINGS],
        pairing_numbers: [0; MOST_PAIRINGS],
        last_pairing: 0,
        sessions: [const { Session::EMPTY }; SESSIONS],
    };

    fn find(&self, id: SessionId) -> Option<usize> {
        self.sessions.iter().position(|session| session.by.session == id && id != SessionId::NONE)
    }

    /// Where a request is that still waits for its answer.
    fn running(&self, ticket: Ticket) -> Option<(usize, usize)> {
        let index = self.find(ticket.session)?;
        Some((index, self.sessions[index].task(ticket.serial)?))
    }

    /// Answers with the bytes of a `Reply`, and gives its place in the record.
    fn reply(&mut self, ticket: Ticket, reply: &dyn Write) -> Result<u32, NotSaid> {
        let Some((index, at)) = self.running(ticket).filter(|(_, at)| *at >= FIRST_OF_OURS) else {
            return Err(NotSaid::Gone);
        };
        let session = &mut self.sessions[index];
        let Task { command, entry, .. } = session.tasks[at];
        let mut letter = session.letter(command, CommandStatus::Ok, false);
        letter.open(OXI);
        letter.open(SaidMessage::REPLY);
        reply.write(&mut letter.to);
        let sent = letter.send();
        session.sent(sent)?;
        session.finish(at);
        Ok(entry)
    }

    fn status<'s>(&self, ticket: Ticket, status: StatusResult<'s>) -> StatusResult<'s> {
        let is_shut_out =
            self.find(ticket.session).is_some_and(|index| self.sessions[index].is_shut_out(self.is_locked));
        let job = if is_shut_out { None } else { self.record.first_job() };
        StatusResult {
            is_locked: self.is_locked,
            job: job.map_or(0, |job| job.number),
            has_card: status.has_card && !is_shut_out,
            ..status
        }
    }

    /// Whether the message in the inbox of a session still waits for somebody to use it.
    fn still_holds(&self, index: usize) -> bool {
        let session = &self.sessions[index];
        match session.holds {
            Holds::Nothing => true,
            Holds::Request(serial) => session.task(serial).is_some(),
            Holds::Job(number) => self.record.job(number).is_some_and(|job| job.state == JobState::Running),
            Holds::Picture => false,
        }
    }

    /// What the device has to do before anything else is heard.
    fn urgent(&mut self) -> Todo {
        if let Some((number, code)) = self.record.next_to_stop() {
            self.number = number;
            return Todo::Stop(code);
        }
        for session in &mut self.sessions {
            if let Some(task) = session.tasks.iter_mut().find(|task| task.stage == Stage::Ended) {
                let is_known = task.code == ProblemCode::None;
                task.stage = if is_known { Stage::Free } else { Stage::Told };
                self.ticket = Ticket { serial: task.serial, session: session.by.session };
                return Todo::Abandon;
            }
        }
        for key in KEYS {
            let bit = 1 << key as u8;
            if self.is_released & bit != 0 {
                self.is_released &= !bit;
                return Todo::Release(key);
            }
        }
        if mem::take(&mut self.is_app_over) {
            return Todo::LeaveApp;
        }
        if mem::take(&mut self.is_display_over) {
            return Todo::EndDisplay;
        }
        if self.record.now >= self.question.until {
            self.withdraw(ProblemCode::NotAnswered);
        }
        if mem::take(&mut self.is_withdrawn) {
            return Todo::AskNoMore;
        }
        if self.question.question.number != 0 && !self.question.is_shown {
            self.question.is_shown = true;
            return Todo::Ask;
        }
        Todo::Nothing
    }

    /// Takes the question away before its answer. An old program did not hear anything yet: its message is still in the
    /// inbox.
    fn withdraw(&mut self, code: ProblemCode) {
        let Asking { session, pairs, is_shown, question, .. } = &mut self.question;
        if question.number == 0 {
            return;
        }
        question.number = 0;
        let (session, pairs) = (*session, *pairs);
        self.is_withdrawn |= *is_shown;
        if let Some(command) = pairs {
            self.decided = Decided { session, command, is_due: true, code, token: [0; 16] };
        } else if let Some(index) = self.find(session) {
            self.sessions[index].is_unanswered = code == ProblemCode::NotAnswered;
        }
    }

    /// The session that is heard.
    #[inline(never)]
    fn own(&mut self) -> &mut Session {
        &mut self.sessions[self.at]
    }

    /// Hears what is in the inbox of a session.
    fn hear(&mut self, letterbox: &mut Letterbox) -> Next {
        let index = self.at;
        if !self.sessions[index].is_open() {
            return Next::Waits;
        }
        for at in 0..MOST_TASKS {
            let Task { stage, command, voice, code, .. } = self.sessions[index].tasks[at];
            if stage == Stage::Told {
                if !self.sessions[index].outbox.has_room_for(ROOM_TO_ANSWER) {
                    return Next::Waits;
                }
                self.refuse(index, command, voice, code);
                self.sessions[index].tasks[at].stage = Stage::Free;
            }
        }
        let session = &self.sessions[index];
        if session.is_ending {
            if !session.outbox.is_empty() {
                return Next::Waits;
            }
            self.ticket.session = session.by.session;
            self.end(index);
            return Next::Go(Todo::Close);
        }
        if session.holds != Holds::Nothing || !session.outbox.has_room_for(ROOM_TO_ANSWER) {
            return Next::Waits;
        }
        let Letterbox { values, inbox } = letterbox;
        match inbox.frame() {
            Frame::Coming => return Next::Waits,
            Frame::Broken => return self.give_up(),
            Frame::Whole(message) => values.read(message),
            Frame::TooLong(start) => {
                values.read(start);
                values.fault = Fault::Value;
            }
        }
        self.command = values.command;
        let is_ours = values.content == OXI;
        // There is no way to know where the next message starts. As upstream: a message with nothing in it means that both
        // sides lost each other.
        if values.fault == Fault::Wire || values.fault == Fault::None && values.content == 0 {
            return self.give_up();
        }
        let is_read = matches!(values.fault, Fault::None | Fault::Fields);
        self.own().speaks_ours |= is_ours && is_read;
        let is_known = if is_ours { values.ours().is_some() } else { values.old.is_some() };
        if is_read && is_known {
            let heard = letterbox.heard();
            return if is_ours { self.hear_ours(heard) } else { self.hear_old(heard) };
        }
        // The message is lost, and the session is not. The old ones are answered in their order.
        let code = if values.fault == Fault::None { ProblemCode::Unsupported } else { ProblemCode::Invalid };
        if is_ours {
            return self.no(code);
        }
        if self.own().is_busy() {
            return Next::Waits;
        }
        if values.content == say::WRITE {
            return self.refuse_part(values.has_next, code);
        }
        self.refuse(index, self.command, Voice::Old, code);
        Next::Done
    }

    fn give_up(&mut self) -> Next {
        self.own().status(0, CommandStatus::ErrorDecode);
        self.own().is_ending = true;
        Next::Done
    }

    /// Says why not to a program, which hears it in its own way.
    fn refuse(&mut self, index: usize, command: u32, voice: Voice, code: ProblemCode) {
        let session = &mut self.sessions[index];
        session.refuse(command, voice, &self.record.explain(code, session.by.place()));
    }

    /// The same for the message that is heard, which is the end of it.
    fn refuse_this(&mut self, voice: Voice, code: ProblemCode) {
        if code == ProblemCode::StoppedByPerson {
            let Session { by, speaks_ours, .. } = &self.sessions[self.at];
            self.record.refused(by.place(), *speaks_ours);
        }
        self.refuse(self.at, self.command, voice, code);
    }

    fn no(&mut self, code: ProblemCode) -> Next {
        self.refuse_this(Voice::Ours, code);
        Next::Done
    }

    /// A file with a part that is lost is lost. It is closed, answered once, and what still comes of it is of no use.
    fn refuse_part(&mut self, has_next: bool, code: ProblemCode) -> Next {
        let (index, command) = (self.at, self.command);
        let session = &self.sessions[index];
        if session.has_file() && session.tasks[FILE].command == command {
            self.abandon(index, FILE, code);
        } else if session.over != Some(command) {
            self.interrupt_file();
            self.refuse_this(Voice::OldFiles, code);
        }
        self.own().over = has_next.then_some(command);
        Next::Done
    }

    /// Another file comes before this one was whole.
    fn interrupt_file(&mut self) {
        let index = self.at;
        let session = &mut self.sessions[index];
        if session.has_file() {
            let Task { command, entry, .. } = session.tasks[FILE];
            session.status(command, CommandStatus::ErrorContinuousCommandInterrupted);
            self.abandon(index, FILE, ProblemCode::None);
            self.record.went_wrong(entry, ProblemCode::Failed);
        }
        self.own().over = None;
    }

    /// Ends a request before its time. Its program hears why, unless it knows.
    fn abandon(&mut self, index: usize, at: usize, code: ProblemCode) {
        let session = &mut self.sessions[index];
        session.finish(at);
        let task = &mut session.tasks[at];
        (task.stage, task.code) = (Stage::Ended, code);
        if code != ProblemCode::None {
            self.record.went_wrong(task.entry, code);
        }
    }

    /// Takes from a session all that it has, and ends what it asked for and does no less than `least`.
    fn take_back(&mut self, index: usize, least: Effect, code: ProblemCode) {
        for at in 0..MOST_TASKS {
            let Task { stage, effect, .. } = self.sessions[index].tasks[at];
            if stage == Stage::Waits && effect >= least {
                self.abandon(index, at, code);
            }
        }
        let id = self.sessions[index].by.session;
        for (key, hold) in self.keys.iter_mut().enumerate() {
            self.is_released |= u8::from(take_hold(hold, id)) << key;
        }
        self.is_display_over |= take_hold(&mut self.display, id);
        self.is_app_over |= take_hold(&mut self.app, id);
    }

    /// Takes back what those have on the locked device that may not work there, and stops their jobs.
    fn shut_out(&mut self) {
        for index in 0..SESSIONS {
            if !self.sessions[index].manners.works_locked {
                self.take_back(index, Effect::Reads, ProblemCode::Locked);
            }
        }
        self.stop_jobs(ProblemCode::Locked, Which::ShutOut);
    }

    /// What the person said yes to does not count for a session any more. All that it was given for that ends, also what it
    /// sees.
    fn revoke(&mut self, index: usize, code: ProblemCode) {
        self.take_back(index, Effect::Reads, code);
        self.stop_jobs(code, Which::Of(self.sessions[index].by.session));
        let session = &mut self.sessions[index];
        (session.mirrors, session.follows) = (false, false);
        self.set_paired(index, 0);
    }

    /// The same for those who come this way and cannot say who they are.
    fn revoke_strangers(&mut self, way: ActorWay, code: ProblemCode) {
        for index in 0..SESSIONS {
            let Session { by, manners, .. } = &self.sessions[index];
            if self.sessions[index].is_open() && by.who.way == way && by.paired == 0 && manners.asks {
                self.revoke(index, code);
            }
        }
    }

    fn set_paired(&mut self, index: usize, paired: u8) {
        let session = &mut self.sessions[index];
        session.by.paired = paired;
        session.by.who.program = pairing(&self.pairings, paired).map_or(session.said, |pairing| pairing.program);
    }

    /// A session is of this program from now on, or of nobody. What it had as another one ends. What it began before it said
    /// who it is becomes that program's, and so does the Back that stopped it.
    fn becomes(&mut self, index: usize, paired: u8) {
        let Session { by: before, is_stopped, .. } = self.sessions[index];
        let (id, place) = (before.session, before.place());
        self.sessions[index].is_stopped = false;
        if before.paired != 0 && before.paired != paired {
            self.revoke(index, ProblemCode::NotPaired);
        }
        self.set_paired(index, paired);
        let now = self.sessions[index].by;
        for by in self.record.jobs.iter_mut().map(|job| &mut job.by).chain([&mut self.acted]) {
            if by.session == id && by.paired == 0 {
                *by = now;
            }
        }
        if now.place() == place {
            self.sessions[index].is_stopped = is_stopped;
        } else if (before.paired != 0 || is_stopped) && self.record.carry(id, place, now.place()) {
            self.sessions[index].is_stopped = paired == 0;
            if before.paired == 0 {
                self.record.leave(id, place);
            }
        }
        if self.record.is_stopped(now.place()) {
            self.end_all_of(now.place());
        }
    }

    /// The place of a program in the pairings, from 1 on.
    fn paired(&self, program: &Program) -> Option<u8> {
        let is_it = |pairing: &Option<Pairing>| pairing.as_ref().is_some_and(|pairing| pairing.program == *program);
        self.pairings.iter().position(is_it).map(|place| place as u8 + 1)
    }

    /// A pairing is gone, and all that its program does and has.
    fn number_pairing(&mut self, place: usize) {
        self.last_pairing += 1;
        self.pairing_numbers[place] = self.last_pairing;
    }

    fn forget(&mut self, program: &Program) {
        let Some(paired) = self.paired(program) else { return };
        let place = place_of(ActorWay::Usb, paired);
        self.pairings[place] = None;
        // Also one that is over: whoever it was comes back as a stranger, and is stopped still.
        for index in 0..SESSIONS {
            if self.sessions[index].by.paired == paired {
                self.revoke(index, ProblemCode::NotPaired);
                let by = self.sessions[index].by;
                self.sessions[index].is_stopped = self.record.carry(by.session, place, by.place());
            }
        }
        self.stop_jobs(ProblemCode::NotPaired, Which::Paired(paired));
        // The next program that is paired can get its place.
        self.record.clear(place);
        for job in self.record.jobs.iter_mut().filter(|job| job.by.paired == paired) {
            job.by.paired = 0;
        }
        if self.acted.paired == paired {
            self.acted_until = 0;
        }
    }

    /// Ends what a program does and has, as the person stopped it.
    fn end_all_of(&mut self, place: usize) {
        let code = ProblemCode::StoppedByPerson;
        self.stop_jobs(code, Which::Place(place));
        for index in 0..SESSIONS {
            let session = &self.sessions[index];
            if session.is_open() && session.by.place() == place {
                let id = session.by.session;
                self.take_back(index, Effect::Listens, code);
                if self.question.session == id {
                    self.withdraw(code);
                }
            }
        }
    }

    fn may(&mut self, area: Area, effect: Effect, is_ours: bool) -> May {
        if !self.areas.has(area) {
            return May::No(ProblemCode::Unsupported);
        }
        if effect == Effect::Open {
            return May::Go;
        }
        let session = &self.sessions[self.at];
        if session.is_shut_out(self.is_locked) {
            return May::No(ProblemCode::Locked);
        }
        let is_stopped = effect > Effect::Reads && self.record.refuses(session.by.place(), session.speaks_ours);
        if session.by.paired == 0 && session.manners.asks {
            if is_ours {
                return May::No(ProblemCode::NotPaired);
            }
            match self.strangers[session.by.who.way as usize] {
                Said::No => return May::No(ProblemCode::Refused),
                Said::Yes => {}
                // They are not asked about one that they stopped.
                Said::Nothing if is_stopped => {}
                Said::Nothing if session.is_unanswered => return May::No(ProblemCode::NotAnswered),
                Said::Nothing if self.is_locked => return May::No(ProblemCode::Locked),
                Said::Nothing if self.question.question.number != 0 => return May::Waits,
                Said::Nothing => {
                    let who = session.by.who;
                    self.ask(None, who, None);
                    return May::Again;
                }
            }
        }
        if is_stopped { May::No(ProblemCode::StoppedByPerson) } else { May::Go }
    }

    fn ask(&mut self, pairs: Option<u32>, who: Who, code: Option<u32>) {
        self.serial += 1;
        let question = Question { number: self.serial, who, code };
        let (session, until) = (self.own().by.session, self.record.now + ANSWER_WITHIN);
        self.question = Asking { session, pairs, until, is_shown: false, question };
    }

    /// Keeps what is about to be done, if it does more than read, and gives its place in the record.
    fn write_down(&mut self, heard: Heard<'_>) -> u32 {
        let (_, effect, name) = heard.meaning();
        if effect <= Effect::Listens {
            return 0;
        }
        self.acted = self.own().by;
        self.acted_until = self.record.now + SEEN_FOR;
        self.record.add(&self.acted.who, name, heard.target())
    }

    /// Gives a request to the device.
    fn give(&mut self, at: usize, heard: Heard<'_>, voice: Voice, effect: Effect) -> Next {
        self.serial += 1;
        let (serial, command) = (self.serial, self.command);
        let entry = if effect == Effect::Reads { 0 } else { self.write_down(heard) };
        let session = self.own();
        session.tasks[at] =
            Task { serial, command, entry, stage: Stage::Waits, voice, effect, code: ProblemCode::None };
        self.hold(serial)
    }

    fn hold(&mut self, serial: u32) -> Next {
        let session = self.own();
        session.holds = Holds::Request(serial);
        self.ticket = Ticket { serial, session: session.by.session };
        Next::Go(Todo::Do)
    }

    fn hear_old(&mut self, heard: Heard<'_>) -> Next {
        let (area, mut effect, _) = heard.meaning();
        let (index, command, number) = (self.at, self.command, heard.number());
        let has_next = heard.values.has_next;
        let is_about_files = matches!(area, Area::Storage | Area::Backup);
        let voice = if is_about_files { Voice::OldFiles } else { Voice::Old };
        let session = &mut self.sessions[index];
        if session.is_busy() {
            return Next::Waits;
        }
        let id = session.by.session;
        let is_write = number == say::WRITE;
        let is_next_part = is_write && session.has_file() && session.tasks[FILE].command == command;
        if is_write && !is_next_part && session.over == Some(command) {
            if !has_next {
                session.over = None;
            }
            return Next::Done;
        }
        if is_about_files && !is_next_part && (session.has_file() || session.over.is_some()) {
            self.interrupt_file();
            return Next::Again;
        }
        if has_next && !is_write {
            self.refuse_this(voice, ProblemCode::Invalid);
            return Next::Done;
        }
        if number == say::KEY && heard.value(SendInputEventRequest::TYPE) == InputType::Release as u32 {
            effect = Effect::Reads;
        }
        match self.may(area, effect, false) {
            May::Go => {}
            May::Waits => return Next::Waits,
            May::Again => return Next::Again,
            May::No(code) if is_write => return self.refuse_part(has_next, code),
            May::No(code) => {
                self.refuse_this(voice, code);
                return Next::Done;
            }
        }
        let session = &mut self.sessions[index];
        let has_display = self.display.since != 0 && self.display.session == id;
        let status = match number {
            say::PING | say::VERSION | say::DEVICE_INFO => {
                let is_info = number == say::DEVICE_INFO;
                let mut letter = session.letter(command, CommandStatus::Ok, is_info);
                letter.open(number + 1);
                match number {
                    say::PING => _ = letter.to.bytes(PingResponse::DATA, heard.bytes(PingRequest::DATA)),
                    say::VERSION => _ = letter.to.uint32(ProtobufVersionResponse::MINOR, 25),
                    // What an old program reads to know that this is a device that understands ours. On another firmware a
                    // message of ours ends the session, so it has to look before it speaks.
                    _ => {
                        letter.to.bytes(DeviceInfoResponse::KEY, b"oxiflipper_protocol");
                        letter.to.bytes(DeviceInfoResponse::VALUE, b"1");
                    }
                }
                return match letter.send() {
                    Ok(()) if is_info => self.give(OLD, heard, voice, effect),
                    Ok(()) => Next::Done,
                    Err(Full) => Next::Waits,
                };
            }
            say::END_SESSION => {
                session.is_ending = true;
                CommandStatus::Ok
            }
            // Upstream says yes with a success, and no with an error.
            say::IS_LOCKED => if_else(self.is_locked, CommandStatus::Ok, CommandStatus::Error),
            // Only the person opens it.
            say::UNLOCK => if_else(self.is_locked, CommandStatus::ErrorBusy, CommandStatus::Ok),
            say::FOLLOW_LOCK | say::LEAVE_LOCK => {
                let wants = number == say::FOLLOW_LOCK;
                let did = mem::replace(&mut session.follows_lock, wants);
                if_else(did == wants, CommandStatus::Error, CommandStatus::Ok)
            }
            say::MIRROR_START if session.mirrors => CommandStatus::ErrorVirtualDisplayAlreadyStarted,
            say::MIRROR_START | say::MIRROR_STOP => {
                // It has none, so the one that is there now goes out.
                (session.mirrors, session.shown) = (number == say::MIRROR_START, self.drawn.wrapping_sub(1));
                CommandStatus::Ok
            }
            say::DISPLAY_START if ![0, PICTURE].contains(&heard.bytes(INSIDE + ScreenFrame::DATA).len()) => {
                CommandStatus::ErrorInvalidParameters
            }
            say::DISPLAY_START if self.display.since != 0 => CommandStatus::ErrorVirtualDisplayAlreadyStarted,
            say::DISPLAY_STOP if has_display => {
                self.display = Hold::NONE;
                self.is_display_over = true;
                CommandStatus::Ok
            }
            say::DISPLAY_STOP => CommandStatus::ErrorVirtualDisplayNotStarted,
            say::APP_EXIT | say::APP_LOAD | say::APP_PRESS | say::APP_RELEASE | say::APP_TAP | say::APP_DATA
                if self.app.since == 0 || self.app.session != id =>
            {
                CommandStatus::ErrorAppNotRunning
            }
            say::LETTER if heard.value(SendAsciiEventRequest::VALUE) > 0xFF => CommandStatus::ErrorInvalidParameters,
            // Without a display to draw on it is ignored, as upstream does. One of another size is too: no program waits for
            // the answer to a picture.
            say::PICTURE if has_display && heard.bytes(ScreenFrame::DATA).len() == PICTURE => {
                session.holds = Holds::Picture;
                return Next::Go(Todo::Draw);
            }
            say::PICTURE => return Next::Done,
            say::WRITE => {
                (session.is_writing, session.is_last) = (true, !has_next);
                if is_next_part {
                    let serial = session.tasks[FILE].serial;
                    return self.hold(serial);
                }
                return self.give(FILE, heard, voice, effect);
            }
            _ => {
                let next = self.give(OLD, heard, voice, effect);
                let since = self.ticket.serial;
                let hold = Hold { session: id, since, until: 0 };
                match number {
                    say::KEY => {
                        let key = &mut self.keys[heard.value(SendInputEventRequest::KEY) as usize % KEYS.len()];
                        // Also when another program holds it. It goes up once for both.
                        if heard.value(SendInputEventRequest::TYPE) == InputType::Press as u32 {
                            *key = hold;
                        } else if effect == Effect::Reads && key.since != 0 {
                            key.until = since;
                        }
                    }
                    say::APP_START if heard.text(StartRequest::ARGS) == LED && self.app.since == 0 => self.app = hold,
                    say::DISPLAY_START => {
                        (self.display, self.wants_keys, self.is_down) =
                            (hold, heard.value(StartVirtualDisplayRequest::SEND_INPUT) != 0, 0);
                    }
                    _ => {}
                }
                return next;
            }
        };
        self.own().status(command, status);
        Next::Done
    }

    /// Why a test that takes the cable or the Bluetooth radio may not begin: whoever asks is there and would not come back
    /// to it, or another program is.
    fn cuts_off(&self, operation: Operation, heard: Heard<'_>) -> Option<ProblemCode> {
        // What sends ends with the connection of who asked for it, so nobody can wait for the rest of that.
        let uses_bluetooth = heard.value(RadioListen::RADIO) == RadioUsed::Bluetooth as u32;
        let (way, comes_back) = match operation {
            // What a computer finds is another device meanwhile, so nobody can count on coming back.
            Operation::UsbSet | Operation::CardFollow => (ActorWay::Usb, false),
            Operation::RadioListen if uses_bluetooth => (ActorWay::Bluetooth, heard.value(RadioListen::LONGEST_MS) > 0),
            Operation::RadioSend if uses_bluetooth => (ActorWay::Bluetooth, false),
            _ => return None,
        };
        let mut why = None;
        for (index, session) in self.sessions.iter().enumerate() {
            if session.is_here() && session.by.who.way == way {
                if index != self.at {
                    why = why.or(Some(ProblemCode::Busy));
                } else if !comes_back {
                    return Some(ProblemCode::Invalid);
                }
            }
        }
        why
    }

    fn hear_ours(&mut self, heard: Heard<'_>) -> Next {
        let (index, command) = (self.at, self.command);
        let (Some(operation), number) = (heard.values.ours(), heard.values.number) else { return Next::Done };
        let (area, effect, name) = heard.meaning();
        match self.may(area, effect, true) {
            May::Go | May::Waits | May::Again => {}
            // Whoever may act may also end it, whatever the person said since.
            May::No(ProblemCode::StoppedByPerson) if operation == Operation::JobStop => {}
            May::No(code) => return self.no(code),
        }
        if heard.values.fault != Fault::None {
            return self.no(ProblemCode::Invalid);
        }
        // What the person has to say yes to waits for them, and so does the lock.
        if self.is_locked && (operation.needs_yes() || operation == Operation::LockOpen) {
            return self.no(ProblemCode::Locked);
        }
        if let Some(code) = self.cuts_off(operation, heard) {
            return self.no(code);
        }
        if let Some(longest) = operation.longest_ms() {
            if let Some(job) = self.record.in_the_way(effect, false) {
                let busy = Problem { job: job.number, ..problem(ProblemCode::Busy) };
                self.own().refuse(command, Voice::Ours, &busy);
                return Next::Done;
            }
            let entry = self.write_down(heard);
            let session = &mut self.sessions[index];
            self.number = self.record.start_job(name, effect, &session.by, entry, longest);
            session.holds = Holds::Job(self.number);
            // It has found nothing yet, so there is room.
            let _ = self.answer_with_job(Reply::JOB, self.number);
            return Next::Go(Todo::Start);
        }
        // The job, the event or the entry that it is about, which is the first field of each.
        let asked = heard.value(JobGet::JOB);
        match operation {
            Operation::Hello => {
                let Some(program) = name_of(heard.text(Hello::PROGRAM)) else { return self.no(ProblemCode::Invalid) };
                let mut paired = 0;
                if self.own().by.who.way != ActorWay::App {
                    for (place, pairing) in (1..).zip(&self.pairings) {
                        if pairing.as_ref().is_some_and(|pairing| is_same(&pairing.token, heard.bytes(Hello::TOKEN))) {
                            paired = place;
                        }
                    }
                }
                let mut letter = self.sessions[index].answer(command, number);
                letter.to.uint32(HelloResult::VERSION, VERSION).uint32(HelloResult::IS_PAIRED, (paired != 0).into());
                letter.to.uint32(HelloResult::IS_LOCKED, self.is_locked.into()).uint32(HelloResult::BOOT, self.boot);
                let _ = letter.send();
                self.own().said = program;
                self.becomes(index, paired);
            }
            Operation::Pair => {
                let program = name_of(heard.text(Pair::PROGRAM)).filter(|_| heard.value(Pair::CODE) <= 9999);
                let Some(program) = program else { return self.no(ProblemCode::Invalid) };
                let session = &mut self.sessions[index];
                if let Some(pairing) = pairing(&self.pairings, session.by.paired) {
                    let mut letter = session.answer(command, number);
                    letter.to.bytes(PairResult::TOKEN, &pairing.token);
                    let _ = letter.send();
                    return Next::Done;
                }
                session.said = program;
                session.by.who.program = program;
                let who = session.by.who;
                let code = if self.is_locked {
                    ProblemCode::Locked
                } else if self.refused[who.way as usize] {
                    ProblemCode::Refused
                } else if self.question.question.number != 0 || self.decided.is_due {
                    ProblemCode::Busy
                } else if self.pairings.iter().all(Option::is_some) && self.paired(&program).is_none() {
                    ProblemCode::Full
                } else {
                    self.ask(Some(command), who, Some(heard.value(Pair::CODE)));
                    return Next::Done;
                };
                return self.no(code);
            }
            Operation::JobGet | Operation::JobStop => {
                let Some(job) = self.record.job(asked) else { return self.no(ProblemCode::NotFound) };
                if operation == Operation::JobStop && job.state == JobState::Running {
                    self.write_down(heard);
                    self.stop_jobs(ProblemCode::Stopped, Which::Number(asked));
                }
                if self.answer_with_job(number, asked).is_err() {
                    return Next::Waits;
                }
            }
            Operation::EventsFollow => {
                let newest = self.record.last_event;
                let session = self.own();
                let mut letter = session.answer(command, number);
                letter.to.uint32(EventsFollowResult::NEWEST, newest);
                let _ = letter.send();
                // One that is not there yet is from before the device started again.
                (session.follows, session.event) = (true, if asked > newest { 0 } else { asked });
            }
            Operation::EventsLeave => {
                let session = self.own();
                let _ = session.answer(command, number).send();
                session.follows = false;
            }
            Operation::ConnectionLeave => {
                let by = self.own().by;
                if by.paired == 0 {
                    return self.no(ProblemCode::NotPaired);
                }
                self.write_down(heard);
                // Before the pairing goes, as all that waits for an answer goes with it.
                let _ = self.own().answer(command, number).send();
                self.forget(&by.who.program);
            }
            Operation::HistoryRead => {
                let mut letter = self.sessions[index].answer(command, number);
                self.record.write_page(&mut letter.to, asked);
                if letter.send().is_err() {
                    return Next::Waits;
                }
            }
            // The others are not ours to do.
            _ => {
                let tasks = &self.sessions[index].tasks;
                let free = (FIRST_OF_OURS..MOST_TASKS).find(|at| tasks[*at].stage == Stage::Free);
                let Some(at) = free else { return self.no(ProblemCode::Busy) };
                return self.give(at, heard, Voice::Ours, effect);
            }
        }
        Next::Done
    }

    fn answer_with_job(&mut self, number: u32, job: u32) -> Result<(), Full> {
        let Some(job) = self.record.job(job) else { return Ok(()) };
        let session = &mut self.sessions[self.at];
        let place = session.by.place();
        let mut letter = session.answer(self.command, number);
        self.record.write_job(&mut letter.to, job, place, true);
        letter.send()
    }

    /// Says what nobody asked for just now, when there is room after the answers.
    fn tell(&mut self) {
        if self.decided.is_due {
            let Decided { session, command, code, .. } = self.decided;
            match self.find(session) {
                Some(index) if !self.sessions[index].outbox.has_room_for(ROOM_TO_ANSWER) => {}
                Some(index) if code == ProblemCode::None => {
                    let mut letter = self.sessions[index].answer(command, Operation::Pair.number());
                    letter.to.bytes(PairResult::TOKEN, &self.decided.token);
                    self.decided.is_due = letter.send().is_err();
                }
                index => {
                    if let Some(index) = index {
                        self.refuse(index, command, Voice::Ours, code);
                    }
                    self.decided.is_due = false;
                }
            }
        }
        for session in self.sessions.iter_mut().filter(|session| session.is_here()) {
            if session.is_owed_lock {
                let mut letter = session.outbox.letter();
                letter.open(SaidMain::DESKTOP_STATUS);
                letter.to.uint32(Status::LOCKED, self.is_locked.into());
                session.is_owed_lock = letter.send().is_err();
            }
            let until = if session.is_shut_out(self.is_locked) { self.record.locked_at() } else { u32::MAX };
            let place = session.by.place();
            while session.follows && session.outbox.has_room_for(ROOM_TO_ANSWER) {
                let next = self.record.next_event(session.event, place);
                if next == 0 || next > until {
                    break;
                }
                let mut letter = session.outbox.letter();
                letter.open(OXI);
                letter.open(SaidMessage::EVENT);
                self.record.write_event(&mut letter.to, next, session.event, place);
                let _ = letter.send();
                session.event = next;
            }
        }
    }

    fn is_ready_for_picture(&self, index: usize) -> bool {
        let session = &self.sessions[index];
        session.mirrors
            && session.shown != self.drawn
            && session.is_here()
            && session.outbox.is_empty()
            && !session.is_shut_out(self.is_locked)
    }

    /// Who acts, and whether Back stops it. Before all others is the one that the person sees, as it has the display. Then
    /// comes one that Back can stop, so that a program that takes its time to end does not keep the person from the next: the
    /// owner of a job, each session, and the one that did something a moment ago. Last is the owner of a job that is only
    /// getting to its end, and of those first one whom the person did not end.
    fn acting(&self) -> Option<(&Actor, bool)> {
        if self.display.since != 0 {
            return self.find(self.display.session).map(|index| (&self.sessions[index].by, true));
        }
        let jobs = || self.record.jobs.iter().filter(|job| job.is_of_program());
        if let Some(job) = jobs().find(|job| job.state == JobState::Running) {
            return Some((&job.by, true));
        }
        let mut first = None;
        let acted = (self.record.now < self.acted_until).then_some(&self.acted);
        let at_work = self.sessions.iter().filter(|session| self.is_at_work(session)).map(|session| &session.by);
        let ending = jobs().find(|job| job.code != ProblemCode::NotPaired && !self.is_ending_for_person(job));
        for by in at_work.chain(acted).chain(ending.map(|job| &job.by)) {
            // An old program does not say what it is. Back goes on being a key for it.
            if !by.who.program.is_empty() {
                return Some((by, true));
            }
            first = first.or(Some((by, false)));
        }
        first.or_else(|| jobs().next().map(|job| (&job.by, false)))
    }

    /// It asked for something that is not over, or it has something that was not given back.
    fn is_at_work(&self, session: &Session) -> bool {
        let id = session.by.session;
        let acts = |task: &Task| task.stage == Stage::Waits && task.effect > Effect::Reads;
        let has = |hold: &Hold| hold.since != 0 && hold.session == id;
        session.is_open() && (session.tasks.iter().any(acts) || self.keys.iter().any(has) || has(&self.app))
    }

    /// The person stopped it, in all of its sessions.
    fn stop(&mut self, by: &Actor) {
        let place = by.place();
        self.record.stop(place, by.session);
        if by.paired == 0
            && let Some(index) = self.find(by.session)
        {
            self.sessions[index].is_stopped = true;
        }
        if self.acted.place() == place {
            self.acted_until = 0;
        }
        self.end_all_of(place);
    }

    /// The person stopped the owner of a job that gets to its end. That may have begun before, for another reason.
    fn is_ending_for_person(&self, job: &Job) -> bool {
        job.code == ProblemCode::StoppedByPerson || self.record.is_stopped(job.by.place())
    }

    /// Tells each of these to stop.
    fn stop_jobs(&mut self, code: ProblemCode, which: Which) {
        for at in 0..MOST_JOBS {
            let job = &self.record.jobs[at];
            let by = &job.by;
            let is_it = match which {
                Which::Number(number) => job.number == number,
                _ if by.session == SessionId::NONE => false,
                Which::Of(id) => by.session == id,
                Which::SendsFor(id) => by.session == id && job.effect == Effect::Sends,
                Which::Paired(paired) => by.paired == paired,
                Which::Place(place) => by.place() == place,
                Which::ShutOut => self.find(by.session).is_none_or(|index| !self.sessions[index].manners.works_locked),
            };
            if is_it {
                self.record.stop_job(at, code);
            }
        }
    }

    /// A program is gone. What it held is let go, and what it sent stops.
    fn end(&mut self, index: usize) {
        self.take_back(index, Effect::Open, ProblemCode::LinkLost);
        let session = &mut self.sessions[index];
        let id = session.by.session;
        session.by.session = SessionId::NONE;
        // Nobody hears an answer.
        for task in &mut session.tasks {
            task.code = ProblemCode::None;
            if task.stage == Stage::Told {
                task.stage = Stage::Free;
            }
        }
        if self.question.session == id {
            self.withdraw(ProblemCode::LinkLost);
        }
        self.stop_jobs(ProblemCode::LinkLost, Which::SendsFor(id));
    }
}

/// Lets go of what a session holds. True when it was its own.
fn take_hold(hold: &mut Hold, id: SessionId) -> bool {
    let is_its_own = hold.since != 0 && hold.session == id;
    if is_its_own {
        *hold = Hold::NONE;
    }
    is_its_own
}

fn if_else(is_so: bool, yes: CommandStatus, no: CommandStatus) -> CommandStatus {
    if is_so { yes } else { no }
}

fn pairing(pairings: &[Option<Pairing>; MOST_PAIRINGS], paired: u8) -> Option<&Pairing> {
    pairings.get(usize::from(paired).checked_sub(1)?)?.as_ref()
}

/// It takes as long for a token that is almost right as for any other, so nobody finds one byte by byte.
fn is_same(token: &Token, other: &[u8]) -> bool {
    token.len() == other.len() && token.iter().zip(other).fold(0, |differs, (own, other)| differs | (own ^ other)) == 0
}

/// A name that can be shown in a question. One that is empty, or that has letters that look like others, cannot.
fn name_of(program: &str) -> Option<Program> {
    let mut is_empty = true;
    for letter in program.bytes() {
        if !matches!(letter, b' '..=b'~') {
            return None;
        }
        is_empty &= letter == b' ';
    }
    (!is_empty).then(|| Program::end_of(program))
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
