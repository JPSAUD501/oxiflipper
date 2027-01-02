// SPDX-License-Identifier: GPL-3.0-only

//! The owner of Bluetooth. Everybody says here what they want of it, and [`Roles::run`] makes one change after another:
//! it ends what there is, keeps who paired, opens the pairings of the next, and begins that. Nobody else can give a role,
//! because this has the only [`Giver`].
//!
//! It asks nothing of the person. What they open gets the radio with `takes_over`, and the phones come back by
//! themselves once it is free.

use core::{
    cell::RefCell,
    future::poll_fn,
    mem,
    task::{Context, Poll},
};

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal, waitqueue::MultiWakerRegistration};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bluetooth::{Beacon, RootKeys};
use oxiflipper_ports::{LinkTrouble, Silent, Stand, Unkept};
use oxiflipper_second_core::{
    About, AppFolder, AppRole, AppUse, BeaconOf, Book, Claim, Device, Known as Paired, Layout, Me, Opened, Role,
    Roster, Shelf, Table, Taken, Trouble, Use, Whose, Wish, begin,
};
use oxiflipper_storage::Stamp;

use crate::{
    bluetooth::{Bluetooth, Giver, Gives, ROOM, State},
    errand::errand,
    random::Random,
    second_core::Known,
};

/// How many can wait for something here at once. When there are more, all of them look again.
const WAITING: usize = 6;
/// Who asked for something hears of it at once. What is not heard after this has nobody who waits for it.
const HEARD_WITHIN: Duration = Duration::from_secs(1);
/// A role that could not begin is tried again then.
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// How often a book that the store has no room for yet is given to it again, once a second.
const TRIES: u32 = 5;

/// Everybody who has a reference to it runs on one executor.
pub struct Roles {
    bluetooth: &'static Bluetooth,
    random: &'static Random,
    about: About,
    now: RefCell<Now>,
    /// Something is wanted, or was heard.
    asked: Signal<NoopRawMutex, ()>,
    waiting: RefCell<MultiWakerRegistration<WAITING>>,
}

struct Now {
    table: Table,
    /// Whose role it is that is on.
    given: Option<Claim>,
    battery: Option<(u8, u8)>,
    /// The second core does not send the one that it was told last.
    is_beacon_refused: bool,
    has_card: bool,
    is_new_card: bool,
    roster: Roster,
    /// The number in the roster of who has a session.
    here: Option<u32>,
    errand: Errand,
    /// The app whose pairings go before anything else begins.
    forgets: Option<AppFolder>,
    trouble: Option<Trouble>,
    /// How many times something was another way, from 1 on.
    changes: u32,
}

/// Which of those that paired.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The one with this [number](Paired::number).
    One(u32),
    All,
}

#[derive(Clone, Copy)]
enum Errand {
    Nothing,
    Asked(Which),
    Doing(Which),
    /// Nobody has to hear of it any more after this.
    Done(Which, Result<(), LinkTrouble>, Instant),
}

/// Somebody has the radio, until this is dropped or another took it.
pub struct Hold<'r> {
    roles: &'r Roles,
    claim: Claim,
    /// What is in it goes with it.
    has_layout: bool,
}

/// How it is for who took the radio.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// What was before is ending, or the pairings are being read.
    Waits,
    /// Its role is on. It is also here that there is no Bluetooth: see [`State::Broken`].
    Has(State),
    /// Another took it, or it was closed.
    Lost,
}

impl Roles {
    /// `about` is what others can read about the firmware.
    pub const fn new(bluetooth: &'static Bluetooth, random: &'static Random, about: About, me: Me) -> Self {
        let now = Now {
            table: Table::new(me),
            given: None,
            battery: None,
            is_beacon_refused: false,
            has_card: false,
            is_new_card: false,
            roster: Roster::new(),
            here: None,
            errand: Errand::Nothing,
            forgets: None,
            trouble: None,
            changes: 1,
        };
        Self {
            bluetooth,
            random,
            about,
            now: RefCell::new(now),
            asked: Signal::new(),
            waiting: RefCell::new(MultiWakerRegistration::new()),
        }
    }

