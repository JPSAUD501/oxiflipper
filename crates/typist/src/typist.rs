// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::{pending, poll_fn},
    mem,
    task::{Context, Poll},
};

use embassy_futures::select::{Either3, Either4, select, select3, select4};
use embassy_sync::waitqueue::MultiWakerRegistration;
use embassy_time::{Instant, Timer};
use oxiflipper_bluetooth::Address;
use oxiflipper_hid::{Lamps, Name, Report, UsbIdentity};
use oxiflipper_ports::{
    Gone, Keyboard, Me, NotReady,
    computer::{self, Asker, Computer, Down, Role, State, Way},
};

use crate::{Owner, Standing, Ways, What, Wire, desk::Desk, wire::let_go};

/// How many can wait for something here at once. When there are more, all of them look again.
const WAITING: usize = 6;

/// The one keyboard. Everybody who has a reference to it runs on one executor.
///
/// It needs [`run`](Self::run), and a [`serve`](Self::serve) for each way.
pub struct Typist<W> {
    inner: RefCell<Inner<W>>,
    bell: RefCell<MultiWakerRegistration<WAITING>>,
}

struct Inner<W> {
    desk: Desk,
    ways: W,
}

/// A computer listens, for as long as this is there.
struct Arrival<'t, W> {
    typist: &'t Typist<W>,
    turn: u32,
}

impl<W> Typist<W> {
    /// The address and the name are the device's own. Those of the keyboard come from them.
    pub fn new(ways: W, address: Address, name: Name<19>) -> Self {
        let desk = Desk::new(address, name);
        Self { inner: RefCell::new(Inner { desk, ways }), bell: RefCell::new(MultiWakerRegistration::new()) }
    }

    /// The device's own name. A keyboard that is on already keeps the one that it has.
    pub fn set_name(&self, name: Name<19>) {
        self.inner.borrow_mut().desk.set_name(name);
    }

    /// Who the computer sees on the cable when a remote asks for the identity of BadUSB, from the next one on.
    pub fn set_badusb(&self, identity: UsbIdentity) {
        self.inner.borrow_mut().desk.set_badusb(identity);
    }

    /// For what the ways need once the keyboard is where it stays.
    pub fn change_ways<T>(&self, change: impl FnOnce(&mut W) -> T) -> T {
        change(&mut self.inner.borrow_mut().ways)
    }

    /// For whoever plays the turns: which one it is now, if the keyboard is on a way.
    pub fn turn(&self) -> Option<(u32, What)> {
        let desk = &self.inner.borrow().desk;
        desk.what().map(|what| (desk.turn(), what))
    }

    /// The next turn on this way, or the one that there is.
    pub async fn turn_on(&self, way: Way) -> u32 {
        self.until(|desk| desk.what().filter(|what| what.way() == way).map(|_| desk.turn())).await
    }

    /// Waits until it is this, or until it is not.
    pub async fn stands(&self, standing: Standing, is_so: bool) {
        self.until(|desk| ((desk.standing() == standing) == is_so).then_some(())).await;
    }

    async fn turned(&self, turn: u32) {
        self.until(|desk| (desk.turn() != turn).then_some(())).await;
    }

    /// Carries what is typed for as long as this turn lasts. When that is over, it lets go of all keys and ends. It can be
    /// dropped anywhere, such as when the cable is out, and begun again for the same turn.
    pub async fn serve(&self, turn: u32, wire: &mut impl Wire) {
        loop {
            // The turn comes first: after it the wire is for somebody else.
            if let Either3::First(()) = select3(self.turned(turn), wire.here(), self.wakes(turn, wire)).await {
                return;
            }
            // Keys may still be down there from before it went away.
            if let Err(Gone) = let_go(wire).await {
                self.change(|desk| desk.sleeps(turn, wire.is_asleep()));
                continue;
            }
            let arrival = Arrival::new(self, turn);
            if let Err(Gone) = self.carry(turn, wire).await {
                drop(arrival);
                self.change(|desk| desk.sleeps(turn, wire.is_asleep()));
                continue;
            }
            _ = self.end(turn, wire).await;
            drop(arrival);
            return;
        }
    }

    /// Wakes the computer each time that somebody asks for it. It is never over.
    async fn wakes(&self, turn: u32, wire: &impl Wire) {
        loop {
            self.until(|desk| desk.has_to_wake(turn).then_some(())).await;
            wire.wake().await;
        }
    }

    async fn carry(&self, turn: u32, wire: &mut impl Wire) -> Result<(), Gone> {
        let mut lamps = None;
        loop {
            let next = select4(self.turned(turn), wire.gone(), self.next(turn), wire.lamps(lamps)).await;
            match next {
                Either4::First(()) => return Ok(()),
                Either4::Second(()) => return Err(Gone),
                Either4::Third(report) => {
                    wire.send(report).await?;
                    self.change(|desk| desk.sent(turn));
                }
                Either4::Fourth(now) => {
                    lamps = Some(now);
                    self.change(|desk| desk.lit(turn, now));
                }
            }
        }
    }

