// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::{
    Full, Kept, Outbox, Write, Writer, Written,
    oxi::{ActorWay, Effect, Problem, ProblemCode, Reply, SaidMessage},
    pb::{CommandStatus, OXI, SaidMain, SaidMainContent},
};

use crate::{
    Manners, NotSaid, Ours, SessionId, Ticket,
    catalog::Area,
    pairings::{Paired, Program},
};

/// How many requests of ours can wait for their answers in one session.
const MOST_PENDING: usize = 4;
/// Those, the old message that is being done and the file that is open.
const MOST_TICKETS: usize = MOST_PENDING + 2;

/// A program at the other end of a link, from the first byte to the last.
pub(crate) struct Session {
    pub is_open: bool,
    pub opened: u32,
    pub way: ActorWay,
    pub manners: Manners,
    /// What it says that it is.
    pub program: Program,
    pub paired: Option<Paired>,
    /// It said something of ours, so it knows our answers too.
    pub speaks_ours: bool,
    /// Back stopped it here before it showed who it is.
    pub is_stopped: bool,
    /// The person did not answer whether it may act.
    pub is_unanswered: bool,
    pub outbox: Outbox,
    /// It gets what waits, and then it ends.
    pub is_ending: bool,
    /// The old message that is being done. The next one waits, as its program expects.
    pub runs: Option<Ticket>,
    pub writing: Option<Writing>,
    pub pending: [Option<Ticket>; MOST_PENDING],
    /// What ended before its time. Nothing new is heard before it is empty, so it has a place for each ticket.
    taken: [Option<Taken>; MOST_TICKETS],
    /// The last picture that it has, when it wants them.
    pub mirrors: Option<u32>,
    pub follows_lock: bool,
    /// The lock changed, and it was not told yet.
    pub is_owed_lock: bool,
    /// The last event that it has, when it wants them.
    pub follows: Option<u32>,
}

/// A file that comes in parts, each in a message of its own.
#[derive(Clone, Copy)]
pub(crate) enum Writing {
    Open {
        ticket: Ticket,
        /// The part that came last says that there is no other.
        is_last: bool,
    },
    /// It was answered before its last part. What still comes is of no use.
    Over { command_id: u32 },
}

/// A request that ended before its time.
#[derive(Clone, Copy)]
struct Taken {
    ticket: Ticket,
    /// What its program has to hear, when it did not hear it yet.
    answer: Option<ProblemCode>,
    /// The hardware knows it.
    is_told: bool,
}

impl Session {
    pub fn new() -> Self {
        Self {
            is_open: false,
            opened: 0,
            way: ActorWay::Usb,
            manners: Manners { asks: true, works_locked: false },
            program: Program::EMPTY,
            paired: None,
            speaks_ours: false,
            is_stopped: false,
            is_unanswered: false,
            outbox: Outbox::new(),
            is_ending: false,
            runs: None,
            writing: None,
            pending: [None; MOST_PENDING],
            taken: [None; MOST_TICKETS],
            mirrors: None,
            follows_lock: false,
            is_owed_lock: false,
            follows: None,
        }
    }

    pub fn is(&self, id: SessionId) -> bool {
        self.is_open && self.opened == id.opened
    }

    pub fn open(opened: u32, way: ActorWay, manners: Manners) -> Self {
        Self { is_open: true, opened, way, manners, ..Self::new() }
    }

    /// The person did not let it work while the device is locked.
    pub fn is_shut_out(&self, is_locked: bool) -> bool {
        is_locked && !self.manners.works_locked
    }

    /// Someone else can have its place.
    pub fn is_free(&self) -> bool {
        !self.is_open && self.taken.iter().all(Option::is_none)
    }

    /// What it asked for and is not over yet.
    pub fn tickets(&self) -> [Option<Ticket>; MOST_TICKETS] {
        let file = match self.writing {
            Some(Writing::Open { ticket, .. }) => Some(ticket),
            _ => None,
        };
        let [first, second, third, fourth] = self.pending;
        [file, self.runs.filter(|runs| Some(*runs) != file), first, second, third, fourth]
    }

    /// Something that does more than read is not over yet.
    pub fn is_acting(&self) -> bool {
        self.is_open && self.tickets().iter().flatten().any(|ticket| ticket.effect > Effect::Reads)
    }

    /// Nothing more comes of this one.
    pub fn finish(&mut self, ticket: Ticket) {
        self.runs.take_if(|runs| *runs == ticket);
        if let Some(place) = self.pending.iter_mut().find(|pending| **pending == Some(ticket)) {
            *place = None;
        }
        if let Some(Writing::Open { ticket: file, is_last }) = self.writing
            && file == ticket
        {
            self.writing = (!is_last).then_some(Writing::Over { command_id: ticket.command_id });
        }
    }

