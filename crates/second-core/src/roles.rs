// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Beacon, Name, Profile, serial};
use oxiflipper_design::Text;
use oxiflipper_parts::identity::Case;

use crate::{About, Book, Role};

/// The folder of an app in `apps_data`.
pub type AppFolder = Name<64>;

/// Who wants what of Bluetooth, and what it should be then. There is one radio, and it is one thing at a time.
///
/// Somebody who took it comes first. Then the phones, for as long as the person lets them, so they come back by
/// themselves. A beacon goes out beside whatever there is, and alone when there is nothing.
#[derive(Clone, Debug)]
pub struct Table {
    me: Me,
    has_phones: bool,
    is_closed: bool,
    holder: Option<Holder>,
    claims: u32,
    beacons: [Option<Beacon>; 2],
}

/// Who the device is to the phones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Me {
    pub address: Address,
    pub name: Name<19>,
    pub case: Option<Case>,
}

/// What Bluetooth is, or should be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wish {
    /// Nobody hears anything.
    Nothing,
    /// Only a beacon.
    Beacon,
    Phones(Profile),
    Held(Use),
}

/// What somebody takes the radio for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// The book is [`Book::Remote`] or [`Book::Scripts`].
    Keyboard {
        book: Book,
        profile: Profile,
    },
    /// For the tests of the radio.
    Tests,
    App(AppUse),
}

/// What an app is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AppUse {
    /// By which its pairings are kept apart from those of all others.
    pub folder: AppFolder,
    pub what: AppRole,
    pub profile: Profile,
    /// Each time that it takes the radio is a new role, also when it says the same: its services may be others.
    turn: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppRole {
    /// A keyboard, a mouse and the keys of a player.
    Controls,
    /// The serial port of Momentum.
    Serial,
    /// What its [`Layout`](crate::Layout) says.
    Own,
}

/// The number of one time that somebody took the radio. Who comes later has another, so an old one can do no harm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Claim(u32);

/// Whose beacon it is. The one of an app goes out first, and the other goes on after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BeaconOf {
    App,
    /// The one that lets the person find the device, which stays on without a screen.
    Find,
}

/// Why somebody did not get the radio.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Taken {
    /// Who has it, by the name that it gave.
    By(Text<32>),
    /// The device does something that nothing may disturb, such as an update.
    Closed,
}

#[derive(Clone, Debug)]
struct Holder {
    claim: Claim,
    who: Text<32>,
    what: Use,
}

impl Table {
    pub const fn new(me: Me) -> Self {
        Self { me, has_phones: false, is_closed: false, holder: None, claims: 0, beacons: [None; 2] }
    }

    pub const fn set_me(&mut self, me: Me) {
        self.me = me;
    }

    /// Whether phones may find the device.
    pub const fn set_phones(&mut self, has_phones: bool) {
        self.has_phones = has_phones;
    }

    /// While it is closed, nothing is in the air, whoever wants what. Who had the radio loses it.
    pub fn set_closed(&mut self, is_closed: bool) {
        self.is_closed = is_closed;
        if is_closed {
            self.holder = None;
        }
    }

    pub const fn set_beacon(&mut self, of: BeaconOf, beacon: Option<Beacon>) {
        let [app, find] = &mut self.beacons;
        *match of {
            BeaconOf::App => app,
            BeaconOf::Find => find,
        } = beacon;
    }

    /// Gives the radio to `who`, which is the name that a person reads. Who has it already gets it again, for the same or
    /// for something else. It is only taken from another when `takes_over` says so, which is for what the person opens: a
    /// program never pushes aside what the person does.
    pub fn take(&mut self, who: &str, mut what: Use, takes_over: bool) -> Result<Claim, Taken> {
        let who = Text::of(who);
        if self.is_closed {
            return Err(Taken::Closed);
        }
        if let Some(holder) = &self.holder
            && holder.who != who
            && !takes_over
        {
            return Err(Taken::By(holder.who.clone()));
        }
        self.claims = self.claims.wrapping_add(1);
        let claim = Claim(self.claims);
        if let Use::App(app) = &mut what {
            app.turn = self.claims;
        }
        self.holder = Some(Holder { claim, who, what });
        Ok(claim)
    }

