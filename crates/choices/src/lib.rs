// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose, and where it is: the shell has it, the store of the device keeps it, and a card can bring it
//! from Momentum.
//!
//! - All settings are one value in the store, with a [record](form) for each that is not as on a new device.
//! - The files of Momentum's own settings are taken over once, and never written. What the person chose here stays, and
//!   what is as on a new device with Momentum was no choice.
//! - Two files are of both firmwares, so each reads what the other writes: the options of BadUSB and the name of the
//!   remote. When only one side changed since they were the same, that side counts. When both did, it is the choice that
//!   was made here.
//! - What only the person may change is never taken from a card without a yes, because anybody can write a file.
//! - All settings of all areas have room there: [`longest`] counts it from the settings themselves.
//!
//! [`Choices`] stands between the task that has the shell, which calls [`Choices::turn`], and the one that has the files,
//! which calls [`Choices::read`].

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod form;
mod kept;
mod old;
mod shared;

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    mem,
    task::Poll,
};

use oxiflipper_old_settings::Old;
use oxiflipper_ports::{Store, Unkept, WakerSlot};
use oxiflipper_ui::{App, Arrival, Guest, Reply, Shell};

use kept::Kept;
use shared::Shared;

pub use card::{Said, Why};
pub use kept::{AFTER_RESET, NAME, longest};
pub use shared::Which;

/// The screens for what a card leaves to say. The area that has them gives them.
#[derive(Clone, Copy)]
pub struct Guests {
    /// A file of settings that cannot be read was put aside. It is about its path.
    pub unreadable: &'static dyn Guest,
    /// Whether the settings count that only the person may change. It is about their names, with a space between two, and
    /// its number is how many there are.
    pub asks: &'static dyn Guest,
    /// The device could not keep something, whatever it was: the settings, the passcode or who paired. It counts until the
    /// device turns off. That is said once, and again only after everything was kept.
    pub unkept: &'static dyn Guest,
}

/// There is one, for the tasks of one executor.
pub struct Choices {
    kept: RefCell<Kept>,
    desk: RefCell<Desk>,
    shell: WakerSlot,
    card: WakerSlot,
    /// Why the files are to be read again.
    why: Cell<Option<Why>>,
    /// More can still come from the card.
    is_reading: Cell<bool>,
    /// What is in the store does not count any more, whatever the shell says.
    is_stale: Cell<bool>,
    unreadable: Cell<Option<&'static str>>,
    visits: Cell<Visits>,
}

/// What the shell shows for us, by its numbers.
#[derive(Clone, Copy)]
struct Visits {
    unreadable: Option<u32>,
    asks: Option<u32>,
    unkept: Option<u32>,
    /// It was said that something is not kept.
    is_failing: bool,
    /// Nobody answered, so it only comes again after the next start.
    was_left: bool,
}

/// What a card has goes to the shell over this, one after the other, and the answer goes back.
enum Desk {
    Free,
    Offered(Offer),
    /// With what is to be written to the card.
    Answered(Option<Shared>),
}

enum Offer {
    /// `wins` is whether it counts more than what was chosen here.
    Old {
        old: Old,
        wins: bool,
    },
    /// The files of old settings were all gone through, and these are they, in short.
    Taken(u32),
    Shared {
        which: Which,
        theirs: Option<Shared>,
    },
    /// The card has this now.
    Written(Shared),
}

impl Visits {
    const NONE: Self = Self { unreadable: None, asks: None, unkept: None, is_failing: false, was_left: false };
}

impl Choices {
    /// With what the store knows of the files of a card. So nobody reads a card for it before that.
    pub fn new(store: &dyn Store) -> Self {
        Self {
            kept: RefCell::new(kept::read(store)),
            desk: RefCell::new(Desk::Free),
            shell: WakerSlot::new(),
            card: WakerSlot::new(),
            why: Cell::new(None),
            is_reading: Cell::new(false),
            is_stale: Cell::new(false),
            unreadable: Cell::new(None),
            visits: Cell::new(Visits::NONE),
        }
    }

