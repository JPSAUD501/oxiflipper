// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose, and where it is: the shell has it, the store of the device keeps it, and a card can bring it
//! from Momentum.
//!
//! - All settings are one value in the store, with a [record](form) for each that is not as on a new device.
//! - The files of Momentum's own settings are taken over once, and never written. What the person chose here stays, and
//!   what is as on a new device with Momentum was no choice.
//! - A copy of the settings has all that was set here too, in [a file of ours](oxiflipper_update::OWN). It is read only
//!   when the copy came back. Then everything is as it was when the copy was made, also what was as on a new device.
//! - Two files are of both firmwares, so each reads what the other writes: the options of BadUSB and the name of the
//!   remote. When only one side changed since they were the same, that side counts. When both did, it is the choice that
//!   was made here.
//! - What only the person may change is never taken from a card without a yes, because anybody can write a file. The yes and
//!   the no are for those that the question showed. The card has the others, and is read again for the next question. So
//!   without the card there is no question, and with another one it begins anew.
//! - All settings of all areas have room there: [`longest`] counts it from the settings themselves.
//!
//! [`Choices`] stands between the task that has the shell, which calls [`Choices::turn`], and the one that has the files,
//! which calls [`Choices::read`]. Only names and values go from one to the other, so what knows the files of a card is all
//! behind `read`, in `card`, `old` and `shared`. The firmware has that as a piece that comes from the card itself.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod form;
mod kept;
mod old;
mod shared;
mod which;

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    mem,
    task::{Context, Poll},
};

use oxiflipper_design::Text;
use oxiflipper_old_settings::File as OldFile;
use oxiflipper_ports::{Chosen, Store, Unkept, WakerSlot};
use oxiflipper_ui::{App, Arrival, Guest, Reply, Shell, options::LONGEST};

use form::{Named, Number, Piece, Record, Search, Value, name_of};
use kept::{Asks, Kept, Short};

pub use card::Said;
pub use kept::{AFTER_RESET, NAME, longest};
pub use which::Which;

/// Why the files are read.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    /// Something was chosen here that belongs into one of the files of both firmwares.
    Changed,
    /// The card is another one, or the device started.
    Card,
    /// The person took back what a copy has. So where that is other than what was taken over before, it counts more than
    /// what was chosen here.
    Restored,
}

/// The screens for what a card leaves to say. The area that has them gives them.
#[derive(Clone, Copy)]
pub struct Guests {
    /// A file of settings that cannot be read was put aside. It is about the path that it has now.
    pub unreadable: &'static dyn Guest,
    /// Whether the settings of the card count that only the person may change: see [`Arrival::settings`].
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
    is_gone: Cell<bool>,
    /// What the shell has of each file of both firmwares, in short, when it was kept last.
    in_files: Cell<[u32; Which::ALL.len()]>,
    /// What is in the store does not count any more, whatever the shell says.
    is_stale: Cell<bool>,
    /// Somebody waits until the store has all that was chosen, and is woken then.
    is_awaited: Cell<bool>,
    copier: WakerSlot,
    /// The number in the name that each file got when it was put aside, until the person knows. 0 is for none.
    unreadable: RefCell<[u8; FILES]>,
    question: RefCell<Question>,
    visits: Cell<Visits>,
}

/// Those that can be put aside: the old ones, and after them the ones of both firmwares.
const FILES: usize = OldFile::ALL.len() + Which::ALL.len();

/// What the card that is in asks the person. It grows while the files are read.
struct Question {
    /// Before this one.
    asks: Asks,
    /// All else was taken over before.
    is_rest: bool,
    /// What the person sees, when there is something to ask.
    arrival: Option<Arrival>,
    /// How many that only the person may change the files had so far.
    count: u16,
    /// As many are answered with this one.
    until: u16,
    /// There are more than it has room for.
    has_more: bool,
    /// The files were all gone through.
    is_whole: bool,
    /// What our own file had so far. The rest was as on a new device.
    named: Named,
}