    /// For the session with whoever is there.
    pub const fn bluetooth(&self) -> &'static Bluetooth {
        self.bluetooth
    }

    /// Whether the person lets phones find the device. They find it when nobody has the radio for something else.
    pub fn set_phones(&self, has_phones: bool) {
        self.change(|now| now.table.set_phones(has_phones));
    }

    /// Who the device is to the phones. One that is there keeps the old name until it leaves.
    pub fn set_me(&self, me: Me) {
        self.change(|now| now.table.set_me(me));
    }

    /// The level, and what `battery::state` says.
    pub fn set_battery(&self, level: u8, state: u8) {
        self.change(|now| now.battery = Some((level, state)));
    }

    /// While something must not be disturbed, such as an update, nothing is in the air.
    pub fn set_closed(&self, is_closed: bool) {
        self.change(|now| now.table.set_closed(is_closed));
    }

    /// Whether there is a card to read pairings from and to write them to. Not while the device is locked, so that nobody
    /// gets in with a card of their own. Say it again when another card came.
    pub fn set_card(&self, has_card: bool) {
        self.change(|now| (now.has_card, now.is_new_card) = (has_card, has_card));
    }

    /// Goes out until it is taken back with none, beside whatever else there is.
    pub fn set_beacon(&self, of: BeaconOf, beacon: Option<Beacon>) {
        self.change(|now| {
            let before = now.table.beacon();
            now.table.set_beacon(of, beacon);
            // What was said of the one before does not count for this one.
            now.is_beacon_refused &= now.table.beacon() == before;
        });
    }

    /// Why the beacon of this one does not go out, or would not.
    pub fn silent(&self, of: BeaconOf) -> Option<Silent> {
        if matches!(self.bluetooth.now(), State::Broken(_)) {
            return Some(Silent::NoStack);
        }
        self.look(|now| match of {
            _ if now.table.is_closed() => Some(Silent::InUse),
            BeaconOf::Find if now.table.has_app_beacon() => Some(Silent::InUse),
            BeaconOf::Find | BeaconOf::App => now.is_beacon_refused.then_some(Silent::CannotDoIt),
        })
    }

    /// Ready when [`Roles::silent`] is another than `known`.
    pub fn poll_silent(&self, cx: &mut Context<'_>, of: BeaconOf, known: Option<Silent>) -> Poll<Option<Silent>> {
        self.wake_me(cx);
        let silent = self.silent(of);
        if silent == known { Poll::Pending } else { Poll::Ready(silent) }
    }

    /// Takes the radio, by the name that a person reads. See [`Table::take`].
    pub fn take(&self, who: &str, what: Use, takes_over: bool) -> Result<Hold<'_>, Taken> {
        let claim = self.change(|now| now.table.take(who, what, takes_over))?;
        self.wake();
        Ok(Hold { roles: self, claim, has_layout: false })
    }

    /// [`Roles::take`] for the app that the person has open and that a key of theirs began, so it takes over. `layout` is
    /// what is in it when it is something of its own. None when there is no room for that.
    pub fn take_for_app(&self, who: &str, app: AppUse, layout: &Layout) -> Option<Result<Hold<'_>, Taken>> {
        let has_layout = matches!(app.what, AppRole::Own);
        if has_layout && !self.bluetooth.set_layout(Some(layout)) {
            return None;
        }
        let hold = self.take(who, Use::App(app), true);
        if hold.is_err() {
            self.bluetooth.set_layout(None);
        }
        Some(hold.map(|mut hold| {
            hold.has_layout = has_layout;
            hold
        }))
    }

    /// Forgets who paired with this app, and with no other, before anything begins that was not on yet. False while that
    /// of another app is still to be done.
    pub fn forget_app(&self, folder: AppFolder) -> bool {
        let forgets = self.change(|now| *now.forgets.get_or_insert(folder));
        forgets == folder
    }

    /// Whether somebody has it, for something else than the phones.
    pub fn is_taken(&self) -> bool {
        self.look(|now| now.table.claim().is_some())
    }

    /// Takes the radio from who has this name. False when it is not the one that has it.
    pub fn free(&self, who: &str) -> bool {
        let is_the_one = self.change(|now| now.table.free(who));
        self.wake();
        is_the_one
    }

    /// One of those that paired, from the first on, and whether it is here.
    pub fn paired(&self, at: usize) -> Option<(Paired, bool)> {
        self.look(|now| now.roster.at(at).map(|known| (known, now.here == Some(known.number))))
    }

    /// How many times something here was another way, from 1 on. Whoever asks is woken at the next one.
    pub fn changes(&self, cx: &Context<'_>) -> u32 {
        self.wake_me(cx);
        self.look(|now| now.changes)
    }

    /// What a person has to know of, once.
    pub fn take_trouble(&self) -> Option<Trouble> {
        self.look(|now| now.trouble.take())
    }

    /// Forgets who paired. It ends the role that is on for a moment, because only one at rest lets go of its pairings.
    ///
    /// It is called again with the same until it is ready. Whoever stops to do so finds it done all the same, once it
    /// has begun.
    pub fn poll_forget(&self, cx: &mut Context<'_>, which: Which) -> Poll<Result<(), LinkTrouble>> {
        self.wake_me(cx);
        let heard = self.look(|now| match now.errand {
            Errand::Done(done, result, _) if done == which => {
                now.errand = Errand::Nothing;
                Some(result)
            }
            Errand::Nothing => {
                now.errand = Errand::Asked(which);
                self.asked.signal(());
                None
            }
            Errand::Asked(_) | Errand::Doing(_) | Errand::Done(..) => None,
        });
        if heard.is_some() {
            // Somebody else may want to forget another one.
            self.wake();
        }
        heard.map_or(Poll::Pending, Poll::Ready)
    }

    /// Makes the changes, for as long as the device is on. There is one of this, by the [`Giver`]. The date is what the
    /// device shows.
    pub async fn run(&self, giver: Giver, shelf: Shelf<'_>, date: &dyn Fn() -> Stamp) -> ! {
        let roster = Roster::read(shelf.store());
        self.look(|now| now.roster = roster);
        let mut owner = Owner {
            roles: self,
            giver,
            shelf,
            date,
            on: Wish::Nothing,
            keeps: None,
            then: None,
            beacon: None,
            battery: None,
            has_session: false,
            wants_list: false,
        };
        loop {
            let task = poll_fn(|cx| owner.poll_task(cx)).await;
            owner.carry_out(task).await;
        }
    }

    fn look<T>(&self, look: impl FnOnce(&mut Now) -> T) -> T {
        look(&mut self.now.borrow_mut())
    }

    fn change<T>(&self, change: impl FnOnce(&mut Now) -> T) -> T {
        let result = self.look(change);
        self.asked.signal(());
        result
    }

    /// Once something here is another way than now, also the [`State`].
    pub fn wake_me(&self, cx: &Context<'_>) {
        self.waiting.borrow_mut().register(cx.waker());
    }

    /// Something is another way for those who wait.
    fn wake(&self) {
        self.look(|now| now.changes = now.changes.checked_add(1).unwrap_or(1));
        self.waiting.borrow_mut().wake();
    }
}

