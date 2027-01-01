// SPDX-License-Identifier: GPL-3.0-only

//! The job's side of the adapter: it asks for the pins and the cable, and hears what goes through.

use core::task::{Context, Poll, ready};

use embassy_time::{Duration, Instant};
use oxiflipper_bridge::Lost;
use oxiflipper_header::Parts;
use oxiflipper_ports::{Bridge, BridgeNews, Computer, Holder, SerialBridge, Taken};
use oxiflipper_usb::{By, State, User};

use super::{Between, Work, lines, needs};
use crate::{
    header::{
        owner::{Ask, Loan, Wish},
        serial::AWAY,
    },
    platform::cable::{Claim, Role},
};

/// For whoever wants the pins or the cable meanwhile. It is what every tool calls it, in both languages.
const NAME: &str = "USB-UART";

/// How long the computer goes on seeing the adapter after its job, so that one with another setting finds the program at
/// the computer still there. Whoever wants the cable has it at once.
const STAYS: Duration = Duration::from_secs(1);

/// The port of a job that is the adapter.
pub struct Wired {
    between: &'static Between,
    /// The same, as the cable has it.
    role: &'static dyn Role,
    how: Option<Bridge>,
    has: Has,
    /// It stays for a moment after a job.
    claim: Option<Claim<'static>>,
    told: Option<Computer>,
}

enum Has {
    Nothing,
    /// Somebody else has the pins or the cable. Asks again then.
    Away(Instant),
    Comes(Wish),
    Pins(Loan),
}

impl Wired {
    pub const fn new(between: &'static Between, role: &'static dyn Role) -> Self {
        Self { between, role, how: None, has: Has::Nothing, claim: None, told: None }
    }

    /// Since the job began, for each direction.
    pub fn lost(&self) -> Lost {
        self.between.tally.lost()
    }

    /// Asks for both, or changes nothing for whoever has one of them.
    fn take(&mut self, how: &Bridge, takes_over: bool) -> Result<(), Taken> {
        let Between { users, is_second, .. } = self.between;
        if !takes_over && let Some(user) = users.look().user {
            return Err(on_the_cable(user));
        }
        let pins = lines(how).into_iter().flatten().fold(needs(how), |parts, pin| parts.and(Parts::pin(pin)));
        // The drivers keep the chip awake while they are on, so without a cable it may sleep.
        let wish = Ask::new(NAME, pins).taking_over(takes_over).asleep().lend()?;
        let is_the_same = is_second.replace(how.is_second) == how.is_second;
        if !(is_the_same && self.claim.as_ref().is_some_and(Claim::goes_on)) {
            let by = if takes_over { By::Person } else { By::Program };
            self.claim = Some(users.claim(NAME, by, self.role).map_err(on_the_cable)?);
        }
        self.has = Has::Comes(wish);
        Ok(())
    }

    /// Gives both back, and asks for them again in a while.
    fn lose(&mut self) {
        self.between.give(None);
        self.claim = None;
        self.has = Has::Away(Instant::now() + AWAY);
    }

    /// Ready with how it is once both are there or on their way. Until then the waker hears when to look again.
    fn poll_both(&mut self, cx: &mut Context<'_>) -> Poll<Computer> {
        loop {
            match &mut self.has {
                Has::Nothing => return Poll::Pending,
                Has::Away(until) => {
                    let Some(how) = self.how.filter(|_| Instant::now() >= *until) else {
                        embassy_time_driver::schedule_wake(until.as_ticks(), cx.waker());
                        return Poll::Pending;
                    };
                    if self.take(&how, false).is_err() {
                        self.has = Has::Away(Instant::now() + AWAY);
                    }
                }
                Has::Comes(wish) => match (wish.look(Some(cx.waker())), self.how) {
                    (Poll::Ready(Ok(loan)), Some(how)) => {
                        self.between.give(Some(Work { how, header: *loan }));
                        self.has = Has::Pins(loan);
                    }
                    (Poll::Ready(_), _) => self.lose(),
                    (Poll::Pending, _) => break,
                },
                Has::Pins(loan) => {
                    if loan.look(Some(cx.waker())).is_pending() {
                        break;
                    }
                    self.lose();
                }
            }
        }
        let state = self.claim.as_ref().map_or(State::Lost, Claim::state);
        match state {
            State::NoCable => Poll::Ready(Computer::Unplugged),
            State::Here => Poll::Ready(self.between.tally.computer()),
            State::Waits | State::NoRoom => Poll::Ready(Computer::Closed),
            State::Over | State::Lost => {
                self.lose();
                self.poll_both(cx)
            }
        }
    }
}

fn on_the_cable(user: User) -> Taken {
    let (User::Program(who) | User::Job(who)) = user;
    Taken { by: Holder::of(who.as_str()), is_cable: true }
}

impl SerialBridge for Wired {
    fn begin(&mut self, how: &Bridge, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        self.take(how, takes_over)?;
        (self.how, self.told) = (Some(*how), None);
        self.between.tally.starts_over();
        Ok(())
    }

    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<BridgeNews> {
        if self.how.is_none() {
            return Poll::Pending;
        }
        // While somebody else has one of the two, this is as an adapter that nobody plugged in.
        let now = match self.poll_both(cx) {
            Poll::Ready(computer) => computer,
            Poll::Pending => Computer::Unplugged,
        };
        if self.told != Some(now) {
            self.told = Some(now);
            return Poll::Ready(BridgeNews::Computer(now));
        }
        if let Some(claim) = &self.claim {
            // Only for its waker: what it says now was told above.
            _ = claim.poll_state(cx, Some(claim.state()));
        }
        let passed = self.between.tally.passed(cx.waker());
        Poll::Ready(BridgeNews::Passed(ready!(passed.map_or(Poll::Pending, Poll::Ready))))
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        self.between.own.poll_say(cx, bytes)
    }

    fn rest(&mut self) {
        if self.how.take().is_none() {
            return;
        }
        // The pins are free as soon as the role let go of them, and that is the next thing it does.
        self.between.give(None);
        self.has = Has::Nothing;
        if let Some(claim) = &self.claim {
            claim.stays(STAYS);
        }
    }
}

impl Drop for Wired {
    fn drop(&mut self) {
        self.between.give(None);
    }
}
