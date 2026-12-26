// SPDX-License-Identifier: GPL-3.0-only

//! Who has the antenna and the wire, and what the app wants from them.

use oxiflipper_design::Line;
use oxiflipper_kit::{
    Ban, By, ContactKey, Ending, KeyRole, Lasts, Leaves, Nature, Part, Refusal,
    rfid::{Card, Demodulation, em4305, t5577},
    signal::{Carrier, Pulse},
};
use oxiflipper_storage::File;

use crate::{
    host::Host,
    news::{Item, Queue, TRAIN},
};

/// What an app listens to with the antenna or the contact.
#[derive(Clone)]
#[expect(clippy::large_enum_variant, reason = "there is one, and no heap for it")]
pub(crate) enum Hears {
    Cards(Option<Demodulation>),
    Field,
    Raw(Carrier),
    Record(Line, Carrier),
    Keys,
}

impl Hears {
    /// The app cannot tell by itself that it missed something of this.
    const fn has_gaps(&self) -> bool {
        matches!(self, Self::Raw(_) | Self::Record(..))
    }
}

/// What a key began.
#[derive(Clone)]
pub(crate) enum Work {
    Card(Card),
    /// So many pulses of the place, in waves of the reader.
    Load(usize),
    Play(Line),
    Write(Card),
    WriteT5577(t5577::Write),
    WriteEm4305(em4305::Image),
    HoldField(u32),
    /// The coil goes on and off as so many pulses of the place say.
    Bare(usize),
    Ask(Carrier, usize),
    Key(Role),
    WriteKey(Role),
}

/// A [`KeyRole`], with nothing borrowed.
#[derive(Clone)]
#[expect(clippy::large_enum_variant, reason = "there is one, and no heap for it")]
pub(crate) enum Role {
    Key(ContactKey),
    File(Line),
}

impl From<KeyRole<'_>> for Role {
    fn from(role: KeyRole<'_>) -> Self {
        match role {
            KeyRole::Key(key) => Self::Key(key),
            KeyRole::File(file) => Self::File(line(file)),
        }
    }
}

pub(crate) fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

#[derive(Clone)]
pub(crate) enum Job {
    Hears(Hears),
    Begun(Work, Lasts),
}

/// Something that is held to the device.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Thing {
    Card(Card),
    Key(ContactKey),
}

/// A recording, for when it goes on after something else had the antenna.
#[derive(Clone)]
pub(crate) struct Recording {
    pub file: File,
    pub at: u64,
}

pub(crate) enum Bench<B> {
    Free,
    Here(B),
    /// A job uses it, and gives it back.
    Out,
    /// What the app has on the wire keeps it.
    OnWire,
}

pub(crate) enum Wire<H: Host> {
    None,
    Master(H::Master),
    Chip(H::Chip),
    /// The app talks on it right now. If somebody took it meanwhile, this is who.
    Out(Option<By>),
}

pub(crate) struct State<H: Host> {
    pub is_locked: bool,
    /// The only part of the app that can have the bench. None is that the app has no use for it.
    pub user: Option<Part>,
    pub bench: Bench<H::Bench>,
    pub hears: Option<Hears>,
    /// Another one each time that the app begins to listen.
    pub listening: u32,
    begun: Option<(Work, Lasts)>,
    keeps: bool,
    /// No job may run, because a call of the app has their memory.
    pub is_paused: bool,
    /// Another one each time that the job that should run is another one.
    pub turn: u32,
    /// What the app was told that is there, and when it was last seen.
    pub there: Option<(Thing, u64)>,
    pub recording: Option<Recording>,
    /// The frequency of the reader that the app was told of.
    pub field: Option<u32>,
    pub wire: Wire<H>,
    pub news: Queue,
    pub pulses: [Pulse; TRAIN],
    pub count: usize,
}

