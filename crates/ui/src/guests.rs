// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself, over whatever the person sees: the question of a program that wants to be paired, a battery that
//! is almost empty, an alarm. Each is a [`Guest`], which an area has on its card, and an [`Arrival`] is one time that it
//! comes, with what it is about and who asked. No room of an area is needed for it, so there is always place for one. The
//! rules of which one is seen, and when, are here and in the shell, and no area has any of them.

use core::fmt::Write as _;

use oxiflipper_design::{Action, Cue, Icon, Key, Name, Picture, Scroll, Signal, Text, Touch, step};
use oxiflipper_protocol::oxi::{Operation, ProblemCode};

use crate::{
    app::{Nature, Says},
    area::Spot,
    options::Setting,
    shown::{Notice, Shown},
    words::{Both, Language, common},
};

/// A yes that led nowhere is over, and whoever asked is not told to ask once more.
const CAN_ASK_AGAIN: Both = Both("It can ask again", "Pode pedir de novo");

/// How much it matters, from less to more. When several wait, the one that matters most comes first, and then the one that
/// waits longest. One that matters more also takes the place of one that is on, which comes again afterwards.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rank {
    /// The person should know. It waits while something is sent, while a program acts, behind the lock, and on a screen
    /// that [`keeps_notices`](crate::Nature::keeps_notices).
    Notice,
    /// Somebody waits for an answer that only the person can give. On a locked device it is over at once, because nobody
    /// is there.
    Question,
    /// It is for now, wherever the person is. It comes over the lock too, and opens nothing there.
    Alarm,
}

/// Gives each setting of the device and of its areas, with the name of its group.
pub type Everything<'a> = &'a dyn Fn(&mut dyn FnMut(&'static str, &Setting<'_>));

/// A screen that comes by itself. It is one value in the program, and all that is different from one time to the next is in
/// the [`Arrival`].
pub trait Guest: Sync {
    /// The name of the area that it is of. The name of its screen begins with it.
    fn area(&self) -> &'static str;

    fn rank(&self) -> Rank;

    /// How long it stands when nobody answers, in milliseconds. It is counted from when the person sees it, unless it
    /// [counts down](Guest::left).
    fn lasts(&self) -> Option<u32> {
        match self.rank() {
            Rank::Notice => None,
            Rank::Question => Some(60_000),
            Rank::Alarm => Some(600_000),
        }
    }

    /// Whether it comes over a program that has the display, because it cannot wait until that is done. Anything else is
    /// only felt then, once.
    fn cannot_wait(&self) -> bool {
        self.rank() == Rank::Alarm
    }

    /// For one that counts down: how much of what it [`lasts`](Guest::lasts) was left when it came, in milliseconds. That
    /// goes on behind the lock and under what matters more, because it is about the device and not about the person. Its
    /// picture shows it, with [`Shown::left`].
    fn left(&self, _: &Arrival) -> Option<u32> {
        None
    }

    /// Whether Right is a third answer, which is [`Reply::Right`]. Its picture says which one, as `right` of its view. Not
    /// for an alarm, where any arrow is a yes, nor for one with rows.
    fn takes_right(&self) -> bool {
        false
    }

    /// What says that it is there to who is not looking. A question has its own.
    fn signal(&self) -> Signal {
        if self.rank() == Rank::Alarm { Signal::Alarm } else { Signal::Attention }
    }

    /// Whether the number that belongs to it is how many seconds it still stands. It is brought up to date by itself.
    fn counts_down(&self) -> bool {
        false
    }

    /// How it is said, where that is more than the signal is for. See [`Nature::cue`].
    fn cue(&self) -> Option<Cue> {
        None
    }

    /// How many rows there are to choose from. The last one is the yes. With one there is only OK, for the yes.
    fn count(&self) -> usize {
        1
    }

