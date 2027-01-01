// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    pin::Pin,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant};
use oxiflipper_design::Text;
use oxiflipper_hid::{DiskIdentity, Name, UsbIdentity};
use oxiflipper_ports::{
    Path, WakerSlot,
    disk::{self, End, Image, Passed},
};
use oxiflipper_storage::Error;

use crate::{
    By, Claim, Disk, DiskNumber, Ended, State, User, Users,
    disk::{BLOCK, Blocks},
    has_passed,
};

/// How often to look whether the card is still there. The one who has the card notices it as often.
const LOOK: Duration = Duration::from_millis(200);
/// How long the computer has to hear that a block failed, before the disk goes away.
const FAREWELL: Duration = Duration::from_millis(100);
/// After so much silence the computer is done with what it was writing. Between two commands of one file it takes a few
/// milliseconds.
const QUIET: Duration = Duration::from_millis(100);

/// The file that is lent, as whoever has the card gives it. A read or a write that gives [`Error::Gone`] or
/// [`Error::Changed`] was the last one: any other error is only of its blocks.
#[expect(async_fn_in_trait, reason = "the device has one executor, so no future has to cross to another thread")]
pub trait ImageFile {
    fn size(&self) -> u64;
    /// It says so itself.
    fn is_read_only(&self) -> bool;
    async fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, Error>;
    /// Afterwards it is on the card.
    async fn write(&mut self, at: u64, bytes: &[u8]) -> Result<(), Error>;
}

/// What whoever lends a file and the role of the disk say to each other. There is one, for as long as the device is on.
#[derive(Default)]
pub struct Loans {
    table: RefCell<Table>,
    /// Whoever lends the file.
    waker: WakerSlot,
}

#[derive(Default)]
struct Table {
    /// None when nobody lends anything any more.
    wish: Option<Wish>,
    number: u32,
    /// The role may still have the file.
    is_out: bool,
    /// The computer had it once.
    was_here: bool,
    passed: Passed,
    end: Option<End>,
}

#[derive(Clone)]
struct Wish {
    path: Text<{ Path::LONGEST }>,
    is_read_only: bool,
    identity: Option<DiskIdentity>,
}

/// One time that the device is the disk, for the role. It has to outlive the file, because whoever lent it hears from the
/// end of this that the file is back.
pub struct Loan<'l> {
    loans: &'l Loans,
    number: u32,
    wish: Wish,
}

/// The port of whoever lends a file. The role is the one that takes it from the [`Loans`].
pub struct Lender<'u, R: Copy> {
    users: &'u Users<R>,
    role: R,
    loans: &'u Loans,
    claim: Option<Claim<'u, R>>,
    /// Which of all the wishes was the last one of this. None had 0.
    number: u32,
}

impl Loans {
    pub const fn new() -> Self {
        let passed = Passed { read: 0, written: 0 };
        let table = Table { wish: None, number: 0, is_out: false, was_here: false, passed, end: None };
        Self { table: RefCell::new(table), waker: WakerSlot::new() }
    }

    /// For the role, before anything else. None when there is nothing to be a disk of any more: whoever lent it changed
    /// their mind, or the computer had it and the cable came out.
    pub fn take(&self) -> Option<Loan<'_>> {
        let mut table = self.table.borrow_mut();
        let wish = table.wish.clone()?;
        if table.was_here {
            table.end.get_or_insert(End::Unplugged);
            self.waker.wake();
            return None;
        }
        table.is_out = true;
        Some(Loan { loans: self, number: table.number, wish })
    }
}