impl Hold<'_> {
    pub fn standing(&self) -> Standing {
        let state = self.roles.bluetooth.now();
        self.roles.look(|now| {
            if now.table.claim() != Some(self.claim) {
                Standing::Lost
            } else if now.given == Some(self.claim) || matches!(state, State::Broken(_)) {
                Standing::Has(state)
            } else {
                Standing::Waits
            }
        })
    }

    /// Ready when it is another one than `known`.
    pub fn poll_standing(&self, cx: &mut Context<'_>, known: Standing) -> Poll<Standing> {
        self.roles.wake_me(cx);
        let standing = self.standing();
        if standing == known { Poll::Pending } else { Poll::Ready(standing) }
    }

    pub async fn changed(&self, known: Standing) -> Standing {
        poll_fn(|cx| self.poll_standing(cx, known)).await
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if self.has_layout {
            self.roles.bluetooth.set_layout(None);
        }
        self.roles.change(|now| now.table.give_back(self.claim));
    }
}

/// What the owner does next. It is done to its end before the next one begins.
#[derive(Clone, Copy)]
enum Task {
    /// Asks who paired.
    List,
    /// Keeps the pairings on the sheet.
    Keep,
    /// The files on a new card get what is new here. When it has the pairings of another firmware for what is on, that ends
    /// and begins again with them.
    MeetTheCard,
    End,
    /// Ends what is on, and begins what is wanted.
    Change,
    /// Only the second core can take one out, and it has to run for that.
    Forget(Paired),
    /// Whether it is out.
    Forgotten(Paired, bool),
    ForgetAll,
    /// Who paired with the app that [`Now::forgets`] has.
    ForgetApp,
}