impl Question {
    const fn after(asks: Asks, is_rest: bool) -> Self {
        let named = Named::NONE;
        Self { asks, is_rest, arrival: None, count: 0, until: 0, has_more: false, is_whole: false, named }
    }

    const NONE: Self = Self::after(Asks::NONE, false);

    /// The next one that only the person may change. `counts` is whether a yes would change anything.
    fn meet(&mut self, name: &str, value: &str, counts: bool, guest: Option<&'static dyn Guest>) {
        self.count += 1;
        if self.count <= self.asks.answered || self.has_more {
            return;
        }
        if counts {
            let is_first = self.arrival.is_none();
            let mut arrival = self.arrival.take().or_else(|| guest.map(Arrival::new));
            let has_room = arrival.as_mut().is_some_and(|arrival| arrival.add_setting(name, value));
            self.arrival = arrival.filter(|_| has_room || !is_first);
            self.has_more = !has_room;
        }
        if !self.has_more {
            self.until = self.count;
        }
    }
}

/// What the shell shows for us, by its numbers.
#[derive(Clone, Copy)]
struct Visits {
    /// With the place of the file and the number in its name.
    unreadable: Option<(u32, usize, u8)>,
    asks: Option<u32>,
    unkept: Option<u32>,
    /// It was said that something is not kept.
    is_failing: bool,
}

/// What a card has goes to the shell over this, one after the other, and the answer goes back.
enum Desk {
    Free,
    Offered(Offer),
    Answered(Piece),
}

enum Offer {
    /// The files of old settings come next, or our own, with `is_rest` only for what they still ask.
    Begins { asks: Asks, is_rest: bool },
    /// Some settings that the card has.
    Some(Piece, Takes),
    /// That was all of our own.
    OwnEnds,
    /// The files of old settings were all gone through, and these are they, in short.
    Taken(u32),
    /// What this setting is here. There is no answer in a build without its area.
    Show(Number),
    /// The card and the shell have the same of this now, in short.
    Same { which: Which, sum: u32 },
}

/// Which of the settings of a card count.
#[derive(Clone, Copy)]
enum Takes {
    /// As the files say that began, and what only the person may change is asked.
    AsBegun,
    /// This file is read for as long as there is a device, so nobody is asked, and what only the person may change stays.
    Shared { wins: bool },
}