    /// Shows it once, as an area shows a screen. What the yes does says so: it `commits`, or it `sends`.
    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, language: Language);

    /// Where a yes leads, for all but an alarm. The key that said it opens that screen and begins what it does there, as in any list. Without
    /// one, whoever let this come does what is to be done, and the display says [`Guest::done`] for a moment.
    fn opens(&self, _: &Arrival) -> Option<Spot> {
        None
    }

    /// Where Down leads, for one with more to know about it than its message has room for: the `more` of its picture. It
    /// counts as a yes, because the person saw it. Not for an alarm.
    fn more(&self, _: &Arrival) -> Option<Spot> {
        None
    }

    /// Which of the rows shows more about it, for a question that nobody should answer without that. OK there is no answer.
    /// The one after the last is Down, for a message that says so with its `more`.
    fn details(&self) -> Option<usize> {
        None
    }

    /// What that row shows. Back leads to the question again.
    fn show_details(&self, _: &Arrival, _: &Scroll, _: Everything<'_>, _: &mut Shown<'_>, _: Language) {}

    /// What is said after the yes to a question.
    fn done(&self) -> Both {
        common::ALLOWED
    }

    /// Whoever asked says what came of the yes, with a screen of its own, because a yes alone does not do it: the phone
    /// decides too. Then nothing is said here.
    fn is_followed(&self) -> bool {
        false
    }

    /// It brings the computer or the phone that the screen under it may wait for, as the code of a pairing does. So it comes
    /// over that one at once, whoever asked for what it does.
    fn pairs(&self) -> bool {
        false
    }

    /// The operation that it is the question for, when that needs the yes of the person: see [`Operation::needs_yes`].
    fn operation(&self) -> Option<Operation> {
        None
    }
}

/// A [`Guest`] as the pictures of the documentation and the checks that go over all of them see it. It is apart, so that
/// nothing of it is in a device.
pub trait Posed: Guest {
    /// It comes, with made-up things in it.
    fn scene(&'static self) -> Arrival;
}

/// One time that a [`Guest`] comes.
#[derive(Clone)]
pub struct Arrival {
    guest: &'static dyn Guest,
    /// The program, phone or computer that wants it, by its name. Empty when the device itself does.
    pub who: Text<32>,
    /// What it is about, by the name that the person knows it by.
    pub thing: Text<{ Self::LONGEST }>,
    /// A number that belongs to it: the digits to compare, the percent that are left.
    pub number: u32,
}

impl Arrival {
    /// The longest name that it can be about, in bytes.
    pub const LONGEST: usize = 128;

    pub fn new(guest: &'static dyn Guest) -> Self {
        Self { guest, who: Text::default(), thing: Text::default(), number: 0 }
    }

    /// There is none for a name that does not fit, because nobody says yes to half of one.
    pub fn from(self, who: &str) -> Option<Self> {
        Some(Self { who: Text::whole(who)?, ..self })
    }

    /// The same goes for this name.
    pub fn about(self, thing: &str) -> Option<Self> {
        Some(Self { thing: Text::whole(thing)?, ..self })
    }

    pub fn with(self, number: u32) -> Self {
        Self { number, ..self }
    }

    /// The most settings that one question can be about, which is as many as a person reads before they answer.
    pub const MOST_SETTINGS: usize = 8;

    /// Adds a setting to what this asks about, by its whole name and with the value that it would get. There is a line for
    /// each, "lock.usb on", and its number counts them. Without room for all of the line it is as it was, and says so.
    pub fn add_setting(&mut self, name: &str, value: &str) -> bool {
        let mut thing = self.thing.clone();
        let is_one_line = !value.contains('\n');
        if self.number as usize == Self::MOST_SETTINGS || !is_one_line || writeln!(thing, "{name} {value}").is_err() {
            return false;
        }
        (self.thing, self.number) = (thing, self.number + 1);
        true
    }

    /// Those that were added, each with its name and its value.
    pub fn settings(&self) -> impl Iterator<Item = (&str, &str)> {
        self.thing.as_str().lines().filter_map(|line| line.split_once(' '))
    }

    pub fn guest(&self) -> &'static dyn Guest {
        self.guest
    }

    /// How much of its time is left, in milliseconds, for one that counts down and came at `since`.
    fn left(&self, since: u32, now: u32) -> Option<u32> {
        self.guest.left(self).map(|left| left.saturating_sub(now.wrapping_sub(since)))
    }

    /// The same as a part of what it lasts, from 0 to 100, for its picture.
    pub(crate) fn percent_left(&self, since: u32, now: u32) -> Option<u8> {
        let (left, whole) = (self.left(since, now)?, self.guest.lasts()?);
        let percent = u64::from(left) * 100 / u64::from(whole.max(1));
        u8::try_from(percent.min(100)).ok()
    }
}

