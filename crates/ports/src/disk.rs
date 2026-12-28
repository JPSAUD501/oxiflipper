// SPDX-License-Identifier: GPL-3.0-only

//! A file of the card that is a disk of the computer at the cable.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_hid::DiskIdentity;
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

use crate::{Clock, Path, Permit, Stop};

/// The cable, for whoever lends a file to the computer. While the computer has it, everybody else hears that the file is
/// [in use](Error::InUse).
pub trait Disk {
    /// Becomes this disk, now or when there is a cable. When something else uses the cable this says what, unless
    /// `takes_over`, which is a yes of the person to that.
    fn begin(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), User>;

    /// Ready when it is not `known` any more. One can wait at a time.
    fn poll_state(&mut self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State>;

    /// Is no disk any more, and gives the cable back. What the computer is writing at this moment still arrives.
    fn rest(&mut self);

    /// Ready when the file is everybody's again after a [`rest`](Self::rest), which takes a second at most.
    fn poll_back(&mut self, cx: &mut Context<'_>) -> Poll<()>;
}

/// Whoever uses the cable, by the name that the person knows it by, such as "oxi on laptop". Empty for a program that did
/// not say one.
pub type User = Text<48>;

#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub path: Path<'a>,
    /// The computer cannot write to it. That is so too for a file that says so itself.
    pub is_read_only: bool,
    /// None is the Flipper's own, and then the name of the file is the number by which a computer knows it again.
    pub identity: Option<&'a DiskIdentity>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum State {
    /// The person has to put it in.
    NoCable,
    /// The computer has not asked for it yet, or sleeps.
    Waits,
    /// There is no memory for it yet. It goes on by itself when some is free.
    NoRoom,
    /// The computer has it.
    Out(Passed),
    /// The cable is somebody else's again, and the file everybody's.
    Over(End),
}

/// How much the computer read and wrote until now, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Passed {
    pub read: u64,
    pub written: u64,
}

/// Why it is over. In all of these the file has whatever the computer was told that it wrote, but only after
/// [`Ejected`](Self::Ejected) the computer had nothing more to write.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum End {
    /// The person ejected it at the computer.
    Ejected,
    /// The cable came out.
    Unplugged,
    /// Whoever lent it was told to stop, as by Back.
    Stopped,
    /// Something else got the cable.
    Taken,
    /// There is not a single block in the file.
    Empty,
    /// The card or its file is not there, or somebody else has the file.
    File(Error),
}

/// Lends the file for as long as this is there.
pub struct Lending<'d> {
    disk: &'d mut dyn Disk,
}

impl<'d> Lending<'d> {
    pub fn begin(
        disk: &'d mut dyn Disk,
        _permit: &impl Permit,
        image: &Image<'_>,
        takes_over: bool,
    ) -> Result<Self, User> {
        disk.begin(image, takes_over)?;
        Ok(Self { disk })
    }

    /// Ends when it is not `known` any more.
    pub async fn state(&mut self, known: Option<State>) -> State {
        poll_fn(|cx| self.disk.poll_state(cx, known)).await
    }

    /// Ends when the file is everybody's again.
    pub async fn stop(self) {
        self.disk.rest();
        poll_fn(|cx| self.disk.poll_back(cx)).await;
    }
}

impl Drop for Lending<'_> {
    fn drop(&mut self) {
        self.disk.rest();
    }
}

/// Lends a file to the computer until it is over, as a job for a screen. `tell` hears how it goes, and no more often than
/// somebody can read. When this ends, anybody can open the file.
pub async fn lend(
    disk: &mut dyn Disk,
    permit: &impl Permit,
    image: &Image<'_>,
    takes_over: bool,
    stop: &Stop,
    clock: &dyn Clock,
    tell: &mut impl AsyncFnMut(State),
) -> Result<End, User> {
    /// In milliseconds. A starting point.
    const EVERY: u64 = 250;

    let mut lending = Lending::begin(disk, permit, image, takes_over)?;
    let end = stop.race(async || {
        let mut known = None;
        loop {
            let state = lending.state(known).await;
            tell(state).await;
            if let State::Over(end) = state {
                return end;
            }
            known = Some(state);
            clock.sleep(EVERY).await;
        }
    });
    let end = end.await.unwrap_or(End::Stopped);
    lending.stop().await;
    Ok(end)
}