/// What [`Roles::run`] knows.
struct Owner<'a> {
    roles: &'a Roles,
    giver: Giver,
    shelf: Shelf<'a>,
    date: &'a dyn Fn() -> Stamp,
    on: Wish,
    /// Whose the pairings on the sheet are, when what is new there is known from then on.
    keeps: Option<Whose>,
    /// Comes before all others.
    then: Option<Task>,
    /// What the driver was told last.
    beacon: Option<Beacon>,
    battery: Option<(u8, u8)>,
    has_session: bool,
    /// The pairings may be others than in the roster.
    wants_list: bool,
}

/// What is done where the pairings are, in one go.
#[derive(Default)]
struct Visit {
    has_card: bool,
    /// The files that get what is new here.
    writes: [bool; Book::ALL.len()],
    /// The card may have other pairings for this one.
    meets: Option<Book>,
    forgets: Option<AppFolder>,
    clears: bool,
    /// Gets keys, and puts the pairings of `whose` on the sheet.
    opens: bool,
    whose: Option<Whose>,
    /// What is new there is known from then on.
    keeps: bool,
}

impl Owner<'_> {
    fn poll_task(&mut self, cx: &mut Context<'_>) -> Poll<Task> {
        let roles = self.roles;
        loop {
            if let Some(task) = self.then.take().or_else(|| self.look()) {
                return Poll::Ready(task);
            }
            let has_rung = roles.asked.poll_wait(cx).is_ready();
            let is_another = self.giver.poll_changed(cx).is_ready();
            let heard = roles.bluetooth.poll_news(cx, |said| {
                (said.are_pairings_new || said.is_beacon_refused).then(|| mem::take(&mut said.is_beacon_refused))
            });
            if let Poll::Ready(true) = heard {
                roles.look(|now| now.is_beacon_refused = true);
            }
            if !has_rung && !is_another && heard.is_pending() {
                if let Errand::Done(.., until) = roles.look(|now| now.errand) {
                    embassy_time_driver::schedule_wake(until.as_ticks(), cx.waker());
                }
                return Poll::Pending;
            }
        }
    }

    /// Does what is over at once, and says what is due after that.
    fn look(&mut self) -> Option<Task> {
        let roles = self.roles;
        let state = roles.bluetooth.now();
        if self.look_who_is_here(state) {
            return Some(Task::List);
        }
        let task = roles.look(|now| {
            match now.errand {
                Errand::Done(.., until) if Instant::now() >= until => now.errand = Errand::Nothing,
                Errand::Asked(which) => {
                    now.errand = Errand::Doing(which);
                    // It would begin again by itself, and an app has to know when what it is ends.
                    now.table.end_app();
                    let task = match which {
                        Which::All => Some(Task::ForgetAll),
                        Which::One(number) => now.roster.get(number).map(Task::Forget),
                    };
                    if task.is_some() {
                        return task;
                    }
                    now.answer(Err(LinkTrouble::NotFound));
                }
                _ => {}
            }
            if now.forgets.is_some() {
                return Some(Task::ForgetApp);
            }
            if mem::take(&mut now.is_new_card) {
                return Some(Task::MeetTheCard);
            }
            let beacon = now.table.beacon();
            if beacon != self.beacon {
                now.is_beacon_refused = false;
                self.giver.beacon(beacon);
                self.beacon = beacon;
            }
            if now.battery != self.battery {
                self.giver.battery(now.battery);
                self.battery = now.battery;
            }
            let change = now.table.change(&self.on, state.device().is_some());
            now.given = now.table.claim().filter(|_| change.is_none());
            (change.is_some() && !matches!(state, State::Broken(_))).then_some(Task::Change)
        });
        roles.wake();
        task.or_else(|| roles.bluetooth.news().are_pairings_new.then_some(Task::Keep))
    }

    /// Whether the second core has to say who paired.
    fn look_who_is_here(&mut self, state: State) -> bool {
        let is_there = matches!(state, State::Paired(_));
        if !is_there && self.has_session {
            let date = (self.date)();
            self.change_roster(|now| {
                if let Some(here) = now.here.take() {
                    now.roster.see(here, date);
                }
            });
        }
        self.wants_list |= is_there && !self.has_session;
        self.has_session = is_there;
        let is_on = !matches!(state, State::Starting | State::Resting | State::Broken(_));
        is_on && self.on.book().is_some() && mem::take(&mut self.wants_list)
    }

    async fn carry_out(&mut self, task: Task) {
        let roles = self.roles;
        let there = if let State::Paired(device) = roles.bluetooth.now() { Some(device) } else { None };
        let (wish, mut visit, ends) = self.plan(&task);
        if ends {
            self.on = Wish::Nothing;
            roles.look(|now| now.given = None);
            let is_there = self.giver.give(Gives::Rest).await;
            if !is_there && matches!(task, Task::Change | Task::Forget(_) | Task::Forgotten(..)) {
                return self.answer(Err(LinkTrouble::Failed));
            }
        }
        let mut tries = TRIES;
        while let Some(wait) = self.keep(&mut visit, &mut tries) {
            Timer::after(wait).await;
        }
        if visit.clears && self.shelf.clear().is_err() {
            return self.answer(Err(LinkTrouble::Failed));
        }
        let mut keys = None;
        if visit.opens || visit.has_card && visit.has_work() {
            keys = errand(|here| self.visit(here, &visit)).await;
        }
        if visit.opens {
            let role = match task {
                // This way nobody finds the device meanwhile.
                Task::Forget(_) => Some(Role::Alone),
                // Somebody may want something else since the card was asked.
                _ => wish.role(roles.about, ROOM as u16).filter(|_| roles.look(|now| now.table.wish()) == wish),
            };
            match (role, keys) {
                (Some(role), Some(keys)) => {
                    if let Task::Change = task {
                        (self.on, self.wants_list) = (wish, wish.book().is_some());
                    }
                    self.giver.give(Gives::Be(role, keys)).await;
                }
                (Some(_), None) if matches!(task, Task::Change) => Timer::after(AGAIN_AFTER).await,
                _ => {}
            }
        }
        let asks = match task {
            Task::List => self.on.book(),
            Task::Forget(paired) if keys.is_some() => {
                self.giver.forget(paired.device);
                Some(paired.book)
            }
            _ => None,
        };
        let is_listed = asks.is_some() && self.giver.give(Gives::List).await;
        match task {
            Task::List => {
                if let Some(book) = asks.filter(|_| is_listed) {
                    self.take_over(book, there);
                }
            }
            Task::Keep => self.wants_list = true,
            Task::MeetTheCard | Task::End | Task::Change => {}
            Task::Forget(_) if keys.is_none() => self.answer(Err(LinkTrouble::Failed)),
            Task::Forget(paired) => {
                let is_gone = is_listed && !self.giver.look_at_the_list(|devices| devices.has(paired.device));
                self.then = Some(Task::Forgotten(paired, is_gone));
            }
            Task::Forgotten(_, false) => self.answer(Err(LinkTrouble::Failed)),
            Task::Forgotten(paired, true) => {
                self.change_roster(|now| now.roster.forget(paired.number));
                self.answer(Ok(()));
            }
            Task::ForgetAll => {
                self.change_roster(|now| {
                    now.roster.clear();
                    now.here = None;
                });
                self.answer(Ok(()));
            }
            Task::ForgetApp => roles.look(|now| now.forgets = None),
        }
    }

    /// What is wanted now, what this needs of the shelf, and whether the role ends before that.
    fn plan(&self, task: &Task) -> (Wish, Visit, bool) {
        let (wish, app, has_card) = self.roles.look(|now| (now.table.wish(), now.forgets, now.has_card));
        let mut visit = Visit { has_card, ..Visit::default() };
        let ends = match task {
            Task::List | Task::Keep => false,
            Task::MeetTheCard => {
                (visit.writes, visit.meets) = ([true; _], self.on.book());
                false
            }
            Task::End | Task::Forgotten(..) => true,
            Task::Change => {
                (visit.opens, visit.whose) = (wish != Wish::Nothing, Whose::of(&wish));
                visit.keeps = wish.keeps_devices();
                true
            }
            Task::Forget(paired) => {
                (visit.opens, visit.whose, visit.keeps) = (true, Some(Whose::Book(paired.book)), true);
                true
            }
            Task::ForgetAll => {
                visit.clears = true;
                true
            }
            Task::ForgetApp => {
                visit.forgets = app;
                // A phone that is here for something else stays.
                self.on.app().is_some_and(|on| Some(on.folder) == app)
            }
        };
        (wish, visit, ends)
    }

    /// Keeps the pairings on the sheet, wherever that is, and forgets those of an app. When the store has no room yet, it
    /// says how long to wait until this is called again, for as long as that is worth it.
    fn keep(&mut self, visit: &mut Visit, tries: &mut u32) -> Option<Duration> {
        let bluetooth = self.roles.bluetooth;
        if bluetooth.news().are_pairings_new {
            // The second core waits for it.
            let Some(mut known) = Known::try_take() else { return Some(Duration::from_ticks(1)) };
            bluetooth.news().are_pairings_new = false;
            if let Some(whose) = &self.keeps
                && let Some(sheet) = known.sheet()
            {
                match (self.shelf.keep(whose, sheet), whose) {
                    (Ok(is_new), Whose::Book(book)) => visit.writes[*book as usize] |= is_new,
                    (Ok(_), Whose::App(_)) => {}
                    (Err(Unkept::NotYet), _) if *tries > 0 => {
                        *tries -= 1;
                        bluetooth.news().are_pairings_new = true;
                        return Some(AGAIN_AFTER);
                    }
                    (Err(_), Whose::Book(book)) => self.say(Trouble::Unkept(*book)),
                    (Err(_), Whose::App(_)) => self.say(Trouble::UnkeptOfApp),
                }
            }
        }
        match self.shelf.forget_app(visit.forgets.as_ref()?) {
            Ok(()) => {}
            Err(Unkept::NotYet) if *tries > 0 => {
                *tries -= 1;
                return Some(AGAIN_AFTER);
            }
            Err(_) => {
                self.say(Trouble::NotForgottenByApp);
                visit.forgets = None;
            }
        }
        None
    }

    /// Where the files are. It gives the keys of what it opened. None when there are no random numbers: keys that somebody
    /// could guess protect nobody, so the role waits.
    fn visit(&mut self, here: Stand<'_>, visit: &Visit) -> Option<RootKeys> {
        if visit.has_card {
            for book in Book::ALL.into_iter().filter(|book| visit.writes[*book as usize]) {
                self.write(here, book);
            }
            if let Some(book) = visit.meets
                && self.shelf.has_another(here, book)
            {
                self.then = Some(Task::End);
            }
            if let Some(folder) = &visit.forgets {
                self.shelf.delete_files_of_app(here, folder);
            }
            if visit.clears {
                self.shelf.clear_card(here);
            }
        }
        if !visit.opens {
            return None;
        }
        // Nothing is on, so nobody has it.
        let mut known = here.wait(Known::take()).ok()?;
        self.keeps = visit.whose.filter(|_| visit.keeps);
        let opened = match &visit.whose {
            Some(whose) => self.shelf.open(here, whose, visit.has_card, known.sheet()?),
            None => Opened::default(),
        };
        if let Some(trouble) = opened.trouble {
            self.say(trouble);
        }
        let keys = match opened.keys {
            Some(keys) => keys,
            None => {
                let keys = here.wait(self.roles.random.root_keys()).ok()?;
                let keys = keys.inspect_err(|fault| defmt::warn!("there are no keys for Bluetooth: {}", fault)).ok()?;
                let sheet = known.sheet()?;
                begin(keys, sheet);
                // An app that nobody pairs with takes no room.
                if let Some(whose @ Whose::Book(book)) = &visit.whose
                    && self.shelf.keep(whose, sheet).is_err()
                {
                    self.say(Trouble::Unkept(*book));
                }
                keys
            }
        };
        self.roles.bluetooth.news().are_pairings_new = opened.is_new;
        drop(known);
        if let Some(Whose::Book(book)) = visit.whose
            && visit.has_card
        {
            self.write(here, book);
        }
        Some(keys)
    }

    fn write(&mut self, here: Stand<'_>, book: Book) {
        if self.shelf.write(here, book).is_err() {
            // It is on the device, and gets there with the next change or the next card.
            defmt::warn!("the pairings are not on the card");
        }
    }

    fn say(&self, trouble: Trouble) {
        self.roles.look(|now| now.trouble = Some(trouble));
        self.roles.wake();
    }

    /// What the second core said last of an open book.
    fn take_over(&mut self, book: Book, there: Option<Device>) {
        let date = (self.date)();
        self.change_roster(|now| {
            let here = self.giver.look_at_the_list(|devices| now.roster.update(book, devices, there, date));
            // Once it was found it stays that one, until it leaves.
            now.here = here.or(now.here.filter(|_| there.is_some()));
        });
    }

    fn change_roster(&self, change: impl FnOnce(&mut Now)) {
        let kept = self.roles.look(|now| {
            change(now);
            now.roster.keep(self.shelf.store())
        });
        if kept.is_err() {
            defmt::warn!("there is no room for the list of who paired");
        }
    }

    fn answer(&self, result: Result<(), LinkTrouble>) {
        self.roles.look(|now| now.answer(result));
        self.roles.wake();
    }
}

impl Now {
    /// Whoever asked for it hears of it. Nobody did when a role could not begin.
    fn answer(&mut self, result: Result<(), LinkTrouble>) {
        if let Errand::Doing(which) = self.errand {
            self.errand = Errand::Done(which, result, Instant::now() + HEARD_WITHIN);
        }
    }
}

impl Visit {
    const fn has_work(&self) -> bool {
        let [phones, remote, scripts] = self.writes;
        phones || remote || scripts || self.clears || self.forgets.is_some()
    }
}
