// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal, waitqueue::WakerRegistration};
use embassy_time::{Duration, Instant};
use oxiflipper_hid::Name;
use oxiflipper_ports::bench::Holder as Known;

use crate::{GOODBYE, has_passed};

/// The name that the person knows somebody by, such as "oxi on laptop". Empty for a program that did not say one.
pub type Who = Name<48>;

/// Who uses the one cable, by name, and what the device has to be on it. A look at it never waits.
///
/// One task plays the roles, and asks for the [`next`](Self::next) one. That is the usual role, the command line, unless
/// somebody has a [`Claim`] with a role `R` of its own. Without a cable there is none at all, so that the chip can sleep.
///
/// Only the newest claim counts: the role before it is recalled, and nobody waits in a line.
///
/// Everybody who has a reference to it runs on one executor.
pub struct Users<R> {
    table: RefCell<Table<R>>,
    /// Somebody has to look whether the cable is still there.
    doubt: Signal<NoopRawMutex, ()>,
}

/// One time that a cable went in. The next time is another one, and it may lead to another computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plug(u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum User {
    /// At the computer, with the command line open.
    Program(Who),
    /// Something of the device, with a role of its own.
    Job(Who),
}

impl User {
    /// As one tells the person who has the cable.
    pub fn name(&self) -> Known {
        let (Self::Program(who) | Self::Job(who)) = self;
        Known::of(who.as_str())
    }
}

/// For whom somebody wants the cable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// What the person opens always gets it.
    Person,
    /// Gets it when nobody uses it.
    Program,
}

/// How the cable is, at a glance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// None while no cable is in.
    pub plug: Option<Plug>,
    /// The device is something on it.
    pub is_connected: bool,
    /// The computer knows as what, and is awake.
    pub is_seen: bool,
    /// Nobody uses it while only the command line is there and no program has it open, or while a role only stays for a
    /// moment longer.
    pub user: Option<User>,
}

/// How it goes with one [`Claim`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    NoCable,
    /// The role is not there yet, or the computer does not see it: it sleeps, or still finds out what this is.
    Waits,
    /// There is no memory for the role. It comes as soon as there is.
    NoRoom,
    Here,
    /// It ended by itself, such as a disk that the person ejected at the computer.
    Over,
    /// Somebody else has the cable, or it was given back.
    Lost,
}

struct Table<R> {
    /// How many times a cable went in.
    plugs: u32,
    has_cable: bool,
    is_closed: bool,
    claims: u32,
    /// The one with the newest claim, until it gives the cable back.
    holder: Option<Holder<R>>,
    /// What the device is now.
    on: Option<Act>,
    is_seen: bool,
    /// The program on the command line.
    guest: Option<Who>,
    /// The task that plays the roles, and so the roles too.
    player: WakerRegistration,
    /// Whoever has the newest claim.
    claimant: WakerRegistration,
}

struct Holder<R> {
    claim: u32,
    who: Who,
    role: R,
    /// Until when the role stays, although nobody uses it any more.
    until: Option<Instant>,
    is_over: bool,
    lacks_room: bool,
}

/// One time that the device is something.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Act {
    plug: u32,
    /// None for the usual role.
    claim: Option<u32>,
}

/// The cable with a role of one's own, until this is dropped or somebody else gets it.
pub struct Claim<'u, R: Copy> {
    users: &'u Users<R>,
    number: u32,
}

/// The device is this, until it is dropped.
pub struct Part<'u, R: Copy> {
    users: &'u Users<R>,
    act: Act,
    /// None for the usual one.
    pub role: Option<R>,
}

/// A program that has the command line open, until this is dropped.
pub struct Guest<'u, R: Copy>(&'u Users<R>);

impl<R: Copy> Default for Users<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Copy> Users<R> {
    pub const fn new() -> Self {
        let table = Table {
            plugs: 0,
            has_cable: false,
            is_closed: false,
            claims: 0,
            holder: None,
            on: None,
            is_seen: false,
            guest: None,
            player: WakerRegistration::new(),
            claimant: WakerRegistration::new(),
        };
        Self { table: RefCell::new(table), doubt: Signal::new() }
    }

    pub fn look(&self) -> Look {
        let table = self.table.borrow();
        let user = match &table.holder {
            Some(holder) => holder.is_used().then_some(User::Job(holder.who)),
            None => table.guest.map(User::Program),
        };
        Look {
            plug: table.has_cable.then_some(Plug(table.plugs)),
            is_connected: table.on.is_some(),
            is_seen: table.is_seen,
            user,
        }
    }