impl<H: Host> State<H> {
    pub const NEW: Self = Self {
        is_locked: false,
        user: None,
        bench: Bench::Free,
        hears: None,
        listening: 0,
        begun: None,
        keeps: false,
        is_paused: false,
        turn: 0,
        there: None,
        recording: None,
        field: None,
        wire: Wire::None,
        news: Queue::NEW,
        pulses: [Pulse::low(0); TRAIN],
        count: 0,
    };

    /// Has the bench for this part of the app from now on, or says who has it.
    pub fn claim(&mut self, host: &H, part: Part) -> Result<(), Refusal> {
        if self.is_locked {
            return Err(Refusal::NotAllowed(Ban::Locked));
        }
        match self.user {
            Some(user) if user == part => return Ok(()),
            Some(user) => return Err(Refusal::InUse(By::App(user))),
            None => {}
        }
        if matches!(self.bench, Bench::Free) {
            self.bench = Bench::Here(host.try_bench().ok_or(Refusal::InUse(By::Other))?);
        }
        self.user = Some(part);
        Ok(())
    }

    pub fn listen(&mut self, host: &H, part: Part, hears: Hears) -> Result<(), Refusal> {
        self.claim(host, part)?;
        self.news.forget(part, |item| !item.is_of_begun());
        (self.hears, self.there, self.recording, self.field) = (Some(hears), None, None, None);
        self.listening += 1;
        if self.begun.is_none() {
            self.turn += 1;
            self.count = 0;
        }
        Ok(())
    }

    /// It takes the place of what was begun before, which the app then does not hear of any more.
    pub fn begin(&mut self, host: &H, part: Part, work: Work, lasts: Lasts) -> Result<(), Refusal> {
        self.claim(host, part)?;
        self.news.forget(part, Item::is_of_begun);
        self.begun = Some((work, lasts));
        self.turn += 1;
        Ok(())
    }

    pub fn keep(&mut self, host: &H, part: Part) -> Result<(), Refusal> {
        self.claim(host, part)?;
        self.keeps = true;
        Ok(())
    }

    pub fn keeps(&self, part: Part) -> bool {
        self.keeps && self.user == Some(part) && !self.is_locked
    }

    /// The job that should run now with this part.
    pub fn job(&self, part: Part) -> Option<Job> {
        if self.is_paused || self.user != Some(part) {
            return None;
        }
        match (&self.begun, &self.hears) {
            (Some((work, lasts)), _) => Some(Job::Begun(work.clone(), *lasts)),
            (None, Some(hears)) if !self.is_locked => Some(Job::Hears(hears.clone())),
            _ => None,
        }
    }

    pub fn is_begun(&self) -> bool {
        self.begun.is_some()
    }

    /// What a key began is over, whoever ended it. What the app listens to goes on.
    pub fn end(&mut self, how: Ending) {
        if let Some(part) = self.user.filter(|_| self.quiet()) {
            self.news.push(Item::Ended(part, how));
            self.settle();
        }
    }

    /// Ends what a key began, and tells nobody. False when there was nothing.
    pub fn quiet(&mut self) -> bool {
        let Some((work, _)) = self.begun.take() else { return false };
        if let Some(part) = self.user {
            self.news.forget(part, Item::is_of_begun);
        }
        if matches!(work, Work::Ask(..)) {
            self.count = 0;
        }
        self.turn += 1;
        self.hears_again();
        true
    }

    /// What the app listens to was not heard for a while.
    fn hears_again(&mut self) {
        if self.hears.as_ref().is_some_and(Hears::has_gaps) {
            self.news.push(Item::Broken(Part::Rfid));
        }
    }

    /// All that the app has with the bench is gone.
    pub fn lose(&mut self, refusal: Refusal) {
        match self.user {
            Some(Part::OneWire) => {
                if let Refusal::InUse(by) = refusal {
                    self.lose_wire(by);
                }
            }
            Some(part) => {
                self.drop_part(part);
                self.news.push(Item::Lost(part, refusal));
            }
            None => {}
        }
    }

