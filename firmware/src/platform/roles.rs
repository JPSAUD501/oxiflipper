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

use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    signal::Signal,
    waitqueue::MultiWakerRegistration,
};
use embassy_time::{Duration, Instant, Timer, with_deadline};
use oxiflipper_bluetooth::{Beacon, RootKeys};
use oxiflipper_ports::{LinkTrouble, Silent, Unkept};
use oxiflipper_second_core::{
    About, AppFolder, AppUse, BeaconOf, Book, Claim, Device, Known as Paired, Layout, Me, Role, Roster, Sheet, Shelf,
    Table, Taken, Trouble, Use, Wish,
};
use oxiflipper_storage::Stamp;

use crate::{
    bluetooth::{Bluetooth, Giver, ROOM, State},
    random::Random,
    second_core::Known,
};

/// How many can wait for something here at once. When there are more, all of them look again.
const WAITING: usize = 6;
/// Who asked for something hears of it at once. What is not heard by then has nobody who waits for it.
const HEARD_WITHIN: Duration = Duration::from_secs(1);
/// A role that could not begin is tried again then.
const AGAIN_AFTER: Duration = Duration::from_secs(1);
/// How often a book that the store has no room for yet is given to it again, once a second.
const TRIES: u32 = 5;

pub struct Roles {
    bluetooth: &'static Bluetooth,
    random: &'static Random,
    about: About,
    now: Mutex<Raw, RefCell<Now>>,
    /// Something is wanted, or was heard.
    asked: Signal<Raw, ()>,
    waiting: Mutex<Raw, RefCell<MultiWakerRegistration<WAITING>>>,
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
    Done(Which, Result<(), LinkTrouble>),
}

/// Somebody has the radio, until this is dropped or another took it.
pub struct Hold<'r> {
    roles: &'r Roles,
    claim: Claim,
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
            now: Mutex::new(RefCell::new(now)),
            asked: Signal::new(),
            waiting: Mutex::new(RefCell::new(MultiWakerRegistration::new())),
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
        Ok(Hold { roles: self, claim })
    }

    /// [`Roles::take`] for the app that the person has open and that a key of theirs began, so it takes over. `layout` is
    /// what is in it when it is something of its own.
    pub fn take_for_app(&self, who: &str, app: AppUse, layout: &Layout) -> Result<Hold<'_>, Taken> {
        self.bluetooth.set_layout(layout);
        self.take(who, Use::App(app), true)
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
        self.look(|now| now.roster.iter().nth(at).map(|known| (*known, now.here == Some(known.number))))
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
        self.look(|now| match now.errand {
            Errand::Done(done, result) if done == which => {
                now.errand = Errand::Nothing;
                self.asked.signal(());
                Poll::Ready(result)
            }
            Errand::Nothing => {
                now.errand = Errand::Asked(which);
                self.asked.signal(());
                Poll::Pending
            }
            Errand::Asked(_) | Errand::Doing(_) | Errand::Done(..) => Poll::Pending,
        })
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
            beacon: None,
            battery: None,
            has_session: false,
            wants_list: false,
        };
        loop {
            owner.step().await;
        }
    }

    fn look<T>(&self, look: impl FnOnce(&mut Now) -> T) -> T {
        self.now.lock(|now| look(&mut now.borrow_mut()))
    }

    fn change<T>(&self, change: impl FnOnce(&mut Now) -> T) -> T {
        let result = self.look(change);
        self.asked.signal(());
        result
    }

    /// Once something here is another way than now, also the [`State`].
    pub fn wake_me(&self, cx: &Context<'_>) {
        self.waiting.lock(|waiting| waiting.borrow_mut().register(cx.waker()));
    }

    /// Something is another way for those who wait.
    fn wake(&self) {
        self.look(|now| now.changes = now.changes.checked_add(1).unwrap_or(1));
        self.waiting.lock(|waiting| waiting.borrow_mut().wake());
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
        self.roles.change(|now| now.table.give_back(self.claim));
    }
}

/// What the owner waits for.
enum Due {
    /// Something is another way.
    Look,
    BeaconRefused,
    /// What is on the sheet changed.
    Paired,
}