impl Visits {
    const NONE: Self = Self { unreadable: None, asks: None, unkept: None, is_failing: false };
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
            is_gone: Cell::new(false),
            in_files: Cell::default(),
            is_stale: Cell::new(false),
            is_awaited: Cell::new(false),
            copier: WakerSlot::new(),
            unreadable: RefCell::new([0; FILES]),
            question: RefCell::new(Question::NONE),
            visits: Cell::new(Visits::NONE),
        }
    }

    /// Gives the shell what the store has. It is for the start, before [`Shell::start_up`].
    pub fn bring_back<A: App>(shell: &mut Shell<A>, store: &dyn Store) {
        kept::bring_back(shell, store);
        shell.settings_are_kept(shell.settings_in_short());
    }

    /// Asks whoever has the files to read them again. Whoever changed them calls it, such as a restore.
    pub fn read_again(&self, why: Why) {
        self.why.set(self.why.get().max(Some(why)));
        self.card.wake();
    }

    /// Waits until somebody asked for it, and says why.
    pub async fn asked(&self) -> Why {
        poll_fn(|cx| {
            self.card.register(cx.waker());
            self.why.take().map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    /// The card is not there any more, so what it asks the person goes with it. Another one begins anew, and so does this one
    /// when it comes back.
    pub fn card_is_gone(&self) {
        self.is_gone.set(true);
        self.shell.wake();
    }

    /// Waits until a card has something for the shell or is gone, which then needs a [`turn`](Self::turn). On a locked device that is
    /// so until it is open, so whoever has the shell only asks this while it is.
    pub async fn waits(&self) {
        poll_fn(|cx| {
            self.shell.register(cx.waker());
            let is_offered = matches!(&*self.desk.borrow(), Desk::Offered(_));
            if is_offered || self.is_gone.get() || self.is_awaited.get() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// Takes what a card has, and keeps what changed. It is for each time that the shell did something.
    ///
    /// A locked device takes nothing, because who puts the card in may not be who can open it. With [`Unkept::NotYet`] the
    /// next turn tries it again, so whoever turns the device off takes one more after the store has written.
    pub fn turn<A: App>(&self, shell: &mut Shell<A>, store: &dyn Store, guests: Option<&Guests>) -> Result<(), Unkept> {
        if !shell.is_locked() {
            self.hear(shell);
            // An answer that came before the card went counts.
            if self.is_gone.take() {
                self.ask_anew(shell, Asks::NONE, false);
            }
            self.answer_card(shell, guests);
            if let Some(guests) = guests {
                self.visit(shell, store, guests);
            }
        }
        let changed = if self.is_awaited.get() { shell.settings_to_keep_now() } else { shell.has_settings_to_keep() };
        if !self.is_stale.get() && changed.is_none() {
            self.all_is_kept();
            return Ok(());
        }
        self.keep(shell, store, changed)
    }

    /// Apart, as what is taken from a card: a question that goes away can lead on through the whole shell, and nothing of
    /// this is to be on the stack below that.
    #[inline(never)]
    fn keep<A: App>(&self, shell: &mut Shell<A>, store: &dyn Store, changed: Option<u32>) -> Result<(), Unkept> {
        let result = kept::keep(store, &self.kept.borrow(), shell);
        self.is_stale.set(result == Err(Unkept::NotYet));
        if self.is_stale.get() {
            return result;
        }
        shell.settings_are_kept(changed.unwrap_or_else(|| shell.settings_in_short()));
        let now = in_files(shell);
        if self.in_files.replace(now) != now {
            self.read_again(Why::Changed);
        }
        self.all_is_kept();
        result
    }

    fn all_is_kept(&self) {
        if self.is_awaited.take() {
            self.copier.wake();
        }
    }

    fn answer_card<A: App>(&self, shell: &mut Shell<A>, guests: Option<&Guests>) {
        let begins = match &*self.desk.borrow() {
            Desk::Offered(Offer::Begins { asks, is_rest }) => Some((*asks, *is_rest)),
            Desk::Offered(_) => None,
            _ => return,
        };
        let answer = match begins {
            Some((asks, is_rest)) => {
                self.ask_anew(shell, asks, is_rest);
                Piece::EMPTY
            }
            None => self.take_from(shell, guests),
        };
        self.desk.replace(Desk::Answered(answer));
        self.card.wake();
    }

    /// Takes what the card has on the desk, and gives what it wants to know.
    #[inline(never)]
    fn take_from<A: App>(&self, shell: &mut Shell<A>, guests: Option<&Guests>) -> Piece {
        let mut answer = Piece::EMPTY;
        let Desk::Offered(offer) = self.desk.replace(Desk::Free) else { return answer };
        match offer {
            // That is a question of its own.
            Offer::Begins { .. } => {}
            Offer::Some(piece, takes) => {
                let mut question = self.question.borrow_mut();
                let mut search = Search::new(shell);
                piece.each(&mut |Record(number, value)| {
                    let Some(known) = search.find(number) else { return };
                    let mut room = Text::EMPTY;
                    let Some(value) = value.say(known.row.kind, &mut room) else { return };
                    if let Takes::AsBegun = takes {
                        question.named.add(known.at);
                    }
                    self.take(shell, &mut question, takes, name_of(&known).as_str(), value, guests);
                });
            }
            Offer::OwnEnds => {
                let mut question = self.question.borrow_mut();
                for known in shell.walk() {
                    if question.named.has(known.at) {
                        continue;
                    }
                    let (name, mut first) = (name_of(&known), None);
                    // One that has its first value already is passed over, unless only the person may change it, because
                    // those are counted.
                    shell.find_setting(name.as_str(), &mut |setting| {
                        let counts = setting.now != setting.first || setting.is_only_for_person;
                        first = counts.then(|| Text::<LONGEST>::of(setting.first));
                    });
                    if let Some(first) = first {
                        self.take(shell, &mut question, Takes::AsBegun, name.as_str(), first.as_str(), guests);
                    }
                }
                drop(question);
                // The files of Momentum came back too, and are not to be taken over on top of this.
                let old = self.kept.borrow().old().unwrap_or(0);
                self.end_question(old);
            }
            Offer::Taken(what) => self.end_question(what),
            Offer::Show(number) => shell.each_setting(&mut |group, setting| {
                if Number::of_setting(group, setting.key) == number {
                    answer.put(Record(number, Value::text(setting.now)));
                }
            }),
            Offer::Same { which, sum } => {
                let mut kept = self.kept.borrow_mut();
                if kept.shared(which) != Some(sum) {
                    kept.set_shared(which, sum);
                    self.is_stale.set(true);
                }
            }
        }
        answer
    }

    /// Takes one setting of a card, or puts it into the question.
    fn take<A: App>(
        &self,
        shell: &mut Shell<A>,
        question: &mut Question,
        takes: Takes,
        name: &str,
        value: &str,
        guests: Option<&Guests>,
    ) {
        let (wins, is_rest) = match takes {
            Takes::AsBegun => (question.asks.of.wins(), question.is_rest),
            Takes::Shared { wins } => (wins, false),
        };
        let wanted = Wanted::of(shell, name, value, wins);
        if wanted.is_only_for_person {
            if let Takes::AsBegun = takes {
                question.meet(name, value, wanted.counts, guests.map(|guests| guests.asks));
            }
        } else if wanted.counts && !is_rest {
            shell.bring_back(name, value);
            self.is_stale.set(true);
        }
    }

    /// All files were gone through, and `old` are those of Momentum in short.
    fn end_question(&self, old: u32) {
        let mut question = self.question.borrow_mut();
        question.is_whole = true;
        let is_open = question.arrival.is_some() || question.has_more;
        self.went_through(Some(old), is_open.then_some(question.asks));
    }

    /// The files of old settings were gone through until here.
    fn went_through(&self, old: Option<u32>, asks: Option<Asks>) {
        let mut kept = self.kept.borrow_mut();
        if (kept.old(), kept.asks()) != (old, asks) {
            kept.set_old(old);
            kept.set_asks(asks);
            self.is_stale.set(true);
        }
    }

    #[inline(never)]
    fn begin_question(&self, asks: Asks, is_rest: bool) {
        self.question.replace(Question::after(asks, is_rest));
    }

    /// What was asked before is not to be answered any more.
    fn ask_anew<A: App>(&self, shell: &mut Shell<A>, asks: Asks, is_rest: bool) {
        self.begin_question(asks, is_rest);
        let mut visits = self.visits.get();
        if let Some(number) = visits.asks.take() {
            shell.withdraw(number);
        }
        self.visits.set(visits);
    }

    /// Takes what the person said.
    fn hear<A: App>(&self, shell: &mut Shell<A>) {
        let mut visits = self.visits.get();
        let numbers = [visits.unreadable.map(|(number, ..)| number), visits.asks, visits.unkept];
        while let Some((number, reply)) = shell.reply(|number| numbers.contains(&Some(number))) {
            // On a locked device nobody read it, so it comes again when the device is open.
            let is_read = reply != Reply::Locked;
            if visits.asks.take_if(|mine| *mine == number).is_some() {
                match reply {
                    Reply::Yes(_) => self.answer(shell, true),
                    Reply::No => self.answer(shell, false),
                    // Then the card asks when it is read the next time.
                    Reply::Right | Reply::NotAnswered | Reply::NotDone(_) => self.question.borrow_mut().arrival = None,
                    Reply::Locked => {}
                }
            } else if let Some((_, place, aside)) = visits.unreadable.take_if(|(mine, ..)| *mine == number) {
                let unread = &mut self.unreadable.borrow_mut()[place];
                if !is_read && *unread == 0 {
                    *unread = aside;
                }
            } else if visits.unkept.take_if(|mine| *mine == number).is_some() {
                visits.is_failing = is_read;
            }
        }
        self.visits.set(visits);
    }

    /// Lets come what there is to say.
    fn visit<A: App>(&self, shell: &mut Shell<A>, store: &dyn Store, guests: &Guests) {
        let mut visits = self.visits.get();
        let mut unreadable = self.unreadable.borrow_mut();
        let paths = OldFile::ALL.map(OldFile::path).into_iter().chain(Which::ALL.map(Which::path));
        let first = paths.zip(unreadable.iter_mut()).enumerate().find(|(_, (_, number))| **number != 0);
        if visits.unreadable.is_none()
            && let Some((place, (path, number))) = first
            && let Some(arrival) = Arrival::new(guests.unreadable).about(aside(path, *number).as_str())
            && let Ok(visit) = shell.come(arrival)
        {
            visits.unreadable = Some((visit, place, mem::take(number)));
        }
        if !store.is_failing() {
            visits.is_failing = false;
        } else if !visits.is_failing
            && let Ok(number) = shell.come(Arrival::new(guests.unkept))
        {
            (visits.unkept, visits.is_failing) = (Some(number), true);
        }
        let question = self.question.borrow();
        if visits.asks.is_none()
            && let Some(arrival) = question.arrival.as_ref().filter(|_| question.is_whole)
        {
            visits.asks = shell.come(arrival.clone()).ok();
        }
        self.visits.set(visits);
    }

    /// The answer is for what the question showed, and the card is read again for the next one.
    fn answer<A: App>(&self, shell: &mut Shell<A>, is_yes: bool) {
        let Question { arrival, asks, until, has_more, .. } = self.question.replace(Question::NONE);
        if is_yes {
            let settings = arrival.iter().flat_map(Arrival::settings);
            settings.for_each(|(name, value)| shell.bring_back(name, value));
            self.is_stale.set(true);
        }
        let old = self.kept.borrow().old();
        self.went_through(old, has_more.then_some(Asks { answered: until, ..asks }));
        if has_more {
            self.read_again(Why::Card);
        }
    }
}

impl Chosen for Choices {
    fn keep_now(&self) {
        self.is_awaited.set(true);
        self.shell.wake();
    }

    fn poll_kept(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.copier.register(cx.waker());
        if self.is_awaited.get() { Poll::Pending } else { Poll::Ready(()) }
    }

    fn restored(&self) {
        self.read_again(Why::Restored);
    }
}

/// What the shell has of each file of both firmwares, in short.
fn in_files<A: App>(shell: &Shell<A>) -> [u32; Which::ALL.len()] {
    let mut shorts = [Short::new(); Which::ALL.len()];
    shell.each_setting(&mut |group, setting| {
        if let Some(which) = Which::of(group, setting.key) {
            shorts[which as usize] = shorts[which as usize].with(setting.key.as_bytes()).with(setting.now.as_bytes());
        }
    });
    shorts.map(Short::sum)
}

/// What a value of a card is for the setting with this name.
struct Wanted {
    /// It would change something, and may. `wins` is whether it does so also where something was chosen here.
    counts: bool,
    is_only_for_person: bool,
}

impl Wanted {
    fn of<A: App>(shell: &Shell<A>, name: &str, value: &str, wins: bool) -> Self {
        let mut wanted = Self { counts: false, is_only_for_person: false };
        shell.find_setting(name, &mut |setting| {
            let counts = setting.now != value && (wins || setting.now == setting.first);
            wanted = Self { counts, is_only_for_person: setting.is_only_for_person };
        });
        wanted
    }
}

/// Where a file is once it could not be read, as the person knows it.
fn aside(path: &str, number: u8) -> Text<64> {
    Text::from_format(format_args!("/ext/{path}.old{number}"))
}
