// SPDX-License-Identifier: GPL-3.0-only

//! What a computer finds on the cable, for who tests that. The roles say who the device is and do nothing: no key is
//! pressed, no login is answered, and what a program writes to a port goes nowhere.

use core::{cell::Cell, future::Future, pin::pin};

use embassy_futures::{join::join, select::select};
use oxiflipper_hid::{Name, UsbIdentity};
use oxiflipper_ports::bench::{self, Look, Plug, Refused};
use oxiflipper_usb::{By, State};

use super::NAME;
use crate::{
    arena::Arena,
    placed::Placed,
    platform::cable::{Claim, Role, Stage, Users},
    usb::{self, Serial},
};

/// What the test has on the cable. There is one, for as long as the device is on.
pub struct PlugRole(Cell<Plug>);

impl PlugRole {
    pub const fn new() -> Self {
        Self(Cell::new(Plug { role: bench::Role::OnePort, is_connected: false, starts: 0, takes_over: false }))
    }
}

impl Role for PlugRole {
    fn play<'s>(&'s self, mut stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let Plug { role, is_connected, .. } = self.0.get();
        let users = stage.users;
        if !is_connected {
            return Placed::new(arena, || users.recalled());
        }
        match role {
            bench::Role::OnePort => Placed::new(arena, || async move {
                usb::serial(&mut stage, None, async |[port]: [Serial<'_>; 1]| during(users, swallow(port)).await).await;
            }),
            bench::Role::TwoPorts => Placed::new(arena, || async move {
                usb::serial(&mut stage, None, async |[first, second]: [Serial<'_>; 2]| {
                    during(users, async { _ = join(swallow(first), swallow(second)).await }).await;
                })
                .await;
            }),
            bench::Role::Keyboard | bench::Role::OtherId => Placed::new(arena, || async move {
                let identity = if role == bench::Role::OtherId { other() } else { UsbIdentity::default() };
                usb::keyboard(&mut stage, &identity, async |_| users.recalled().await).await;
            }),
            bench::Role::LoginKey => Placed::new(arena, || async move {
                usb::security_key(&mut stage, async |_| users.recalled().await).await;
            }),
        }
    }
}

async fn during(users: &Users, work: impl Future) {
    select(users.recalled(), pin!(work)).await;
}

async fn swallow(mut port: Serial<'_>) {
    // Until the computer takes the device away, which it can do again and again.
    port.serve(async |port| while port.reader.read(&mut [0; _]).await.is_ok() {}).await
}

/// That of upstream's test, so that a computer takes it for another device.
fn other() -> UsbIdentity {
    UsbIdentity { vendor: 0x1234, product: 0xABCD, manufacturer: Name::new("WEN"), name: Name::new("FLIP") }
}

/// The cable for one job, which has it from the first `set` on.
pub struct Port {
    users: &'static Users,
    role: &'static PlugRole,
    claim: Option<Claim<'static>>,
}

impl Port {
    pub const fn new(users: &'static Users, role: &'static PlugRole) -> Self {
        Self { users, role, claim: None }
    }

    /// While the cable is this test's.
    fn plug(&self) -> Option<Plug> {
        let is_ours = self.claim.as_ref().is_some_and(|claim| claim.state() != State::Lost);
        is_ours.then(|| self.role.0.get())
    }
}

impl bench::Cable for Port {
    fn look(&self) -> Look {
        let (plug, look) = (self.plug(), self.users.look());
        Look {
            role: plug.map(|plug| plug.role),
            has_cable: look.plug.is_some(),
            is_connected: look.is_connected && plug.is_none_or(|plug| plug.is_connected),
            is_seen: look.is_seen,
            user: look.user.filter(|_| plug.is_none()).map(|user| user.name()),
        }
    }

    /// Who is not to lose the cable for this can be the one who asks for it, over that same cable. So a program never takes
    /// it from anybody, and hears its own name.
    fn set(&mut self, plug: Plug) -> Result<(), Refused> {
        if self.plug().is_some_and(|now| Plug { takes_over: plug.takes_over, ..now } == plug) {
            return Ok(());
        }
        // What is there now goes before the next one is made, or it would be the next one halfway.
        self.claim = None;
        let by = if plug.takes_over { By::Person } else { By::Program };
        let before = self.role.0.replace(plug);
        let claim = self.users.claim(NAME, by, self.role).map_err(|user| {
            self.role.0.set(before);
            Refused::Busy(user.name())
        })?;
        self.claim = Some(claim);
        Ok(())
    }

    fn check(&self) -> Result<(), Refused> {
        match self.claim.as_ref().map(Claim::state) {
            Some(State::NoRoom) => Err(Refused::NoRoom),
            Some(State::Lost) => Err(Refused::Busy(self.users.look().user.map(|user| user.name()).unwrap_or_default())),
            _ => Ok(()),
        }
    }

    fn rest(&mut self) {
        self.claim = None;
    }
}