/// What [`Roles::run`] knows.
struct Owner<'a> {
    roles: &'a Roles,
    giver: Giver,
    shelf: Shelf<'a>,
    date: &'a dyn Fn() -> Stamp,
    on: Wish,
    /// What the driver was told last.
    beacon: Option<Beacon>,
    battery: Option<(u8, u8)>,
    has_session: bool,
    /// The pairings may be others than in the roster.
    wants_list: bool,
}

impl Owner<'_> {
    /// Does one thing that is due, or waits until something is.
    async fn step(&mut self) {
        let roles = self.roles;
        self.look_who_is_here().await;
        roles.wake();
        if let Some(which) = roles.look(Now::next_errand) {
            let result = self.forget(which).await;
            self.answer(which, result).await;
            return;
        }
        if let Some(folder) = roles.look(|now| now.forgets) {
            self.forget_app(&folder).await;
            roles.look(|now| now.forgets = None);
            return;
        }
        if roles.look(|now| mem::take(&mut now.is_new_card)) {
            self.meet_the_card().await;
        }

        let state = roles.bluetooth.now();
        let (beacon, battery, change) = roles.look(|now| {
            let change = now.table.change(&self.on, state.device().is_some());
            now.given = now.table.claim().filter(|_| change.is_none());
            (now.table.beacon(), now.battery, change)
        });
        if beacon != self.beacon {
            roles.look(|now| now.is_beacon_refused = false);
            self.giver.beacon(beacon);
            self.beacon = beacon;
        }
        if let Some((level, state)) = battery
            && battery != self.battery
        {
            self.giver.battery(level, state);
            self.battery = battery;
        }
        if let Some(wish) = change
            && !matches!(state, State::Broken(_))
        {
            self.become_what(wish).await;
            return;
        }

        roles.wake();
        match poll_fn(|cx| self.poll_due(cx)).await {
            Due::Look => {}
            Due::BeaconRefused => roles.look(|now| now.is_beacon_refused = true),
            Due::Paired => {
                let (sheet, _) = self.giver.sheet().await;
                self.keep_what_paired(self.on, sheet).await;
                self.wants_list = true;
            }
        }
    }

    fn poll_due(&mut self, cx: &mut Context<'_>) -> Poll<Due> {
        let (roles, bluetooth) = (self.roles, self.roles.bluetooth);
        if bluetooth.pairings_changed.poll_wait(cx).is_ready() {
            return Poll::Ready(Due::Paired);
        }
        if bluetooth.beacon_refused.poll_wait(cx).is_ready() {
            return Poll::Ready(Due::BeaconRefused);
        }
        let is_due = roles.asked.poll_wait(cx).is_ready() || self.giver.poll_changed(cx).is_ready();
        if is_due { Poll::Ready(Due::Look) } else { Poll::Pending }
    }

    async fn become_what(&mut self, wish: Wish) {
        if !self.rest().await {
            return;
        }
        let Some(role) = wish.role(self.roles.about, ROOM as u16) else { return };
        let keys = match wish.app() {
            Some(app) => self.open_app(&app.folder).await,
            None => self.open(wish.book()).await,
        };
        let Some(keys) = keys else {
            Timer::after(AGAIN_AFTER).await;
            return;
        };
        // Somebody may want something else since the card was asked.
        if self.roles.look(|now| now.table.wish()) == wish {
            (self.on, self.wants_list) = (wish, wish.book().is_some());
            self.giver.be(role, keys).await;
        }
    }

    /// Ends the role, and keeps what changed last. False when there is no Bluetooth.
    async fn rest(&mut self) -> bool {
        let was = mem::replace(&mut self.on, Wish::Nothing);
        self.roles.look(|now| now.given = None);
        if !self.giver.rest().await {
            return false;
        }
        let (sheet, is_new) = self.giver.sheet().await;
        if is_new {
            self.keep_what_paired(was, sheet).await;
        }
        true
    }

    /// Puts the pairings of a book on the sheet, or none, and gives what they come from. Only while it rests.
    async fn open(&mut self, book: Option<Book>) -> Option<RootKeys> {
        let has_card = self.roles.look(|now| now.has_card);
        let (mut known, _) = self.giver.sheet().await;
        let sheet = known.sheet()?;
        let Some(book) = book else {
            sheet.fill(0);
            return self.root_keys().await;
        };
        let (keys, mut trouble) = self.shelf.open(book, has_card, sheet).await;
        let keys = match keys {
            Some(keys) => keys,
            None => {
                let keys = self.root_keys().await?;
                if self.shelf.begin(book, keys, sheet).is_err() {
                    trouble = Some(Trouble::Unkept(book));
                }
                keys
            }
        };
        drop(known);
        self.say(trouble);
        self.write(book).await;
        Some(keys)
    }

    async fn open_app(&mut self, folder: &AppFolder) -> Option<RootKeys> {
        let has_card = self.roles.look(|now| now.has_card);
        let (mut known, _) = self.giver.sheet().await;
        let sheet = known.sheet()?;
        if let Some(keys) = self.shelf.open_app(folder, has_card, sheet).await {
            return Some(keys);
        }
        let keys = self.root_keys().await?;
        self.shelf.begin_app(keys, sheet);
        Some(keys)
    }

    async fn forget_app(&mut self, folder: &AppFolder) {
        // A phone that is here for something else stays.
        if self.on.app().is_some_and(|app| app.folder == *folder) {
            self.rest().await;
        }
        let has_card = self.roles.look(|now| now.has_card);
        let mut left = TRIES;
        let forgotten = loop {
            let forgotten = self.shelf.forget_app(folder, has_card).await;
            if forgotten != Err(Unkept::NotYet) || left == 0 {
                break forgotten;
            }
            left -= 1;
            Timer::after_secs(1).await;
        };
        if forgotten.is_err() {
            self.say(Some(Trouble::NotForgottenByApp));
        }
    }

    /// Keeps the pairings of a role that has some, wherever they are kept.
    async fn keep_what_paired(&mut self, role: Wish, known: Known) {
        let Some(app) = role.app() else {
            return self.keep(role.book().filter(|_| role.keeps_devices()), known).await;
        };
        if let Some(Err(_)) = self.keep_with(known, |shelf, sheet| shelf.keep_app(&app.folder, sheet)).await {
            self.say(Some(Trouble::UnkeptOfApp));
        }
    }

    /// None when there are no random numbers. Keys that somebody could guess protect nobody, so the role waits.
    async fn root_keys(&self) -> Option<RootKeys> {
        let keys = self.roles.random.root_keys().await;
        keys.inspect_err(|fault| defmt::warn!("there are no keys for Bluetooth: {}", fault)).ok()
    }

    /// Keeps an open book, on the device and then on the card.
    async fn keep(&mut self, book: Option<Book>, known: Known) {
        let Some(book) = book else { return };
        match self.keep_with(known, |shelf, sheet| shelf.keep(book, sheet)).await {
            None | Some(Ok(false)) => {}
            Some(Ok(true)) => self.write(book).await,
            Some(Err(_)) => self.say(Some(Trouble::Unkept(book))),
        }
    }

    /// Tries `keep` until the store has room for it, or for as long as that is worth it. None when there is no sheet.
    async fn keep_with(
        &mut self,
        mut known: Known,
        keep: impl Fn(&mut Shelf<'_>, &mut Sheet) -> Result<bool, Unkept>,
    ) -> Option<Result<bool, Unkept>> {
        let mut left = TRIES;
        loop {
            let kept = keep(&mut self.shelf, known.sheet()?);
            // The second core waits for it.
            drop(known);
            if kept != Err(Unkept::NotYet) || left == 0 {
                return Some(kept);
            }
            left -= 1;
            Timer::after_secs(1).await;
            (known, _) = self.giver.sheet().await;
        }
    }

    async fn write(&mut self, book: Book) {
        if self.roles.look(|now| now.has_card)
            && let Err(error) = self.shelf.write(book).await
        {
            // It is on the device, and gets there with the next change or the next card.
            defmt::warn!("the pairings are not on the card: {}", defmt::Debug2Format(&error));
        }
    }

    fn say(&self, trouble: Option<Trouble>) {
        if trouble.is_some() {
            self.roles.look(|now| now.trouble = trouble);
            self.roles.wake();
        }
    }

    /// Its files get what is new here. When it has the pairings of another firmware for what is on, that begins again
    /// with them.
    async fn meet_the_card(&mut self) {
        for book in Book::ALL {
            self.write(book).await;
        }
        if let Some(book) = self.on.book()
            && self.shelf.has_another(book).await
        {
            self.rest().await;
        }
    }

    async fn look_who_is_here(&mut self) {
        let state = self.roles.bluetooth.now();
        let there = if let State::Paired(device) = state { Some(device) } else { None };
        if there.is_none() && self.has_session {
            let date = (self.date)();
            self.roles.look(|now| {
                if let Some(here) = now.here.take() {
                    now.roster.see(here, date);
                }
            });
            self.keep_the_roster();
        }
        self.wants_list |= there.is_some() && !self.has_session;
        self.has_session = there.is_some();

        let is_on = !matches!(state, State::Starting | State::Resting | State::Broken(_));
        if let Some(book) = self.on.book()
            && is_on
            && mem::take(&mut self.wants_list)
            && let Some(devices) = self.giver.list().await
        {
            self.take_over(book, &devices, there);
        }
    }

    fn take_over(&mut self, book: Book, devices: &[Option<Device>], there: Option<Device>) {
        let date = (self.date)();
        self.roles.look(|now| {
            let here = now.roster.update(book, devices, there, date);
            // Once it was found it stays that one, until it leaves.
            now.here = here.or(now.here.filter(|_| there.is_some()));
        });
        self.keep_the_roster();
    }

    fn keep_the_roster(&self) {
        let roster = self.roles.look(|now| now.roster.clone());
        if roster.keep(self.shelf.store()).is_err() {
            defmt::warn!("there is no room for the list of who paired");
        }
    }

    async fn forget(&mut self, which: Which) -> Result<(), LinkTrouble> {
        // It would begin again by itself, and an app has to know when what it is ends.
        self.roles.look(|now| now.table.end_app());
        let number = match which {
            Which::One(number) => number,
            Which::All => {
                // Without Bluetooth they can still be forgotten.
                self.rest().await;
                let has_card = self.roles.look(|now| now.has_card);
                self.shelf.clear(has_card).await.map_err(|_| LinkTrouble::Failed)?;
                self.roles.look(|now| {
                    now.roster.clear();
                    now.here = None;
                });
                self.keep_the_roster();
                return Ok(());
            }
        };
        let paired = self.roles.look(|now| now.roster.get(number).copied()).ok_or(LinkTrouble::NotFound)?;
        if !self.rest().await {
            return Err(LinkTrouble::Failed);
        }
        let keys = self.open(Some(paired.book)).await.ok_or(LinkTrouble::Failed)?;
        // Only the second core can take one out, and it has to run for that. This way nobody finds the device meanwhile.
        self.giver.be(Role::Alone, keys).await;
        self.giver.forget(paired.device);
        let left = self.giver.list().await;
        if !self.giver.rest().await {
            return Err(LinkTrouble::Failed);
        }
        let (sheet, is_new) = self.giver.sheet().await;
        if is_new {
            self.keep(Some(paired.book), sheet).await;
        }
        let left = left.filter(|left| !left.contains(&Some(paired.device))).ok_or(LinkTrouble::Failed)?;
        self.take_over(paired.book, &left, None);
        Ok(())
    }

    async fn answer(&self, which: Which, result: Result<(), LinkTrouble>) {
        self.roles.look(|now| now.errand = Errand::Done(which, result));
        self.roles.wake();
        let until = Instant::now() + HEARD_WITHIN;
        while self.roles.look(|now| matches!(now.errand, Errand::Done(..)))
            && with_deadline(until, self.roles.asked.wait()).await.is_ok()
        {}
        self.roles.look(|now| {
            if let Errand::Done(..) = now.errand {
                now.errand = Errand::Nothing;
            }
        });
        self.roles.wake();
    }
}

impl Now {
    fn next_errand(&mut self) -> Option<Which> {
        let Errand::Asked(which) = self.errand else { return None };
        self.errand = Errand::Doing(which);
        Some(which)
    }
}
