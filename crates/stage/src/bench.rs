// SPDX-License-Identifier: GPL-3.0-only

//! The hardware as an app sees it, with nothing behind it. A test or a scene says what comes and what is plugged in, and
//! asks afterwards what the app did. Who may begin what, and what ends it, is as on the device.

mod infrared;

use std::collections::{HashMap, VecDeque};

use oxiflipper_kit::{
    Ban, By, Ending, Hardware, Infrared, Lasts, Leaves, Nature, News, Part, Refusal, Right, Rights,
    infrared::Message,
    signal::{Carrier, Pulse},
};

/// How long something takes that says nothing of its time.
const A_WHILE: u32 = 100;

#[derive(Default)]
pub struct Bench {
    /// What something else on the device has right now.
    pub taken: HashMap<Part, By>,
    pub(crate) named: Rights,
    /// The key that the app hears of right now `sends` on the picture.
    pub(crate) has_key: bool,
    is_locked: bool,
    uses: HashMap<Part, Use>,
    news: VecDeque<News<'static>>,
    done: Vec<Done>,
}

/// Something that the app did.
#[derive(Clone, PartialEq, Debug)]
pub struct Done {
    /// In milliseconds, since the app opened.
    pub at: u32,
    pub act: Act,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// It listens from now on.
    Listens(Part),
    /// What began with a key is over, whoever ended it.
    Ends(Part),
    Infrared(Message, Lasts),
    /// Marks and pauses that no protocol made, on this carrier.
    Raw(Part, Carrier, Vec<Pulse>, Lasts),
}

/// What an app does with one part.
#[derive(Clone, Copy, Default)]
struct Use {
    listens: Option<Hears>,
    begun: Option<Begun>,
    /// See [`Hardware::keep_sending`].
    keeps: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hears {
    Signals,
    Raw,
}

/// What a key began.
#[derive(Clone, Copy)]
struct Begun {
    nature: Nature,
    lasts: Lasts,
    until: Option<u32>,
}

/// The bench in the hands of the app.
pub(crate) struct Tools<'a> {
    pub bench: &'a mut Bench,
    /// The rights that the person gave.
    pub given: Rights,
    /// In milliseconds, since the app opened.
    pub now: u32,
}

impl Bench {
    pub(crate) fn done(&self) -> &[Done] {
        &self.done
    }

    pub(crate) fn uses(&self, part: Part) -> bool {
        self.uses.get(&part).is_some_and(|with| with.listens.is_some() || with.begun.is_some() || with.keeps)
    }

    /// How long that lasts which the person has to see and can stop with Back.
    pub(crate) fn sending(&self) -> Option<Lasts> {
        let of = |with: &Use| {
            let sends = with.begun.filter(|begun| begun.nature == Nature::Sends).map(|begun| begun.lasts);
            if with.keeps { Some(Lasts::UntilStopped) } else { sends }
        };
        // What is held goes out alone.
        self.uses.values().filter_map(of).max_by_key(|lasts| *lasts != Lasts::WhileHeld)
    }