    /// Makes the device something else on the cable, at once or as soon as there is one. A program that asks while
    /// somebody uses the cable hears who.
    pub fn claim(&self, who: &str, by: By, role: R) -> Result<Claim<'_, R>, User> {
        let look = self.look();
        if by == By::Program
            && let Some(user) = look.user
        {
            return Err(user);
        }
        let number = self.change(|table| {
            table.claims = table.claims.wrapping_add(1);
            let (claim, who) = (table.claims, Name::new(who));
            table.holder = Some(Holder { claim, who, role, until: None, is_over: false, lacks_room: false });
            claim
        });
        if look.plug.is_none() {
            // The person may have put it in just now.
            self.doubt.signal(());
        }
        Ok(Claim { users: self, number })
    }

    /// What the charger says. When it does not answer, say that a cable is in: a role that nobody sees only takes
    /// energy, and a cable that does nothing is of no use to anyone.
    pub fn plugged(&self, is_in: bool) {
        self.change(|table| {
            if is_in && !table.has_cable {
                table.plugs = table.plugs.wrapping_add(1);
            }
            table.has_cable = is_in;
        });
    }

    /// Ends when somebody has to ask the charger at once. On the wires a cable that is out looks like a computer that
    /// sleeps, and one that comes back like a computer that wakes up.
    pub async fn doubted(&self) {
        self.doubt.wait().await;
    }

    /// Takes the usual role away while the device is locked, if the person did not allow it then. A role that somebody
    /// claimed goes on. The same again changes nothing.
    pub fn close(&self, is_closed: bool) {
        if self.table.borrow().is_closed != is_closed {
            self.change(|table| table.is_closed = is_closed);
        }
    }

    /// For a role that has the command line on one of its ports, which has to go when this ends.
    /// [`recalled`](Self::recalled) says nothing of it.
    pub async fn closed(&self) {
        self.until(|table| table.is_closed).await;
    }

    /// The same, for when that port may be back.
    pub async fn opened(&self) {
        self.until(|table| !table.is_closed).await;
    }

    /// For the role that is there: ends when it has to go. It has [`ENDS_WITHIN`](crate::ENDS_WITHIN) for its last words.
    pub async fn recalled(&self) {
        self.until(Table::is_over).await;
    }

    /// For the role that has the command line, alone or on one of its ports: ends when that has to go, and the program that
    /// is there had its time to say goodbye.
    pub async fn dismissed(&self) {
        self.guest_must_go().await;
        let until = Instant::now() + GOODBYE;
        poll_fn(|cx| match self.poll_until(cx, |table| table.guest.is_none()) {
            Poll::Pending if !has_passed(cx, until) => Poll::Pending,
            _ => Poll::Ready(()),
        })
        .await;
    }

    async fn guest_must_go(&self) {
        self.until(|table| table.is_closed || table.is_over()).await;
    }

    /// For the task that plays the roles: waits until the device has to be something. What it was before has to be gone.
    pub async fn next(&self) -> Part<'_, R> {
        loop {
            self.until(|table| table.wanted().is_some()).await;
            if let Some((act, role)) = { self.table.borrow().wanted() } {
                self.change(|table| table.on = Some(act));
                return Part { users: self, act, role };
            }
        }
    }

    /// For the role that is there: whether the computer knows it, and is awake.
    pub fn seen(&self, is_seen: bool) {
        if self.look().is_seen && !is_seen {
            self.doubt.signal(());
        }
        self.change(|table| table.is_seen = is_seen);
    }

    /// Whether there is memory for the role that has to be there, which comes as soon as there is.
    pub fn has_room(&self, has_room: bool) {
        self.change(|table| {
            let claim = table.on.and_then(|act| act.claim);
            if let Some(holder) = claim.and_then(|claim| table.holder(claim)) {
                holder.lacks_room = !has_room;
            }
        });
    }

    /// For the command line: a program opened it.
    pub fn guest(&self) -> Guest<'_, R> {
        self.change(|table| table.guest = Some(Name::EMPTY));
        Guest(self)
    }

    fn change<T>(&self, change: impl FnOnce(&mut Table<R>) -> T) -> T {
        let mut table = self.table.borrow_mut();
        let result = change(&mut table);
        table.player.wake();
        table.claimant.wake();
        result
    }

    async fn until(&self, is_so: fn(&Table<R>) -> bool) {
        poll_fn(|cx| self.poll_until(cx, is_so)).await;
    }

    /// Only one task can wait here, the one that plays the roles.
    fn poll_until(&self, cx: &mut Context<'_>, is_so: fn(&Table<R>) -> bool) -> Poll<()> {
        let stays_until = self.table.borrow().holder.as_ref().and_then(|holder| holder.until);
        if stays_until.is_some_and(|until| has_passed(cx, until)) {
            self.change(|table| table.holder = None);
        }
        let mut table = self.table.borrow_mut();
        if is_so(&table) {
            return Poll::Ready(());
        }
        table.player.register(cx.waker());
        Poll::Pending
    }
}