/// A yes of the person, on the device. Like a [`Permit`](crate::Permit) it is only made by a key and cannot be copied, so
/// what needs one takes it: see [`Shell::ask`](crate::Shell::ask).
#[derive(PartialEq, Eq, Debug)]
pub struct Yes {
    pub(crate) operation: Option<Operation>,
}

/// What the person said, for whoever let it come.
#[derive(PartialEq, Eq, Debug)]
pub enum Reply {
    Yes(Yes),
    /// Back is a no, too, and for an alarm it is a little later.
    No,
    /// The third answer, of one that [takes](Guest::takes_right) it.
    Right,
    /// Nobody was there for as long as it stood.
    NotAnswered,
    /// The device is locked, or locked before there was an answer.
    Locked,
    /// It was a yes, and what it leads to did not open.
    NotDone(ProblemCode),
}

/// How long the display says what came of it, in milliseconds.
const SAID: u32 = 1_200;
/// That it came too late has more to read.
const SAID_LATE: u32 = 2_000;

enum State {
    Waits,
    Answered(Reply),
    /// Nobody waits for the reply any more.
    Told,
}

struct Slot {
    number: u32,
    /// When it came.
    since: u32,
    arrival: Arrival,
    state: State,
}

impl Slot {
    const fn waits(&self) -> bool {
        matches!(self.state, State::Waits)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Asks {
        selected: usize,
    },
    Details,
    Done,
    /// Whoever asked did not wait.
    Expired,
    /// What the yes leads to did not open.
    NotDone {
        is_full: bool,
    },
}

/// The one that is on.
#[derive(Clone, Copy)]
struct On {
    number: u32,
    since: u32,
    stage: Stage,
}

/// What a touch did.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the spot in")]
pub(crate) enum Next {
    Stay,
    Moved,
    /// It says something else: more about it, or what came of it.
    Says,
    /// It asks again.
    Asks,
    Opens(Spot),
    Leaves,
}

#[derive(Default)]
pub(crate) struct Guests {
    slots: [Option<Slot>; Self::MOST],
    on: Option<On>,
    /// In the details of the one that is on.
    scroll: Scroll,
    last: u32,
}

impl Guests {
    /// How many can be there at once, with those whose reply nobody asked for yet.
    const MOST: usize = 4;

    /// Gives it a number, by which whoever let it come knows the reply.
    pub fn add(&mut self, arrival: Arrival, now: u32) -> Result<u32, ProblemCode> {
        let on = self.on.map(|on| on.number);
        // A reply that nobody asked for in all that time is not waited for.
        let is_free = |slot: &Option<Slot>| slot.as_ref().is_none_or(|slot| !slot.waits() && Some(slot.number) != on);
        let empty = self.slots.iter().position(Option::is_none);
        let place = empty.or_else(|| self.slots.iter().position(is_free)).ok_or(ProblemCode::Busy)?;
        self.last = self.last.wrapping_add(1).max(1);
        self.slots[place] = Some(Slot { number: self.last, since: now, arrival, state: State::Waits });
        Ok(self.last)
    }

    fn slot(&self, number: u32) -> Option<&Slot> {
        self.slots.iter().flatten().find(|slot| slot.number == number)
    }

    fn slot_mut(&mut self, number: u32) -> Option<&mut Slot> {
        self.slots.iter_mut().flatten().find(|slot| slot.number == number)
    }

    fn tidy(&mut self) {
        let on = self.on.map(|on| on.number);
        for slot in &mut self.slots {
            if slot.as_ref().is_some_and(|slot| matches!(slot.state, State::Told) && Some(slot.number) != on) {
                *slot = None;
            }
        }
    }

    /// The next reply that nobody was given yet, of those that are `wanted`.
    pub fn reply(&mut self, wanted: impl Fn(u32) -> bool) -> Option<(u32, Reply)> {
        let mut slots = self.slots.iter_mut().flatten();
        let slot = slots.find(|slot| wanted(slot.number) && matches!(slot.state, State::Answered(_)))?;
        let number = slot.number;
        let State::Answered(reply) = core::mem::replace(&mut slot.state, State::Told) else { return None };
        self.tidy();
        Some((number, reply))
    }