    pub(crate) fn next(&mut self) -> Option<News<'static>> {
        if self.is_locked && !self.news.iter().any(|news| matches!(news, News::Ended(..) | News::Lost(..))) {
            return None;
        }
        self.news.pop_front()
    }

    pub(crate) fn go_on(&mut self, is_locked: bool, now: u32) {
        if is_locked && !self.is_locked {
            self.leave(Leaves::Lock, now);
        }
        self.is_locked = is_locked;
        let is_over = |begun: &Begun| begun.until.is_some_and(|until| now >= until);
        for part in self.parts(|with| with.begun.as_ref().is_some_and(is_over)) {
            self.end(part, now);
            self.news.push_back(News::Ended(part, Ending::Whole));
        }
    }

    /// The person does something that ends what they have to watch.
    pub(crate) fn leave(&mut self, how: Leaves, now: u32) {
        let ends = |with: &Use| {
            with.keeps && Nature::Sends.ends_with(how) || with.begun.is_some_and(|begun| begun.nature.ends_with(how))
        };
        for part in self.parts(ends) {
            let begun = self.uses.get(&part).and_then(|with| with.begun);
            let is_up = how == Leaves::Back && begun.is_some_and(|begun| begun.lasts == Lasts::WhileHeld);
            self.end(part, now);
            if let Some(with) = self.uses.get_mut(&part) {
                with.keeps = false;
            }
            self.news.push_back(News::Ended(part, if is_up { Ending::Whole } else { Ending::Stopped }));
        }
    }

    /// The app closed.
    pub(crate) fn give_back(&mut self, now: u32) {
        self.parts(|_| true).into_iter().for_each(|part| self.drop(part, now));
        self.news.clear();
    }

    /// Someone pulls it out, or it breaks.
    pub fn lose(&mut self, part: Part, why: Refusal) {
        if self.uses(part) {
            self.uses.remove(&part);
            self.news.push_back(News::Lost(part, why));
        }
    }

    pub(crate) fn takes(&self, news: &News<'_>) -> bool {
        let hears = |part| {
            let with = self.uses.get(&part)?;
            let is_deaf = with.begun.is_some_and(|begun| begun.nature == Nature::Sends) || self.is_locked;
            with.listens.filter(|_| !is_deaf)
        };
        match *news {
            News::Infrared(_) => hears(Part::Infrared) == Some(Hears::Signals),
            News::Pulses(part, _) => hears(part) == Some(Hears::Raw),
            _ => false,
        }
    }

    fn parts(&self, which: impl Fn(&Use) -> bool) -> Vec<Part> {
        self.uses.iter().filter(|(_, with)| which(with)).map(|(part, _)| *part).collect()
    }

    fn log(&mut self, now: u32, act: Act) {
        self.done.push(Done { at: now, act });
    }

    /// Ends what a key began.
    fn end(&mut self, part: Part, now: u32) {
        if self.uses.get_mut(&part).and_then(|with| with.begun.take()).is_some() {
            self.log(now, Act::Ends(part));
        }
    }

    fn drop(&mut self, part: Part, now: u32) {
        self.end(part, now);
        self.uses.remove(&part);
    }
}

impl Tools<'_> {
    fn check(&self, part: Part, right: Right, nature: Nature) -> Result<(), Refusal> {
        // To send with a radio or to be a card, what counts is the key. To type takes both.
        let is_let = self.given.has(right) || nature == Nature::Sends && right != Right::Keyboard;
        if !(self.bench.named.has(right) && is_let) {
            return Err(Refusal::NotAllowed(Ban::Right(right)));
        }
        if self.bench.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        let keeps = nature == Nature::Sends && self.bench.uses.get(&part).is_some_and(|with| with.keeps);
        if nature.needs_key() && !self.bench.has_key && !keeps {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.taken.get(&part).map_or(Ok(()), |by| Err(Refusal::InUse(*by)))
    }

    fn listen(&mut self, part: Part, right: Right, hears: Hears) -> Result<(), Refusal> {
        self.check(part, right, Nature::Listens)?;
        self.bench.uses.entry(part).or_default().listens = Some(hears);
        self.bench.log(self.now, Act::Listens(part));
        Ok(())
    }

    /// `time` is how long it takes once.
    fn send(&mut self, part: Part, time: u32, lasts: Lasts, act: Act) {
        let until = match lasts {
            Lasts::Once => Some(self.now + time),
            Lasts::Times(times) => Some(self.now + time * u32::from(times.max(1))),
            Lasts::WhileHeld | Lasts::UntilStopped => None,
        };
        self.bench.log(self.now, act);
        self.bench.uses.entry(part).or_default().begun = Some(Begun { nature: Nature::Sends, lasts, until });
    }
}

impl Hardware for Tools<'_> {
    fn stop(&mut self, part: Part) {
        self.bench.drop(part, self.now);
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        let right = match part {
            Part::Infrared | Part::SubGhz => Right::Radio,
            Part::Nfc | Part::Rfid | Part::ContactKey => Right::Card,
            _ => return Err(Refusal::NotPossible),
        };
        self.check(part, right, Nature::Sends)?;
        self.bench.uses.entry(part).or_default().keeps = true;
        Ok(())
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        self
    }
}

/// In milliseconds, and at least one.
fn length(pulses: impl IntoIterator<Item = Pulse>) -> u32 {
    let micros: u64 = pulses.into_iter().map(|pulse| u64::from(pulse.length())).sum();
    u32::try_from(micros.div_ceil(1000)).unwrap_or(u32::MAX).max(1)
}
