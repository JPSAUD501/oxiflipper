// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::{
    Full, Outbox,
    oxi::{ActorWay, ProblemCode, Reply, SaidMessage},
    pb::{CommandStatus, SaidMain, SaidMainContent},
};

use crate::{
    Manners, SessionId, Ticket,
    catalog::Area,
    pairings::{Paired, Program},
    problem,
};

/// How many requests of ours can wait for their answers in one session.
const MOST_PENDING: usize = 4;

/// A program at the other end of a link, from the first byte to the last.
pub(crate) struct Session {
    pub is_open: bool,
    pub opened: u32,
    pub way: ActorWay,
    pub manners: Manners,
    /// What it says that it is.
    pub program: Program,
    pub paired: Option<Paired>,
    /// The person stopped it.
    pub is_held: bool,
    /// The person did not answer whether it may act.
    pub is_unanswered: bool,
    pub outbox: Outbox,
    /// It gets what waits, and then it ends.
    pub is_ending: bool,
    /// The old message that is being done. The next one waits, as its program expects.
    pub runs: Option<Ticket>,
    pub writing: Option<Writing>,
    pub pending: [Option<Ticket>; MOST_PENDING],
    /// Something that nobody waits for any more, and the hardware does not know yet.
    pub abandoned: Option<Ticket>,
    /// The keys that it holds, one bit for each.
    pub keys: u8,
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
pub(crate) struct Writing {
    pub ticket: Ticket,
    /// The part that came last says that there is no other.
    pub is_last: bool,
    /// It was answered before its end, as it failed. What still comes is of no use.
    pub is_over: bool,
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
            is_held: false,
            is_unanswered: false,
            outbox: Outbox::new(),
            is_ending: false,
            runs: None,
            writing: None,
            pending: [None; MOST_PENDING],
            abandoned: None,
            keys: 0,
            mirrors: None,
            follows_lock: false,
            is_owed_lock: false,
            follows: None,
        }
    }

    pub fn is(&self, id: SessionId) -> bool {
        self.is_open && self.opened == id.opened
    }

    /// Something that does more than read is not over yet.
    pub fn is_acting(&self) -> bool {
        let writing = self.writing.filter(|writing| !writing.is_over).map(|writing| writing.ticket);
        let mut tickets = self.pending.iter().chain([&self.runs, &writing]).flatten();
        self.is_open && tickets.any(|ticket| ticket.entry != 0)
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

    /// An answer that carries nothing.
    pub fn status(&mut self, command_id: u32, status: CommandStatus) -> Result<(), Full> {
        self.say(command_id, status, false, SaidMainContent::Empty)
    }

    pub fn reply(&mut self, command_id: u32, reply: Reply<'_>) -> Result<(), Full> {
        self.say(command_id, CommandStatus::Ok, false, SaidMainContent::Oxi(SaidMessage::Reply(reply)))
    }

    pub fn refuse(&mut self, command_id: u32, asked: Voice, code: ProblemCode) -> Result<(), Full> {
        match asked {
            Voice::Ours => self.reply(command_id, Reply::Problem(problem(code))),
            Voice::Old(area) => self.status(command_id, old_status(area, code)),
        }
    }
}

/// How a request was said, and so how it is refused.
#[derive(Clone, Copy)]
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