impl Loan<'_> {
    pub fn path(&self) -> &str {
        self.wish.path.as_str()
    }

    /// Who the disk is, and its number. The name is the Flipper's.
    pub fn identity(&self, name: Option<&str>) -> (DiskIdentity, DiskNumber) {
        let Some(identity) = self.wish.identity else {
            let own = DiskIdentity::default();
            let usb = UsbIdentity { name: name.map_or(own.usb.name, Name::new), ..own.usb };
            return (DiskIdentity { usb, ..own }, Name::new(stem(self.path())));
        };
        let mut number = Name::new(identity.serial.as_str());
        if number.is_empty() {
            number.push("flip_");
            number.push(name.unwrap_or_default());
        }
        (identity, number)
    }

    /// The file, if it can be a disk. Otherwise this says why not, and it is over.
    pub fn opened<F: ImageFile>(&self, file: Result<F, Error>) -> Option<F> {
        let end = match file {
            Ok(file) if file.size() >= BLOCK as u64 => return Some(file),
            Ok(_) => End::Empty,
            Err(error) => End::File(error),
        };
        self.change(|table| table.end = Some(end));
        None
    }

    /// Lets the computer have the file until it is over. That can be before the cable is somebody else's: then
    /// `is_recalled` ends, and what the computer was writing still arrives. The buffer is as for [`Disk::serve`].
    pub async fn serve(
        &self,
        disk: &mut Disk<'_>,
        file: &mut impl ImageFile,
        is_there: &dyn Fn() -> bool,
        buffer: &mut [u8],
        mut is_recalled: Pin<&mut dyn Future<Output = ()>>,
    ) {
        let (fault, last_use) = (Cell::new(None), Cell::new(Some(Instant::now())));
        let is_read_only = self.wish.is_read_only || file.is_read_only();
        let line = disk.line();
        let mut door = Door { loan: self, file, is_read_only, fault: &fault, last_use: &last_use };
        let serving = async {
            loop {
                line.here().await;
                self.change(|table| table.was_here = true);
                // A computer that sleeps has the disk again when it wakes.
                if disk.serve(&mut door, buffer).await == Ended::Ejected {
                    return End::Ejected;
                }
                last_use.set(Some(Instant::now()));
            }
        };
        let (mut has_to_end, mut leaves_at) = (false, None);
        let watching = poll_fn(|cx| {
            let now = Instant::now();
            has_to_end = has_to_end || is_recalled.as_mut().poll(cx).is_ready();
            if has_to_end && last_use.get().is_some_and(|last| has_passed(cx, last + QUIET)) {
                return Poll::Ready(None);
            }
            if leaves_at.is_none() && (fault.get().is_some() || !is_there()) {
                leaves_at = Some(now + FAREWELL);
            }
            match leaves_at {
                Some(at) if has_passed(cx, at) => Poll::Ready(Some(End::File(fault.get().unwrap_or(Error::Gone)))),
                Some(_) => Poll::Pending,
                // It is looked at again then.
                None => {
                    has_passed(cx, now + LOOK);
                    Poll::Pending
                }
            }
        });
        // In this order the one that watches knows what was just done.
        let end = match select(serving, watching).await {
            Either::First(end) => Some(end),
            Either::Second(end) => end,
        };
        if end.is_some() {
            self.change(|table| table.end = end);
        }
    }

    /// Nothing is said when something else is lent by now.
    fn change(&self, change: impl FnOnce(&mut Table)) {
        let mut table = self.loans.table.borrow_mut();
        if table.number == self.number {
            change(&mut table);
        }
        self.loans.waker.wake();
    }
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        self.loans.table.borrow_mut().is_out = false;
        self.loans.waker.wake();
    }
}

/// The blocks of the file, as the computer asks for them.
struct Door<'l, F> {
    loan: &'l Loan<'l>,
    file: &'l mut F,
    is_read_only: bool,
    /// What ended it.
    fault: &'l Cell<Option<Error>>,
    /// None while the card is asked.
    last_use: &'l Cell<Option<Instant>>,
}

impl<F: ImageFile> Door<'_, F> {
    fn done<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        self.last_use.set(Some(Instant::now()));
        if let Err(error @ (Error::Gone | Error::Changed)) = result {
            self.fault.set(Some(error));
        }
        result
    }
}