    /// Ends one before its time. Without an `answer` its program knows already.
    pub fn abandon(&mut self, ticket: Ticket, answer: Option<ProblemCode>) {
        self.finish(ticket);
        if let Some(place) = self.taken.iter_mut().find(|place| place.is_none()) {
            *place = Some(Taken { ticket, answer, is_told: false });
        }
    }

    /// One that ended before its time, and the hardware does not know it yet.
    pub fn next_abandoned(&mut self) -> Option<Ticket> {
        let place = self.taken.iter_mut().find(|place| place.is_some_and(|taken| !taken.is_told))?;
        let taken = place.as_mut()?;
        taken.is_told = true;
        let ticket = taken.ticket;
        place.take_if(|taken| taken.answer.is_none());
        Some(ticket)
    }

    /// Answers those that ended before their time. The hardware knows them by then.
    pub fn answer_abandoned(&mut self, explain: impl Fn(ProblemCode) -> Problem<'static>) -> Result<(), Full> {
        for index in 0..MOST_TICKETS {
            if let Some(Taken { ticket, answer: Some(code), .. }) = self.taken[index] {
                self.refuse(ticket.command_id, ticket.voice, explain(code))?;
                self.taken[index] = None;
            }
        }
        Ok(())
    }

    /// Its program is gone, so nobody hears an answer.
    pub fn close(&mut self) {
        self.is_open = false;
        for place in &mut self.taken {
            place.take_if(|taken| taken.is_told);
            if let Some(taken) = place {
                taken.answer = None;
            }
        }
    }

    /// An answer of the old protocol. With `has_next` there is more to come.
    pub fn say(
        &mut self,
        command_id: u32,
        command_status: CommandStatus,
        has_next: bool,
        content: SaidMainContent<'_>,
    ) -> Result<(), Full> {
        self.outbox.put(&SaidMain { command_id, command_status, has_next, content })
    }

    /// Why something did not go out. What does not fit when nothing waits never will.
    pub fn not_said(&self, _: Full) -> NotSaid {
        if self.outbox.is_empty() { NotSaid::TooLong } else { NotSaid::Full }
    }

    /// An answer that carries nothing.
    pub fn status(&mut self, command_id: u32, status: CommandStatus) -> Result<(), Full> {
        self.say(command_id, status, false, SaidMainContent::Empty)
    }

    pub fn reply(&mut self, command_id: u32, reply: Written<Reply<'_>>) -> Result<(), Full> {
        self.say(command_id, CommandStatus::Ok, false, SaidMainContent::Oxi(SaidMessage::Reply(reply)))
    }

    pub fn reply_kept(&mut self, command_id: u32, reply: Kept<'_>) -> Result<(), Full> {
        self.outbox.put(&KeptReply { command_id, reply })
    }

    /// The old protocol has few words for why not, so a program that knows ours gets those too.
    pub fn refuse(&mut self, command_id: u32, asked: Voice, problem: Problem<'_>) -> Result<(), Full> {
        let status = match asked {
            Voice::Ours => CommandStatus::Ok,
            Voice::Old(area) if self.speaks_ours => old_status(area, problem.code),
            Voice::Old(area) => return self.status(command_id, old_status(area, problem.code)),
        };
        self.say(
            command_id,
            status,
            false,
            SaidMainContent::Oxi(SaidMessage::Reply(Reply::Problem(problem).by::<Ours>())),
        )
    }
}

/// The message of a [`Reply`] that was written before.
struct KeptReply<'a> {
    command_id: u32,
    reply: Kept<'a>,
}

impl Write for KeptReply<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        struct Message<'a>(Kept<'a>);
        impl Write for Message<'_> {
            fn write(&self, to: &mut Writer<'_>) {
                // Its place in `Message` of `oxi.proto`.
                to.message(2, &self.0);
            }
        }
        to.number(1, u64::from(self.command_id));
        to.message(OXI, &Message(self.reply));
    }
}

/// How a request was said, and so how it is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Voice {
    Ours,
    Old(Area),
}

/// What an old program understands. It knows nothing of a pairing, so it hears that it has no access to its files, or that
/// the device has no time.
fn old_status(area: Area, code: ProblemCode) -> CommandStatus {
    match (code, area) {
        (ProblemCode::Unsupported, _) => CommandStatus::ErrorNotImplemented,
        (ProblemCode::Invalid, _) => CommandStatus::ErrorInvalidParameters,
        (ProblemCode::Busy, _) => CommandStatus::ErrorBusy,
        (_, Area::Storage | Area::Backup) => CommandStatus::ErrorStorageDenied,
        _ => CommandStatus::ErrorBusy,
    }
}
