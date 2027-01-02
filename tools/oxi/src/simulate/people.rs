// SPDX-License-Identifier: GPL-3.0-only

//! Who the simulated device let in, as the area of the connection sees them: the programs that are paired.

use std::{
    cell::RefCell,
    pin::pin,
    task::{Context, Poll, Waker},
};

use oxiflipper_area_connection::{self as connection, Work};
use oxiflipper_design::Text;
use oxiflipper_link::{Link, NotSaid, Program, Ticket, typed};
use oxiflipper_ports::{
    Clock, Deed, LinkTrouble, LinkWay, Links, PEER_NAME, Peer, PeerKind, Permit, Stack, StackKind, StackVersion, Which,
};
use oxiflipper_protocol::{
    Everyone,
    oxi::{ProblemCode, Reply},
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::Ending;

use super::device::SESSIONS;

/// When all of them were here last, as this device has no calendar.
const TODAY: Stamp = Stamp { year: 2027, month: 1, day: 1, hour: 12, minute: 0, second: 0 };

pub struct People<'a> {
    link: RefCell<&'a mut Link<'static, SESSIONS>>,
    /// In milliseconds, by the clock of the simulated device.
    now: u64,
}

impl<'a> People<'a> {
    pub const fn new(link: &'a mut Link<'static, SESSIONS>, now: u64) -> Self {
        Self { link: RefCell::new(link), now }
    }

    /// Answers "connection.list".
    pub fn list(&self, ticket: Ticket, first: u32) -> Result<(), NotSaid> {
        connection::list(self, first, |result| {
            typed::reply(&mut self.link.borrow_mut(), ticket, Reply::ConnectionList(*result).by::<Everyone>())
        })
    }

    /// Does what the person said yes to. Nothing here takes time.
    pub fn work(&self, work: &Work, permit: Option<&dyn Permit>) -> Ending {
        let work = pin!(connection::work(work, permit, self, self, async |_| {}));
        match work.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(ending) => ending,
            Poll::Pending => Ending::Failed(ProblemCode::Failed),
        }
    }
}

impl Clock for People<'_> {
    fn now(&self) -> u64 {
        self.now
    }

    fn date(&self) -> Stamp {
        TODAY
    }

    fn poll_until(&self, _: &mut Context<'_>, _: u64) -> Poll<()> {
        Poll::Pending
    }
}

impl Links for People<'_> {
    fn stack(&self) -> Stack {
        let needed = StackVersion { major: 1, minor: 20, patch: 0, kind: StackKind::Light };
        Stack { found: None, needed, is_fit: false }
    }

    fn peer(&self, at: usize) -> Option<Peer> {
        let link = self.link.borrow();
        let mut paired = link.pairings().iter().zip(1..).filter_map(|(pairing, id)| Some((pairing.as_ref()?, id)));
        let (pairing, id) = paired.nth(at)?;
        Some(Peer {
            id,
            name: Text::<PEER_NAME>::of(pairing.program.as_str()),
            kind: PeerKind::Program,
            way: LinkWay::Cable,
            is_here: link.is_here(&pairing.program),
            seen: TODAY,
        })
    }

    fn poll_changed(&self, _: &mut Context<'_>, seen: u32) -> Poll<u32> {
        if seen == 0 { Poll::Ready(1) } else { Poll::Pending }
    }

    fn ask_again(&self) {}

    fn poll_deed(&self, _: &mut Context<'_>, _: Option<&str>, _: usize, _: &mut dyn FnMut(Deed)) -> Poll<usize> {
        Poll::Ready(0)
    }

    fn poll_forget(&self, _: &mut Context<'_>, which: Which, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        let mut link = self.link.borrow_mut();
        let is_it = |id| which == Which::All || which == Which::One(id);
        let programs: Vec<Program> = { link.pairings().iter().zip(1..) }
            .filter_map(|(pairing, id)| pairing.filter(|_| is_it(id)).map(|pairing| pairing.program))
            .collect();
        programs.iter().for_each(|program| link.forget(program));
        Poll::Ready(if programs.is_empty() { Err(LinkTrouble::NotFound) } else { Ok(()) })
    }

    fn poll_free(&self, _: &mut Context<'_>, _: &str, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        self.link.borrow_mut().stop(self.now);
        Poll::Ready(Ok(()))
    }
}