    /// Gives the shell what the store has. It is for the start, before [`Shell::start_up`].
    pub fn bring_back<A: App>(shell: &mut Shell<A>, store: &dyn Store) {
        kept::bring_back(shell, store);
        shell.settings_are_kept(shell.settings_in_short());
    }

    /// Waits until a card has something for the shell, which then needs a [`turn`](Self::turn). On a locked device that is
    /// so until it is open, so whoever has the shell only asks this while it is.
    pub async fn waits(&self) {
        poll_fn(|cx| {
            self.shell.register(cx.waker());
            if matches!(&*self.desk.borrow(), Desk::Offered(_)) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// Takes what a card has, and keeps what changed. It is for each time that the shell did something.
    ///
    /// A locked device takes nothing, because who puts the card in may not be who can open it. With [`Unkept::NotYet`] the
    /// next turn tries it again, so whoever turns the device off takes one more after the store has written.
    pub fn turn<A: App>(&self, shell: &mut Shell<A>, store: &dyn Store, guests: Option<&Guests>) -> Result<(), Unkept> {
        if !shell.is_locked() {
            self.answer_card(shell);
            if let Some(guests) = guests {
                self.visit(shell, store, guests);
            }
        }
        let changed = shell.has_settings_to_keep();
        if !self.is_stale.get() && changed.is_none() {
            return Ok(());
        }
        let result = kept::keep(store, &self.kept.borrow(), shell);
        self.is_stale.set(result == Err(Unkept::NotYet));
        if self.is_stale.get() {
            return result;
        }
        shell.settings_are_kept(changed.unwrap_or_else(|| shell.settings_in_short()));
        let is_news = Which::ALL.into_iter().any(|which| {
            let last = self.kept.borrow().shared(which);
            let is_other = |ours: Shared| last.map_or(ours != Shared::first(which), |last| last != ours.in_short());
            Shared::of(shell, which).is_some_and(is_other)
        });
        if is_news {
            self.read_again(Why::Changed);
        }
        result
    }

    fn answer_card<A: App>(&self, shell: &mut Shell<A>) {
        let offer = match &mut *self.desk.borrow_mut() {
            desk @ Desk::Offered(_) => mem::replace(desk, Desk::Free),
            _ => return,
        };
        let Desk::Offered(offer) = offer else { return };
        let answer = match offer {
            Offer::Old { old, wins } => {
                old::each_choice(&old, &mut |name, value| self.take(shell, name, value, wins));
                None
            }
            Offer::Taken(what) => {
                self.kept.borrow_mut().old = Some(what);
                self.is_stale.set(true);
                None
            }
            Offer::Shared { which, theirs } => self.meet(shell, which, theirs.as_ref()),
            Offer::Written(ours) => {
                self.note(&ours);
                None
            }
        };
        self.desk.replace(Desk::Answered(answer));
        self.card.wake();
    }

    /// Makes both sides the same, and gives what the card needs for it.
    fn meet<A: App>(&self, shell: &mut Shell<A>, which: Which, theirs: Option<&Shared>) -> Option<Shared> {
        // Without the area that has these settings, the file is not ours to write.
        let ours = Shared::of(shell, which)?;
        let last = self.kept.borrow().shared(which);
        let Some(theirs) = theirs else { return (ours != Shared::first(which)).then_some(ours) };
        if ours == *theirs {
            self.note(&ours);
            return None;
        }
        if last == Some(theirs.in_short()) {
            return Some(ours);
        }
        let is_as_it_was = last == Some(ours.in_short());
        theirs.each(&mut |name, value| self.take(shell, name, value, is_as_it_was));
        let now = Shared::of(shell, which)?;
        if is_as_it_was || now == *theirs {
            // The file can have something that is no choice here. It stays there until something is chosen here.
            self.note(&now);
            return None;
        }
        Some(now)
    }

    /// Both sides are this now.
    fn note(&self, both: &Shared) {
        if self.kept.borrow().shared(both.which()) != Some(both.in_short()) {
            self.kept.borrow_mut().set_shared(both);
            self.is_stale.set(true);
        }
    }

    fn take<A: App>(&self, shell: &mut Shell<A>, name: &str, value: &str, wins: bool) {
        let (mut counts, mut is_only_for_person) = (false, false);
        shell.each_setting(&mut |group, setting| {
            if name.split_once('.') == Some((group, setting.key)) {
                counts = setting.now != value && (wins || setting.now == setting.first);
                is_only_for_person = setting.is_only_for_person;
            }
        });
        if !counts {
            return;
        }
        if is_only_for_person {
            self.kept.borrow_mut().ask(name, value);
            // A yes is only for what the person saw.
            let mut visits = self.visits.get();
            if let Some(number) = visits.asks.take() {
                shell.withdraw(number);
            }
            self.visits.set(visits);
        } else {
            shell.bring_back(name, value);
        }
        self.is_stale.set(true);
    }

    fn visit<A: App>(&self, shell: &mut Shell<A>, store: &dyn Store, guests: &Guests) {
        let mut visits = self.visits.get();
        let numbers = [visits.unreadable, visits.asks, visits.unkept];
        while let Some((number, reply)) = shell.reply(|number| numbers.contains(&Some(number))) {
            if visits.asks.take_if(|mine| *mine == number).is_none() {
                visits.unreadable.take_if(|mine| *mine == number);
                if visits.unkept.take_if(|mine| *mine == number).is_some() {
                    // On a locked device nobody read it.
                    visits.is_failing = reply != Reply::Locked;
                }
                continue;
            }
            match reply {
                Reply::Yes(_) => self.answer(shell, true),
                Reply::No => self.answer(shell, false),
                Reply::Right | Reply::NotAnswered | Reply::NotDone(_) => visits.was_left = true,
                // It comes again when the device is open.
                Reply::Locked => {}
            }
        }
        if visits.unreadable.is_none()
            && let Some(path) = self.unreadable.get()
            && let Some(arrival) = Arrival::new(guests.unreadable).about(path)
            && let Ok(number) = shell.come(arrival)
        {
            visits.unreadable = Some(number);
            self.unreadable.set(None);
        }
        if !store.is_failing() {
            visits.is_failing = false;
        } else if !visits.is_failing
            && let Ok(number) = shell.come(Arrival::new(guests.unkept))
        {
            (visits.unkept, visits.is_failing) = (Some(number), true);
        }
        let is_time = visits.asks.is_none() && !visits.was_left && !self.is_reading.get();
        if is_time && self.kept.borrow().asks().next().is_some() {
            visits.asks = shell.come(self.arrival(guests.asks)).ok();
        }
        self.visits.set(visits);
    }

    fn arrival(&self, guest: &'static dyn Guest) -> Arrival {
        let mut arrival = Arrival::new(guest);
        for (name, _) in self.kept.borrow().asks() {
            let before = if arrival.number == 0 { "" } else { " " };
            let _ = core::fmt::Write::write_fmt(&mut arrival.thing, format_args!("{before}{name}"));
            arrival.number += 1;
        }
        arrival
    }

    /// Gives what waits for the yes of the person: the name of each setting, and the value that a card has for it.
    pub fn each_ask(&self, give: &mut dyn FnMut(&str, &str)) {
        self.kept.borrow().asks().for_each(|(name, value)| give(name, value));
    }

    fn answer<A: App>(&self, shell: &mut Shell<A>, is_yes: bool) {
        if is_yes {
            self.kept.borrow().asks().for_each(|(name, value)| shell.bring_back(name, value));
        }
        self.kept.borrow_mut().forget_asks();
        self.is_stale.set(true);
    }
}
