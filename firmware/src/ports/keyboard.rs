// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard for scripts and for remotes. `oxiflipper-typist` decides, and this gives it the radio.

use core::task::{Context, Poll};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_ports::{Gone, NotReady, computer::Way};
use oxiflipper_second_core::{Book, Me, Taken, Use};
use oxiflipper_typist::{Owner, Standing, Typist, What, Wire};

use crate::{
    bluetooth::State,
    platform::roles::{self, Hold, Roles},
};

/// Both ports of it: `&Keyboard` is a [`Keyboard`](oxiflipper_ports::Keyboard) for a script, and it is a
/// [`Computer`](oxiflipper_ports::computer::Computer) for a remote.
pub type Keyboard = Typist<Ways>;

pub struct Ways {
    roles: &'static Roles,
    radio: Option<Hold<'static>>,
}

/// The address and the name are the device's own. Those of the keyboard come from them.
pub fn new(roles: &'static Roles, me: &Me) -> Keyboard {
    Typist::new(Ways { roles, radio: None }, me.address, me.name)
}

/// Nothing is in the air before somebody asks for it at one of the ports.
#[embassy_executor::task]
pub async fn run(keyboard: &'static Keyboard, roles: &'static Roles) {
    let by_air = async {
        loop {
            let turn = keyboard.turn_on(Way::Bluetooth).await;
            keyboard.serve(turn, &mut Air { keyboard, roles }).await;
        }
    };
    join(keyboard.run(), by_air).await;
}

impl oxiflipper_typist::Ways for Ways {
    fn has_free_computer(&self) -> bool {
        false
    }

    fn is_radio_taken(&self) -> bool {
        self.radio.is_none() && self.roles.is_taken()
    }

    fn take(&mut self, owner: Owner, what: &What, takes_over: bool) -> Result<(), NotReady> {
        match *what {
            What::Cable(_) => Err(NotReady::Failed),
            What::Bluetooth(profile) => {
                let book = match owner {
                    Owner::Script => Book::Scripts,
                    Owner::Remote => Book::Remote,
                };
                let hold = self.roles.take(owner.name(), Use::Keyboard { book, profile }, takes_over);
                self.radio = Some(hold.map_err(|taken| match taken {
                    Taken::By(who) => NotReady::InUse(who),
                    Taken::Closed => NotReady::Failed,
                })?);
                Ok(())
            }
        }
    }

    fn standing(&self) -> Standing {
        self.radio.as_ref().map_or(Standing::Waits, |hold| by_radio(hold.standing()))
    }

    fn poll_changed(&self, cx: &mut Context<'_>, known: Standing) -> Poll<()> {
        let Some(hold) = &self.radio else { return Poll::Pending };
        let standing = hold.standing();
        if by_radio(standing) != known {
            return Poll::Ready(());
        }
        hold.poll_standing(cx, standing).map(|_| ())
    }

    /// Others get the radio when it is given back, a little later.
    fn rests(&mut self, _is_resting: bool) {}

    fn give_back(&mut self) {
        self.radio = None;
    }
}

fn by_radio(standing: roles::Standing) -> Standing {
    match standing {
        roles::Standing::Has(State::Paired(_)) => Standing::Here,
        roles::Standing::Has(State::Broken(_)) => Standing::Broken,
        roles::Standing::Has(_) | roles::Standing::Waits => Standing::Waits,
        roles::Standing::Lost => Standing::Lost,
    }
}

/// When somebody else gets the radio, the link just ends, and with it the computer lets go of all keys.
struct Air {
    keyboard: &'static Keyboard,
    roles: &'static Roles,
}

impl Wire for Air {
    async fn here(&self) {
        self.keyboard.stands(Standing::Here, true).await;
    }

    async fn gone(&self) {
        self.keyboard.stands(Standing::Here, false).await;
    }

    async fn send(&mut self, report: Report) -> Result<(), Gone> {
        match select(self.gone(), self.roles.bluetooth().report(report)).await {
            Either::Second(true) => Ok(()),
            Either::Second(false) => {
                self.gone().await;
                Err(Gone)
            }
            Either::First(()) => Err(Gone),
        }
    }

    /// The other side says nothing about what it took.
    async fn settle(&mut self) {}

    async fn lamps(&self, known: Option<Lamps>) -> Lamps {
        loop {
            let lamps = self.roles.bluetooth().lamps.wait().await;
            if Some(lamps) != known {
                return lamps;
            }
        }
    }
}