    async fn end(&self, turn: u32, wire: &mut impl Wire) -> Result<(), Gone> {
        let last = self.inner.borrow_mut().desk.next(turn);
        if let Some(report) = last {
            wire.send(report).await?;
        }
        let_go(wire).await?;
        wire.settle().await;
        Ok(())
    }

    async fn next(&self, turn: u32) -> Report {
        self.until(|desk| desk.next(turn)).await
    }

    async fn until<T>(&self, mut look: impl FnMut(&mut Desk) -> Option<T>) -> T {
        poll_fn(|cx| self.poll(cx, |inner| look(&mut inner.desk))).await
    }

    fn poll<T>(&self, cx: &Context<'_>, look: impl FnOnce(&mut Inner<W>) -> Option<T>) -> Poll<T> {
        if let Some(found) = look(&mut self.inner.borrow_mut()) {
            return Poll::Ready(found);
        }
        self.bell.borrow_mut().register(cx.waker());
        Poll::Pending
    }

    fn change<T>(&self, change: impl FnOnce(&mut Desk) -> T) -> T {
        self.change_all(|inner| change(&mut inner.desk))
    }

    fn change_all<T>(&self, change: impl FnOnce(&mut Inner<W>) -> T) -> T {
        let result = change(&mut self.inner.borrow_mut());
        self.bell.borrow_mut().wake();
        result
    }
}

impl<W: Ways> Typist<W> {
    /// Lets go and leaves in time, and looks after the ways, for as long as the device is on.
    pub async fn run(&self) -> ! {
        loop {
            let (is_other, deadline, standing) = {
                let Inner { desk, ways } = &mut *self.inner.borrow_mut();
                let is_other = desk.settle(ways, now());
                (is_other, desk.deadline(now()), desk.standing())
            };
            if is_other {
                self.bell.borrow_mut().wake();
            }
            let time = async {
                match deadline {
                    Some(at) => Timer::at(Instant::from_millis(at)).await,
                    None => pending().await,
                }
            };
            let mut is_first = true;
            let news = poll_fn(|cx| {
                self.bell.borrow_mut().register(cx.waker());
                let changed = self.inner.borrow().ways.poll_changed(cx, standing);
                if mem::take(&mut is_first) { changed } else { Poll::Ready(()) }
            });
            select(news, time).await;
        }
    }
}

impl<'t, W> Arrival<'t, W> {
    fn new(typist: &'t Typist<W>, turn: u32) -> Self {
        typist.change(|desk| desk.arrived(turn, now()));
        Self { typist, turn }
    }
}

impl<W> Drop for Arrival<'_, W> {
    fn drop(&mut self) {
        self.typist.change(|desk| desk.departed(self.turn));
    }
}

impl<W: Ways> Keyboard for &Typist<W> {
    fn begin(&mut self, me: &Me, takes_over: bool) -> Result<(), NotReady> {
        self.change_all(|Inner { desk, ways }| desk.begin(ways, me, takes_over, now()))
    }

    fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        self.poll(cx, |inner| inner.desk.new_computer(known))
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        let was_asked = self.inner.borrow().desk.is_asked();
        let sent = self.poll(cx, |inner| inner.desk.send_for_script(report));
        if self.inner.borrow().desk.is_asked() && !was_asked {
            self.bell.borrow_mut().wake();
        }
        sent.map(|is_out| if is_out { Ok(()) } else { Err(Gone) })
    }

    fn called(&self) -> Name<19> {
        self.inner.borrow().desk.script_is_called()
    }

    fn lamps(&self) -> Option<Lamps> {
        self.inner.borrow().desk.script_lamps()
    }

    fn rest(&mut self) {
        self.change_all(|Inner { desk, ways }| desk.rest_script(ways, now()));
    }
}

impl<W: Ways> Computer for Typist<W> {
    fn join(&self, role: &Role, by: Asker) {
        self.change_all(|Inner { desk, ways }| desk.join(ways, role, by, now()));
    }

    fn now(&self) -> Option<State> {
        let inner = self.inner.borrow();
        inner.desk.state(&inner.ways)
    }

    fn poll_state(&self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        self.poll(cx, |Inner { desk, ways }| desk.state(ways).filter(|state| Some(*state) != known))
    }

    fn poll_send(&self, cx: &mut Context<'_>, report: Report) -> Poll<Result<(), computer::Gone>> {
        let sent = self.poll(cx, |Inner { desk, .. }| {
            if desk.here_for(Owner::Remote).is_none() {
                return Some(Err(computer::Gone));
            }
            desk.put(report).then_some(Ok(()))
        });
        if let Poll::Ready(Ok(())) = sent {
            self.bell.borrow_mut().wake();
        }
        sent
    }

    fn wake(&self) {
        self.change(Desk::wake);
    }

    fn down(&self) -> Down {
        self.inner.borrow().desk.remote_has_down()
    }

    fn rest(&self) {
        self.change_all(|Inner { desk, ways }| desk.rest_remote(ways, now()));
    }

    fn called(&self, name: &str) -> Name<19> {
        self.inner.borrow().desk.remote_is_called(name)
    }
}

fn now() -> u64 {
    Instant::now().as_millis()
}
