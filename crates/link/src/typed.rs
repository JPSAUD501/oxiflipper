// SPDX-License-Identifier: GPL-3.0-only

//! The same link, with what it asks for as values that have all of it, for a computer. It reads each message once more, by
//! the types that are made from the definitions.

use core::ops::{Deref, DerefMut};

use oxiflipper_protocol::{
    Write, Writer, Written,
    gui::{InputKey, ScreenFrame},
    oxi::{HeardMessage, JobFound, ProblemCode, Reply, Request},
    pb::{CommandStatus, HeardMain, HeardMainContent, SaidMainContent},
    read,
};

use crate::{Areas, End, Holds, MOST_PAIRINGS, NotSaid, Pairing, Question, Room, SessionId, Ticket, Todo, Who};

/// Something that a program asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked<'a> {
    /// In the words of every Flipper. Answer with [`Link::say`].
    Old(HeardMainContent<'a>),
    /// In ours, for whoever [knows it](Request::read_for) to read. Answer with [`Link::reply`].
    Ours(Request<'a>),
}

/// A [`Todo`] with what there is to know of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order<'a> {
    Do { ticket: Ticket, who: Who, asked: Asked<'a>, has_more: bool },
    Start { job: u32, who: Who, asked: Request<'a> },
    Stop { job: u32, code: ProblemCode },
    Abandon(Ticket),
    Ask(Question),
    AskNoMore,
    Release(InputKey),
    LeaveApp,
    Draw(ScreenFrame<'a>),
    EndDisplay,
    Close(SessionId),
}

/// Reads what a [`Link`](crate::Link) wants done as [`Order`]s. What one carries is only here until the next one, unless it
/// is kept.
#[derive(Default)]
pub struct Orders {
    /// Where the message of the last order is.
    given: Option<usize>,
    put_off: Option<(usize, Todo, Ticket, u32)>,
}

impl Orders {
    pub fn next<'l, const SESSIONS: usize>(
        &mut self,
        link: &'l mut crate::Link<'_, SESSIONS>,
        now: u64,
    ) -> Option<Order<'l>> {
        if let Some(place) = self.given.take() {
            link.answered(place);
        }
        let todo = link.next(now);
        self.order(link, link.state.at, todo, link.ticket(), link.number())
    }

    fn order<'l, const SESSIONS: usize>(
        &mut self,
        link: &'l crate::Link<'_, SESSIONS>,
        place: usize,
        todo: Todo,
        ticket: Ticket,
        number: u32,
    ) -> Option<Order<'l>> {
        self.given = matches!(todo, Todo::Do | Todo::Start | Todo::Draw).then_some(place);
        if self.given.is_some() {
            self.put_off = self.put_off.filter(|(other, ..)| *other != place);
        }
        let who = link.state.sessions[place].by.who;
        let letterbox = &link.inboxes[place];
        Some(match todo {
            Todo::Nothing => return None,
            Todo::Do => {
                let asked = asked(letterbox.inbox.message())?;
                Order::Do { ticket, who, asked, has_more: letterbox.values.has_next }
            }
            Todo::Start => {
                let Asked::Ours(asked) = asked(letterbox.inbox.message())? else { return None };
                Order::Start { job: number, who, asked }
            }
            Todo::Draw => {
                let Asked::Old(HeardMainContent::GuiScreenFrame(picture)) = asked(letterbox.inbox.message())? else {
                    return None;
                };
                Order::Draw(picture)
            }
            Todo::Stop(code) => Order::Stop { job: number, code },
            Todo::Abandon => Order::Abandon(ticket),
            Todo::Ask => Order::Ask(*link.question()),
            Todo::AskNoMore => Order::AskNoMore,
            Todo::Release(key) => Order::Release(key),
            Todo::LeaveApp => Order::LeaveApp,
            Todo::EndDisplay => Order::EndDisplay,
            Todo::Close => Order::Close(ticket.session),
        })
    }

    /// Leaves the request of this [`Order::Do`] where it is, for whoever takes a while with it.
    pub fn keep(&mut self, _: Ticket, _: bool) {
        self.given = None;
    }
}