    fn answer(&mut self, number: u32, reply: Reply) {
        if let Some(slot) = self.slot_mut(number).filter(|slot| slot.waits()) {
            slot.state = State::Answered(reply);
        }
    }

    /// Whoever let it come does not wait any more. It says whether the person sees that it is another screen now.
    pub fn withdraw(&mut self, number: u32, now: u32) -> bool {
        let Some(slot) = self.slot_mut(number).filter(|slot| slot.waits()) else { return false };
        slot.state = State::Told;
        let is_question = slot.arrival.guest.rank() == Rank::Question;
        let is_on = self.on.is_some_and(|on| on.number == number);
        if is_on {
            self.on = is_question.then_some(On { number, since: now, stage: Stage::Expired });
        }
        self.tidy();
        is_on
    }

    /// The device locks, and nobody answers there. What is only to be known waits.
    pub fn lock(&mut self) {
        let is_question = |slot: &&mut Slot| slot.waits() && slot.arrival.guest.rank() == Rank::Question;
        { self.slots.iter_mut().flatten().filter(is_question) }
            .for_each(|slot| slot.state = State::Answered(Reply::Locked));
        self.on = self.on.filter(|_| self.rank() == Some(Rank::Alarm));
        self.tidy();
    }

    /// It comes again later.
    pub fn step_aside(&mut self) {
        self.on = None;
        self.tidy();
    }

    /// What it was for came without an answer, so nobody waits for one and there is nothing to say.
    pub fn is_settled(&mut self) {
        if let Some(on) = self.on.take()
            && let Some(slot) = self.slot_mut(on.number)
        {
            slot.state = State::Told;
        }
        self.tidy();
    }

    fn here(&self) -> Option<(On, &Arrival)> {
        self.here_since().map(|(on, arrival, _)| (on, arrival))
    }

    /// With when it came, which is before the person saw it.
    fn here_since(&self) -> Option<(On, &Arrival, u32)> {
        let on = self.on?;
        self.slot(on.number).map(|slot| (on, &slot.arrival, slot.since))
    }

    pub const fn is_on(&self) -> bool {
        self.on.is_some()
    }

    /// Whether the one that is on [does](Guest::pairs).
    pub fn pairs(&self) -> bool {
        self.here().is_some_and(|(_, arrival)| arrival.guest.pairs())
    }

    pub fn rank(&self) -> Option<Rank> {
        self.here().map(|(_, arrival)| arrival.guest.rank())
    }

    /// Those that nobody answered yet, the one that is on too, and when each came.
    pub fn unanswered(&self) -> impl Iterator<Item = (&Arrival, u32)> {
        self.slots.iter().flatten().filter(|slot| slot.waits()).map(|slot| (&slot.arrival, slot.since))
    }

    fn waiting(&self) -> impl Iterator<Item = &Slot> {
        let on = self.on.map(|on| on.number);
        self.slots.iter().flatten().filter(move |slot| slot.waits() && Some(slot.number) != on)
    }

