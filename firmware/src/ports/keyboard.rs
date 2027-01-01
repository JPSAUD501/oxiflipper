// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard for scripts and for remotes. `oxiflipper-typist` decides, and this gives it the cable and the radio of
//! their owners.

use core::{
    future::pending,
    pin::pin,
    task::{Context, Poll},
};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_time::Duration;
use oxiflipper_design::Text;
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_ports::{Gone, NotReady, computer::Way};
use oxiflipper_second_core::{Book, Me, Taken, Use};
use oxiflipper_typist::{Owner, Standing, Typist, What, Wire};
use oxiflipper_usb::{By, Computer, KeyboardState, State as CableState, Unsent, User};

use crate::{
    arena::Arena,
    bluetooth::State,
    placed::Placed,
    platform::{
        cable::{Claim, Role, Stage, Users},
        roles::{self, Hold, Roles},
    },
};

/// Longer than a keyboard ever rests, because the typist gives the cable back itself.
const RESTS: Duration = Duration::from_secs(10);

/// Both ports of it: `&Keyboard` is a [`Keyboard`](oxiflipper_ports::Keyboard) for a script, and it is a
/// [`Computer`](oxiflipper_ports::computer::Computer) for a remote.
pub type Keyboard = Typist<Ways>;

pub struct Ways {
    users: &'static Users,
    roles: &'static Roles,
    /// The keyboard itself, for the owner of the cable.
    role: Option<&'static dyn Role>,
    taken: Taking,
}

enum Taking {
    Nothing,
    Cable(Claim<'static>),
    Radio(Hold<'static>),
}

/// The address and the name are the device's own. Those of the keyboard come from them.
pub fn new(
    place: &'static mut Option<Keyboard>,
    users: &'static Users,
    roles: &'static Roles,
    me: &Me,
) -> &'static Keyboard {
    let ways = Ways { users, roles, role: None, taken: Taking::Nothing };
    let keyboard: &'static Keyboard = place.insert(Typist::new(ways, me.address, me.name));
    keyboard.change_ways(|ways| ways.role = Some(keyboard));
    keyboard
}

/// Nothing is in the air or on the cable before somebody asks for it at one of the ports. The owner of the cable plays
/// that part of it.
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

impl Role for Keyboard {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let Some((turn, What::Cable(identity))) = self.turn() else {
            // It was given back since the owner looked, and he hears of that next.
            return Placed::new(arena, pending);
        };
        Placed::new(arena, || async move {
            let room = stage.room(KeyboardState::new(&identity));
            let mut wires = Wires(oxiflipper_usb::Keyboard::new(&room));
            stage.play(&room, pin!(self.serve(turn, &mut wires))).await;
        })
    }
}

impl oxiflipper_typist::Ways for Ways {
    fn has_free_computer(&self) -> bool {
        let look = self.users.look();
        look.plug.is_some() && look.is_seen && look.user.is_none()
    }

    fn is_radio_taken(&self) -> bool {
        !matches!(self.taken, Taking::Radio(_)) && self.roles.is_taken()
    }

    fn take(&mut self, owner: Owner, what: &What, takes_over: bool) -> Result<(), NotReady> {
        self.taken = match *what {
            What::Cable(_) => {
                let role = self.role.ok_or(NotReady::Failed)?;
                let by = if takes_over { By::Person } else { By::Program };
                Taking::Cable(self.users.claim(owner.name(), by, role).map_err(|user| match user {
                    // A program that did not say who it is.
                    User::Program(who) if who.is_empty() => NotReady::InUse(Text::of("USB")),
                    User::Program(who) | User::Job(who) => NotReady::InUse(Text::of(who.as_str())),
                })?)
            }
            What::Bluetooth(profile) => {
                let book = match owner {
                    Owner::Script => Book::Scripts,
                    Owner::Remote => Book::Remote,
                };
                let hold = self.roles.take(owner.name(), Use::Keyboard { book, profile }, takes_over);
                Taking::Radio(hold.map_err(|taken| match taken {
                    Taken::By(who) => NotReady::InUse(who),
                    Taken::Closed => NotReady::Failed,
                })?)
            }
        };
        Ok(())
    }

    fn standing(&self) -> Standing {
        match &self.taken {
            Taking::Nothing => Standing::Waits,
            Taking::Cable(claim) => at_the_cable(claim.state()),
            Taking::Radio(hold) => by_radio(hold.standing()),
        }
    }

    fn poll_changed(&self, cx: &mut Context<'_>, known: Standing) -> Poll<()> {
        if self.standing() != known {
            return Poll::Ready(());
        }
        // A change that means nothing here wakes too, and is looked at again.
        match &self.taken {
            Taking::Nothing => Poll::Pending,
            Taking::Cable(claim) => claim.poll_state(cx, Some(claim.state())).map(|_| ()),
            Taking::Radio(hold) => hold.poll_standing(cx, hold.standing()).map(|_| ()),
        }
    }

    /// The radio has nothing for it, so others get that when it is given back, a little later.
    fn rests(&mut self, is_resting: bool) {
        if let Taking::Cable(claim) = &self.taken {
            if is_resting {
                claim.stays(RESTS);
            } else {
                claim.goes_on();
            }
        }
    }

    fn give_back(&mut self) {
        self.taken = Taking::Nothing;
    }
}

const fn at_the_cable(state: CableState) -> Standing {
    match state {
        CableState::NoCable => Standing::NoCable,
        CableState::Waits | CableState::NoRoom | CableState::Here => Standing::Waits,
        CableState::Over | CableState::Lost => Standing::Lost,
    }
}

const fn by_radio(standing: roles::Standing) -> Standing {
    match standing {
        roles::Standing::Has(State::Paired(_)) => Standing::Here,
        roles::Standing::Has(State::Broken(_)) => Standing::Broken,
        roles::Standing::Has(_) | roles::Standing::Waits => Standing::Waits,
        roles::Standing::Lost => Standing::Lost,
    }
}

struct Wires<'d>(oxiflipper_usb::Keyboard<'d>);

impl Wire for Wires<'_> {
    async fn here(&self) {
        self.0.line().here().await;
    }

    async fn gone(&self) {
        self.0.line().gone().await;
    }

    fn is_asleep(&self) -> bool {
        self.0.line().computer() == Computer::Asleep
    }

    async fn wake(&self) {
        // One that does not let itself be woken stays as it is, and says so by that.
        _ = self.0.wake().await;
    }

    async fn send(&mut self, report: Report) -> Result<(), Gone> {
        match self.0.send(report).await {
            // A setup screen knows no mouse, and has nothing to do with it.
            Ok(()) | Err(Unsent::OnlyKeys) => Ok(()),
            Err(Unsent::Gone) => {
                self.gone().await;
                Err(Gone)
            }
        }
    }

    async fn settle(&mut self) {
        _ = self.0.settle().await;
    }

    async fn lamps(&self, known: Option<Lamps>) -> Lamps {
        self.0.lamps_other_than(known).await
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