    pub fn lose_wire(&mut self, by: By) {
        if let Wire::Out(lost) = &mut self.wire {
            *lost = Some(by);
            return;
        }
        self.drop_part(Part::OneWire);
        self.news.push(Item::Lost(Part::OneWire, Refusal::InUse(by)));
    }

    /// The app has nothing of this part any more, and hears nothing more of it.
    pub fn drop_part(&mut self, part: Part) {
        self.news.forget(part, |_| true);
        if part == Part::OneWire {
            self.wire = Wire::None;
            if matches!(self.bench, Bench::OnWire) {
                self.bench = Bench::Free;
            }
            if self.user == Some(part) {
                self.user = None;
            }
        } else if self.user == Some(part) {
            (self.hears, self.begun, self.keeps, self.count) = (None, None, false, 0);
            (self.there, self.recording) = (None, None);
            self.turn += 1;
            self.settle();
        }
    }

    /// Gives the bench back once nothing of the app needs it.
    pub fn settle(&mut self) {
        let is_used = self.hears.is_some() || self.begun.is_some() || self.keeps || self.user == Some(Part::OneWire);
        if !is_used {
            self.user = None;
            if matches!(self.bench, Bench::Here(_)) {
                self.bench = Bench::Free;
            }
        }
    }

    /// A job is done with the bench.
    pub fn put_back(&mut self, bench: H::Bench) {
        self.bench = if self.user.is_some() { Bench::Here(bench) } else { Bench::Free };
    }

    pub fn leave(&mut self, how: Leaves) {
        if Nature::Sends.ends_with(how)
            && let Some(part) = self.user
            && (self.keeps || self.begun.is_some())
        {
            let is_held = matches!(self.begun, Some((_, Lasts::WhileHeld)));
            let is_up = how == Leaves::Back && is_held;
            self.quiet();
            self.keeps = false;
            self.news.push(Item::Ended(part, if is_up { Ending::Whole } else { Ending::Stopped }));
            self.settle();
        }
        if Nature::Serves.ends_with(how) && matches!(self.wire, Wire::Chip(_)) {
            self.drop_part(Part::OneWire);
            self.news.push(Item::Ended(Part::OneWire, Ending::Stopped));
        }
    }

    pub fn lock(&mut self, is_locked: bool) {
        if self.is_locked == is_locked {
            return;
        }
        if is_locked {
            self.leave(Leaves::Lock);
        } else {
            self.hears_again();
        }
        self.is_locked = is_locked;
        self.turn += 1;
    }

    pub fn key_up(&mut self) {
        if matches!(self.begun, Some((_, Lasts::WhileHeld))) {
            self.end(Ending::Whole);
        }
    }

    pub fn sending(&self) -> Option<Lasts> {
        let lasts = self.begun.as_ref().map(|(_, lasts)| *lasts);
        if self.keeps { Some(Lasts::UntilStopped) } else { lasts }
    }

    /// Notes what is there. The app hears of it only when it is something else than before.
    pub fn sees(&mut self, thing: Thing, now: u64) {
        if self.there.is_none_or(|(before, _)| before != thing) {
            self.news.push(match thing {
                Thing::Card(card) => Item::Tag(card),
                Thing::Key(key) => Item::ContactKey(key),
            });
        }
        self.there = Some((thing, now));
    }

    /// Notes that it is not there right now, and says so to the app once it was away for so long.
    pub fn misses(&mut self, patience: u64, now: u64) {
        if let Some((thing, last)) = self.there
            && now.saturating_sub(last) >= patience
        {
            self.there = None;
            self.news.push(Item::Gone(match thing {
                Thing::Card(_) => Part::Rfid,
                Thing::Key(_) => Part::ContactKey,
            }));
        }
    }

    /// Nobody looked until now, so it may still be there.
    pub fn looks_again(&mut self, now: u64) {
        if let Some((_, last)) = &mut self.there {
            *last = now;
        }
    }
}