impl<F: ImageFile> Blocks for Door<'_, F> {
    fn count(&self) -> u32 {
        u32::try_from(self.file.size() / BLOCK as u64).unwrap_or(u32::MAX)
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    async fn read(&mut self, first: u32, into: &mut [u8]) -> Result<(), Error> {
        self.last_use.set(None);
        let read = self.file.read(u64::from(first) * BLOCK as u64, into).await;
        if self.done(read)? < into.len() {
            return Err(Error::Changed);
        }
        self.loan.change(|table| table.passed.read += into.len() as u64);
        Ok(())
    }

    async fn write(&mut self, first: u32, bytes: &[u8]) -> Result<(), Error> {
        self.last_use.set(None);
        let written = self.file.write(u64::from(first) * BLOCK as u64, bytes).await;
        self.done(written)?;
        self.loan.change(|table| table.passed.written += bytes.len() as u64);
        Ok(())
    }
}

impl<'u, R: Copy> Lender<'u, R> {
    pub const fn new(users: &'u Users<R>, role: R, loans: &'u Loans) -> Self {
        Self { users, role, loans, claim: None, number: 0 }
    }

    /// Another one of these may have lent a file since.
    fn is_last(&self) -> bool {
        self.loans.table.borrow().number == self.number
    }

    fn look(&mut self) -> disk::State {
        if !self.is_last() {
            self.claim = None;
            return disk::State::Over(if self.number == 0 { End::Stopped } else { End::Taken });
        }
        let table = self.loans.table.borrow();
        let end = match (&self.claim, table.end) {
            (_, Some(end)) => end,
            (None, None) => End::Stopped,
            (Some(claim), None) => match claim.state() {
                State::Lost => End::Taken,
                State::Over => End::Stopped,
                State::NoCable if table.was_here => End::Unplugged,
                State::NoCable => return disk::State::NoCable,
                State::Waits => return disk::State::Waits,
                State::NoRoom => return disk::State::NoRoom,
                State::Here => return disk::State::Out(table.passed),
            },
        };
        drop(table);
        self.loans.table.borrow_mut().end = Some(end);
        // Whoever is next does not wait for the person to read this.
        self.claim = None;
        disk::State::Over(end)
    }
}

impl<R: Copy> disk::Disk for Lender<'_, R> {
    fn begin(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), disk::User> {
        self.rest();
        let path = image.path.text();
        let by = if takes_over { By::Person } else { By::Program };
        let claim = self.users.claim(name(path.as_str()), by, self.role);
        let claim = claim.map_err(|user| match user {
            User::Program(who) | User::Job(who) => Text::of(who.as_str()),
        })?;
        self.claim = Some(claim);
        // The role is there only after this.
        let mut table = self.loans.table.borrow_mut();
        table.number = table.number.wrapping_add(1).max(1);
        self.number = table.number;
        table.wish = Some(Wish { path, is_read_only: image.is_read_only, identity: image.identity.copied() });
        (table.was_here, table.passed, table.end) = (false, Passed::default(), None);
        Ok(())
    }

    fn poll_state(&mut self, cx: &mut Context<'_>, known: Option<disk::State>) -> Poll<disk::State> {
        let state = self.look();
        if Some(state) != known {
            return Poll::Ready(state);
        }
        self.loans.waker.register(cx.waker());
        if let Some(claim) = &self.claim {
            // What it is was just looked at, so this only waits for another.
            let _: Poll<State> = claim.poll_state(cx, Some(claim.state()));
        }
        Poll::Pending
    }

    fn rest(&mut self) {
        if self.is_last() {
            self.loans.table.borrow_mut().wish = None;
        }
        self.claim = None;
    }

    fn poll_back(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        if !self.loans.table.borrow().is_out {
            return Poll::Ready(());
        }
        self.loans.waker.register(cx.waker());
        Poll::Pending
    }
}

fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The name of the file without its ending.
fn stem(path: &str) -> &str {
    let name = name(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}