impl<R: Copy> Table<R> {
    fn wanted(&self) -> Option<(Act, Option<R>)> {
        let (claim, role) = match &self.holder {
            Some(holder) if !holder.is_over => (Some(holder.claim), Some(holder.role)),
            _ if self.is_closed => return None,
            _ => (None, None),
        };
        self.has_cable.then_some((Act { plug: self.plugs, claim }, role))
    }

    /// What is there has to go.
    fn is_over(&self) -> bool {
        self.wanted().map(|(act, _)| act) != self.on
    }

    fn holder(&mut self, claim: u32) -> Option<&mut Holder<R>> {
        self.holder.as_mut().filter(|holder| holder.claim == claim)
    }
}

impl<R> Holder<R> {
    fn is_used(&self) -> bool {
        self.until.is_none() && !self.is_over
    }
}

impl<R: Copy> Claim<'_, R> {
    pub fn state(&self) -> State {
        let table = self.users.table.borrow();
        match table.holder.as_ref().filter(|holder| holder.claim == self.number) {
            None => State::Lost,
            Some(holder) if holder.is_over => State::Over,
            Some(_) if !table.has_cable => State::NoCable,
            Some(holder) if holder.lacks_room => State::NoRoom,
            Some(_) if table.is_seen && table.on.is_some_and(|act| act.claim == Some(self.number)) => State::Here,
            Some(_) => State::Waits,
        }
    }

    /// Ready when it is not `known` any more. One can wait here at a time.
    pub fn poll_state(&self, context: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        let state = self.state();
        if Some(state) != known {
            return Poll::Ready(state);
        }
        self.wake_me(context);
        Poll::Pending
    }

    /// Once anything about the cable is another way.
    pub fn wake_me(&self, context: &Context<'_>) {
        self.users.table.borrow_mut().claimant.register(context.waker());
    }

    /// Nobody uses it any more. The role stays for this long, so that whoever [goes on](Self::goes_on) meanwhile finds
    /// the same computer. Anybody else gets the cable at once.
    pub fn stays(&self, long: Duration) {
        self.change(|holder| holder.until = Some(Instant::now() + long));
    }

    /// Somebody uses it again. When it is not there any more this is false, and takes a new claim.
    pub fn goes_on(&self) -> bool {
        self.change(|holder| holder.until = None);
        !matches!(self.state(), State::Lost | State::Over)
    }

    fn change(&self, change: impl FnOnce(&mut Holder<R>)) {
        self.users.change(|table| table.holder(self.number).map(change));
    }
}

impl<R: Copy> Drop for Claim<'_, R> {
    fn drop(&mut self) {
        self.users.change(|table| {
            if table.holder(self.number).is_some() {
                table.holder = None;
            }
        });
    }
}

impl<R: Copy> Part<'_, R> {
    /// It ended by itself, and does not come again.
    pub fn is_over(self) {
        self.users.change(|table| {
            if let Some(holder) = self.act.claim.and_then(|claim| table.holder(claim)) {
                holder.is_over = true;
            }
        });
    }
}

impl<R: Copy> Drop for Part<'_, R> {
    fn drop(&mut self) {
        self.users.change(|table| {
            table.on = None;
            table.is_seen = false;
        });
    }
}

impl<R: Copy> Guest<'_, R> {
    /// The program said who it is.
    pub fn is_called(&self, who: &str) {
        self.0.change(|table| table.guest = Some(Name::new(who)));
    }

    /// Ends when the program has to go, because somebody else gets the cable or the device is locked. It has
    /// [`GOODBYE`](crate::GOODBYE) to say so, and may be over sooner.
    pub async fn recalled(&self) {
        self.0.guest_must_go().await;
    }
}

impl<R: Copy> Drop for Guest<'_, R> {
    fn drop(&mut self) {
        self.0.change(|table| table.guest = None);
    }
}