/// Answers an old message. The link writes the number of the content by itself, and `SaidMainContent` knows its own.
pub fn say<const SESSIONS: usize>(
    link: &mut crate::Link<'_, SESSIONS>,
    ticket: Ticket,
    status: CommandStatus,
    content: SaidMainContent<'_>,
    has_more: bool,
) -> Result<(), NotSaid> {
    let mut bytes = [0; 2 * oxiflipper_protocol::LARGEST];
    let mut writer = Writer::new(&mut bytes);
    content.write(&mut writer);
    let Some(length) = writer.finish() else { return Err(NotSaid::TooLong) };
    let mut rest = &bytes[..length];
    let Ok((number, kind)) = oxiflipper_protocol::key(&mut rest) else { return Err(NotSaid::TooLong) };
    let Ok(message) = oxiflipper_protocol::value(&mut rest, kind).and_then(|value| value.bytes(usize::MAX)) else {
        return Err(NotSaid::TooLong);
    };
    link.say(ticket, status, number, &oxiflipper_protocol::Kept(message), has_more)
}

/// Answers a request of ours. What the link knows better of a status is filled in here.
pub fn reply<const SESSIONS: usize>(
    link: &mut crate::Link<'_, SESSIONS>,
    ticket: Ticket,
    mut reply: Written<Reply<'_>>,
) -> Result<(), NotSaid> {
    if let Reply::Status(status) = reply.message {
        reply.message = Reply::Status(link.state.status(ticket, status));
    }
    link.reply(ticket, &reply)
}

/// A [`Link`](crate::Link) with its [`Orders`].
pub struct Link<'a, const SESSIONS: usize> {
    link: crate::Link<'a, SESSIONS>,
    orders: Orders,
}

impl<'a, const SESSIONS: usize> Deref for Link<'a, SESSIONS> {
    type Target = crate::Link<'a, SESSIONS>;

    fn deref(&self) -> &Self::Target {
        &self.link
    }
}

impl<const SESSIONS: usize> DerefMut for Link<'_, SESSIONS> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.link
    }
}

impl<'a, const SESSIONS: usize> Link<'a, SESSIONS> {
    pub fn new(
        room: &'a mut Room<SESSIONS>,
        areas: Areas,
        pairings: [Option<Pairing>; MOST_PAIRINGS],
        boot: u32,
    ) -> Self {
        Self { link: crate::Link::new(room, areas, pairings, boot), orders: Orders::default() }
    }

    pub fn next(&mut self, now: u64) -> Option<Order<'_>> {
        self.orders.next(&mut self.link, now)
    }

    /// The order that [`Link::next`] just gave cannot be done yet, because the code for it comes from the card first. Its
    /// message stays here until [`Link::again`] gives it once more.
    pub fn put_off(&mut self) {
        let Self { link, orders } = self;
        let (todo, ticket) = match orders.given.take().map(|place| link.state.sessions[place].holds) {
            Some(Holds::Job(_)) => (Todo::Start, link.ticket()),
            Some(Holds::Request(_)) => (Todo::Do, link.ticket()),
            _ => return,
        };
        orders.put_off = Some((link.state.at, todo, ticket, link.number()));
    }

    /// The order that was put off, as it was. None when nobody waits for it any more.
    pub fn again(&mut self) -> Option<Order<'_>> {
        let (place, todo, ticket, number) = self.orders.put_off.take()?;
        let holds = self.link.state.sessions[place].holds;
        if holds == Holds::Nothing || !self.link.state.still_holds(place) {
            return None;
        }
        self.orders.order(&self.link, place, todo, ticket, number)
    }

    pub fn keep(&mut self, ticket: Ticket, has_more: bool) {
        self.orders.keep(ticket, has_more);
    }

    pub fn kept(&self, place: usize) -> Option<(Ticket, Asked<'_>, bool)> {
        let (ticket, _, has_more) = self.link.kept(place)?;
        Some((ticket, asked(self.link.inboxes[place].inbox.message())?, has_more))
    }

    pub fn say(
        &mut self,
        ticket: Ticket,
        status: CommandStatus,
        content: SaidMainContent<'_>,
        has_more: bool,
    ) -> Result<(), NotSaid> {
        say(&mut self.link, ticket, status, content, has_more)
    }

    pub fn reply(&mut self, ticket: Ticket, reply: Written<Reply<'_>>) -> Result<(), NotSaid> {
        self::reply(&mut self.link, ticket, reply)
    }

    pub fn end(&mut self, job: u32, end: End, found: Written<JobFound<'_>>) {
        self.link.end(job, end, &found);
    }

    pub fn show_picture(&mut self, picture: ScreenFrame<'_>) {
        self.link.show_picture(&picture);
    }

    pub fn acting(&self) -> Option<Who> {
        self.link.acting().copied()
    }
}

fn asked(message: &[u8]) -> Option<Asked<'_>> {
    let mut main = HeardMain::default();
    read(message, &mut main).ok()?;
    Some(match main.content {
        HeardMainContent::Oxi(HeardMessage::Request(request)) => Asked::Ours(request),
        content => Asked::Old(content),
    })
}