    /// Nothing happens when somebody else has it by now.
    pub fn give_back(&mut self, claim: Claim) {
        if self.claim() == Some(claim) {
            self.holder = None;
        }
    }

    /// Takes the radio from who has this name. False when it is not the one that has it.
    pub fn free(&mut self, who: &str) -> bool {
        let who = Text::of(who);
        self.holder.take_if(|holder| holder.who == who).is_some()
    }

    /// Whatever an app is, it is not any more. For what the firmware does to the pairings, which an app may not outlive.
    pub fn end_app(&mut self) {
        self.holder.take_if(|holder| matches!(holder.what, Use::App(_)));
    }

    pub fn claim(&self) -> Option<Claim> {
        self.holder.as_ref().map(|holder| holder.claim)
    }

    pub const fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// The one that should go out now.
    pub fn beacon(&self) -> Option<Beacon> {
        let [app, find] = self.beacons;
        app.or(find).filter(|_| !self.is_closed)
    }

    /// Whether an app has the beacon, and the other one waits.
    pub const fn has_app_beacon(&self) -> bool {
        matches!(self.beacons, [Some(_), _])
    }

    /// What Bluetooth has to become, when it is `now`. A phone that is there keeps the old name of the device until it
    /// leaves.
    pub fn change(&self, now: &Wish, is_somebody_there: bool) -> Option<Wish> {
        let wish = self.wish();
        let can_wait = is_somebody_there && matches!((now, &wish), (Wish::Phones(_), Wish::Phones(_)));
        (wish != *now && !can_wait).then_some(wish)
    }

    pub fn wish(&self) -> Wish {
        match &self.holder {
            _ if self.is_closed => Wish::Nothing,
            Some(holder) => Wish::Held(holder.what),
            None if self.has_phones => {
                Wish::Phones(serial::profile(self.me.address, self.me.name.as_str(), self.me.case))
            }
            None if self.beacon().is_some() => Wish::Beacon,
            None => Wish::Nothing,
        }
    }
}

impl AppUse {
    pub const fn new(folder: AppFolder, what: AppRole, profile: Profile) -> Self {
        Self { folder, what, profile, turn: 0 }
    }
}

impl Wish {
    /// Whose pairings it needs, when they are those of an app.
    pub const fn app(&self) -> Option<&AppUse> {
        match self {
            Self::Held(Use::App(app)) if app.profile.keeps_devices => Some(app),
            _ => None,
        }
    }

    /// The pairings that it needs before it begins.
    pub const fn book(&self) -> Option<Book> {
        match self {
            Self::Phones(_) => Some(Book::Phones),
            Self::Held(Use::Keyboard { book, .. }) => Some(*book),
            Self::Nothing | Self::Beacon | Self::Held(Use::Tests | Use::App(_)) => None,
        }
    }

    /// Whether what pairs meanwhile is known from then on.
    pub const fn keeps_devices(&self) -> bool {
        match self {
            Self::Phones(profile) | Self::Held(Use::Keyboard { profile, .. } | Use::App(AppUse { profile, .. })) => {
                profile.keeps_devices
            }
            Self::Nothing | Self::Beacon | Self::Held(Use::Tests) => false,
        }
    }

    /// `room` is how many bytes of a phone can wait until they are read. An app gets half of it, because where a packet ends
    /// waits with it.
    pub const fn role(&self, about: About, room: u16) -> Option<Role> {
        Some(match *self {
            Self::Nothing => return None,
            Self::Beacon | Self::Held(Use::Tests) => Role::Alone,
            Self::Phones(profile) => Role::Phone { profile, about, room },
            Self::Held(Use::Keyboard { profile, .. }) => Role::Keyboard { profile, about },
            Self::Held(Use::App(AppUse { what, profile, .. })) => match what {
                AppRole::Controls => Role::Keyboard { profile, about },
                AppRole::Serial => Role::Serial { profile, about, room: room / 2 },
                AppRole::Own => Role::Own { profile },
            },
        })
    }
}
