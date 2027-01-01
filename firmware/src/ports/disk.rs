// SPDX-License-Identifier: GPL-3.0-only

//! A file of the card as a disk of the computer. What they say to each other is in `oxiflipper-usb`, and here the disk
//! gets its file, which [`Keeper::hold`] keeps from everybody else.

use core::pin::pin;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_card::{Held, State};
use oxiflipper_storage::Error;
use oxiflipper_usb::{Disk, DiskState, ImageFile, Lender, Loans};

use crate::{
    arena::Arena,
    card::{Device, Keeper, Socket},
    placed::Placed,
    platform::cable::{Role, Stage, Users},
};

/// So much moves in one go, half of it on the cable and half on the card. A computer asks for up to 64 KB at once, and
/// Momentum moves 4 KB too.
const BUFFER: usize = 4096;

/// There is one, for as long as the device is on, and [one who lends](Self::lends).
pub struct DiskRole {
    loans: Loans,
    keeper: &'static Keeper,
    /// The Flipper's.
    name: Option<&'static str>,
}

impl DiskRole {
    pub const fn new(keeper: &'static Keeper, name: Option<&'static str>) -> Self {
        Self { loans: Loans::new(), keeper, name }
    }

    pub const fn lends(&'static self) -> Lends {
        Lends { role: self, loans: &self.loans }
    }

    pub const fn port(&'static self, users: &'static Users) -> Lender<'static, &'static dyn Role> {
        self.lends().port(users)
    }
}

/// The disk for one whose code is in a [piece](crate::piece). The cable has the role for a while after that one is gone, so
/// it is made a `dyn` by somebody who stays.
#[derive(Clone, Copy)]
pub struct Lends {
    role: &'static dyn Role,
    loans: &'static Loans,
}

impl Lends {
    pub const fn port(self, users: &'static Users) -> Lender<'static, &'static dyn Role> {
        Lender::new(users, self.role, self.loans)
    }
}

impl Role for DiskRole {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move {
            let Self { loans, keeper, name } = self;
            let Some(loan) = loans.take() else { return };
            let file = keeper.hold(loan.path()).await.map(Lent);
            let Some(mut file) = loan.opened(file) else { return };
            let (identity, number) = loan.identity(*name);
            let is_there = || matches!(keeper.state(), State::Ready { .. });
            let room = stage.room(DiskState::new(identity, number));
            let (mut disk, mut buffer) = (Disk::new(&room), [0; BUFFER]);
            let recalled = pin!(stage.users.recalled());
            let serve = loan.serve(&mut disk, &mut file, &is_there, &mut buffer, recalled);
            stage.play(&room, pin!(serve)).await;
        })
    }
}

struct Lent(Held<'static, CriticalSectionRawMutex, Socket, Device>);

impl ImageFile for Lent {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }

    async fn read(&mut self, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.0.read(at, into).await
    }

    async fn write(&mut self, at: u64, bytes: &[u8]) -> Result<(), Error> {
        self.0.write(at, bytes).await
    }
}