    /// Of those that wait, the one that matters most, and of several the one that came first.
    #[inline(never)]
    fn first(&self, cannot_wait: bool) -> Option<(u32, &'static dyn Guest)> {
        let mut first: Option<(u32, &'static dyn Guest)> = None;
        for slot in self.waiting() {
            let (number, guest) = (slot.number, slot.arrival.guest);
            let goes_first = first.is_none_or(|(other, there)| {
                guest.rank() > there.rank() || (guest.rank() == there.rank() && number < other)
            });
            if goes_first && (!cannot_wait || guest.cannot_wait()) {
                first = Some((number, guest));
            }
        }
        first
    }

    /// The one that comes next, if it may take the place of the one that is on.
    pub fn next(&self) -> Option<(u32, &'static dyn Guest)> {
        self.first(false).filter(|(_, guest)| self.rank().is_none_or(|on| guest.rank() > on))
    }

    /// The same, of those that come over a program that has the display.
    pub fn next_over_lent(&self) -> Option<(u32, &'static dyn Guest)> {
        self.first(true)
    }

    /// The lock says so, without what it is.
    pub fn is_waiting(&self) -> bool {
        self.waiting().next().is_some()
    }

    pub fn open(&mut self, number: u32, now: u32) {
        // One that nobody waits for has nothing more to say.
        self.on = Some(On { number, since: now, stage: Stage::Asks { selected: 0 } });
        self.tidy();
    }

    pub fn nature(&self) -> Option<Nature> {
        self.here().map(|(on, arrival)| match on.stage {
            Stage::Asks { .. } | Stage::Details => nature(arrival.guest),
            Stage::Done => Nature { says: Says::Signal(Signal::Done), ..Nature::STILL },
            Stage::Expired | Stage::NotDone { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
        })
    }

    pub fn show(&self, everything: Everything<'_>, to: &mut Shown<'_>, language: Language, now: u32) {
        let Some((on, arrival, since)) = self.here_since() else { return };
        let to = &mut to.of_guest(arrival, since, now);
        let close = Some(Action::press(common::CLOSE.of(language)));
        let (name, icon, words, body, action) = match on.stage {
            Stage::Asks { selected } => return arrival.guest.show(arrival, selected, to, language),
            Stage::Details => return arrival.guest.show_details(arrival, &self.scroll, everything, to, language),
            Stage::Done => ("done", Icon::Check, arrival.guest.done(), Both("", ""), None),
            Stage::Expired => ("expired", Icon::Clock, common::EXPIRED, Both("", ""), close),
            Stage::NotDone { is_full: true } => {
                ("failed", Icon::Warning, common::TOO_MANY, common::GO_BACK_A_FEW, close)
            }
            Stage::NotDone { is_full: false } => ("failed", Icon::Warning, common::FAILED, CAN_ASK_AGAIN, close),
        };
        let title = if arrival.who.as_str().is_empty() { arrival.thing.as_str() } else { arrival.who.as_str() };
        let (heading, body) = (words.of(language), body.of(language));
        to.notice(name, &Notice { action, ..Notice::new(Name(title), Picture::Icon(icon), heading, body) });
    }

    /// A held Back is a no as well, and goes on to do what it always does.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, now: u32) -> Next {
        let Some((on, arrival)) = self.here() else { return Next::Leaves };
        if on.stage == Stage::Details && touch != Touch::Hold(Key::Back) {
            if touch == Touch::Press(Key::Back) {
                let guest = arrival.guest;
                let selected = guest.details().unwrap_or(0).min(guest.count().saturating_sub(1));
                self.on = Some(On { since: now, stage: Stage::Asks { selected }, ..on });
                return Next::Asks;
            }
            self.scroll.touch(touch);
            return Next::Stay;
        }
        if on.stage == Stage::Details {
            return self.say_no(on.number);
        }
        let Stage::Asks { selected } = on.stage else {
            return if matches!(touch, Touch::Press(_) | Touch::Hold(_)) { self.leave() } else { Next::Stay };
        };
        let (guest, count) = (arrival.guest, arrival.guest.count());
        let is_question = guest.rank() == Rank::Question;
        let is_arrow = matches!(touch, Touch::Press(key) if !matches!(key, Key::Ok | Key::Back));
        match touch {
            _ if is_ok && selected + 1 >= count => {
                // An alarm may be over the lock.
                if let Some(spot) = guest.opens(arrival).filter(|_| guest.rank() != Rank::Alarm) {
                    return Next::Opens(spot);
                }
                self.say_yes(on.number, guest);
                if is_question && !guest.is_followed() {
                    self.on = Some(On { since: now, stage: Stage::Done, ..on });
                    return Next::Says;
                }
                self.leave()
            }
            _ if guest.details().is_some_and(|row| match touch {
                Touch::Press(Key::Down) => row >= count,
                _ => is_ok && row == selected,
            }) =>
            {
                self.scroll = Scroll::default();
                self.on = Some(On { stage: Stage::Details, ..on });
                Next::Says
            }
            _ if is_ok => self.say_no(on.number),
            Touch::Press(Key::Down)
                if guest.rank() != Rank::Alarm
                    && let Some(spot) = guest.more(arrival) =>
            {
                Next::Opens(spot)
            }
            Touch::Press(Key::Back) | Touch::Hold(Key::Back) => self.say_no(on.number),
            Touch::Press(Key::Right) if guest.takes_right() => {
                self.answer(on.number, Reply::Right);
                self.leave()
            }
            // Who reaches for it in the dark finds any key but Back.
            _ if is_arrow && guest.rank() == Rank::Alarm => {
                self.say_yes(on.number, guest);
                self.leave()
            }
            Touch::Press(_) | Touch::Repeat(_) if count > 1 => {
                self.on = Some(On { stage: Stage::Asks { selected: step(selected, count, touch) }, ..on });
                Next::Moved
            }
            _ => Next::Stay,
        }
    }

    /// The place that a yes led to is there.
    pub fn opened(&mut self) {
        if let Some((on, arrival)) = self.here() {
            let guest = arrival.guest;
            self.say_yes(on.number, guest);
        }
        self.leave();
    }

    /// It did not open.
    pub fn not_opened(&mut self, code: ProblemCode, now: u32) {
        if let Some((on, _)) = self.here() {
            self.answer(on.number, Reply::NotDone(code));
            self.on =
                Some(On { since: now, stage: Stage::NotDone { is_full: code == ProblemCode::TooManyOpen }, ..on });
        }
    }

    fn say_yes(&mut self, number: u32, guest: &dyn Guest) {
        self.answer(number, Reply::Yes(Yes { operation: guest.operation() }));
    }

    fn say_no(&mut self, number: u32) -> Next {
        self.answer(number, Reply::No);
        self.leave()
    }

    fn leave(&mut self) -> Next {
        self.on = None;
        self.tidy();
        Next::Leaves
    }

    /// See [`Guest::counts_down`].
    fn count_down(&mut self, now: u32) {
        let Some(on) = self.on.filter(|on| matches!(on.stage, Stage::Asks { .. })) else { return };
        let Some(Slot { arrival, .. }) = self.slot_mut(on.number) else { return };
        if let Some(lasts) = arrival.guest.lasts().filter(|_| arrival.guest.counts_down()) {
            arrival.number = lasts.saturating_sub(now.wrapping_sub(on.since)).div_ceil(1000);
        }
    }

    /// How long after `now` the number of one that counts down is another one.
    pub fn next_count(&self, now: u32) -> Option<u32> {
        let (on, arrival) = self.here()?;
        let counts = matches!(on.stage, Stage::Asks { .. }) && arrival.guest.counts_down();
        let lasts = arrival.guest.lasts().filter(|_| counts)?;
        let left = lasts.checked_sub(now.wrapping_sub(on.since)).filter(|left| *left > 0)?;
        Some((left - 1) % 1000 + 1)
    }

    /// How long the one that is on stands yet, in milliseconds.
    pub fn ends_in(&self, now: u32) -> Option<u32> {
        let (on, arrival, came) = self.here_since()?;
        let lasts = match on.stage {
            Stage::Asks { .. } => match arrival.left(came, now) {
                Some(left) => return Some(left),
                None => arrival.guest.lasts()?,
            },
            // The person reads.
            Stage::Details => return None,
            Stage::Done => SAID,
            Stage::Expired | Stage::NotDone { .. } => SAID_LATE,
        };
        Some(lasts.saturating_sub(now.wrapping_sub(on.since)))
    }

    /// Its time is over. `is_touched` is whether a key is down, for what is there.
    pub fn tick(&mut self, now: u32, is_touched: bool) -> Next {
        self.count_down(now);
        let is_over = self.ends_in(now) == Some(0);
        let Some((on, arrival)) = self.here().filter(|_| is_over && !is_touched) else { return Next::Stay };
        let is_question = arrival.guest.rank() == Rank::Question;
        if matches!(on.stage, Stage::Asks { .. }) {
            self.answer(on.number, Reply::NotAnswered);
            if is_question {
                self.on = Some(On { since: now, stage: Stage::Expired, ..on });
                return Next::Says;
            }
        }
        self.leave()
    }
}

fn nature(guest: &dyn Guest) -> Nature {
    let says = if guest.rank() == Rank::Question { Says::Asking } else { Says::Signal(guest.signal()) };
    Nature { says, cue: guest.cue(), ..Nature::STILL }
}
