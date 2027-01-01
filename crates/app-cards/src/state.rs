// SPDX-License-Identifier: GPL-3.0-only

//! Who has the antenna and the wire, and what the app wants from them.

use oxiflipper_kit::{
    Ban, By, Ending, Lasts, Leaves, Nature, OnCoil, Part, Refusal, WireTalk,
    ibutton::Speed,
    signal::{Carrier, Pulse},
};

use crate::{
    host::Host,
    news::{Item, Queue, TRAIN},
};

/// What an app listens to with the antenna or the contact.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hears {
    Field,
    Raw(Carrier),
    Contact,
}

/// What a key began. What goes out is in the place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    Antenna(OnCoil),
    Say,
    /// Is the key with this number.
    Be([u8; 8]),
}

impl Work {
    pub const fn lasts(&self) -> Lasts {
        match self {
            Self::Antenna(OnCoil::Load(lasts) | OnCoil::Bare(lasts)) => *lasts,
            Self::Antenna(OnCoil::Ask(_)) | Self::Say | Self::Be(_) => Lasts::UntilStopped,
        }
    }

    pub const fn part(&self) -> Part {
        if let Self::Antenna(_) = self { Part::Rfid } else { Part::ContactKey }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Job {
    Hears(Hears),
    Begun(Work),
}

/// What the app asks of the key that it listens to. The bytes are in the place.
#[derive(Clone, Copy)]
pub(crate) enum Asks {
    Nothing,
    Talk {
        how: WireTalk,
        write: usize,
        read: usize,
    },
    Bit(bool, Speed),
    /// It is answered.
    Did(Result<bool, Refusal>),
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
    pub asks: Asks,
    begun: Option<Work>,
    keeps: bool,
    /// No job may run, because a call of the app has their memory.
    pub is_paused: bool,
    /// How many bytes of the place are what goes out now.
    pub length: usize,
    /// Another one each time that the job that should run is another one.
    pub turn: u32,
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
        asks: Asks::Nothing,
        begun: None,
        keeps: false,
        is_paused: false,
        length: 0,
        turn: 0,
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
        (self.hears, self.field) = (Some(hears), None);
        if self.begun.is_none() {
            self.turn += 1;
            self.count = 0;
        }
        Ok(())
    }

    /// It takes the place of what was begun before, which the app then does not hear of any more.
    pub fn begin(&mut self, host: &H, work: Work) -> Result<(), Refusal> {
        self.claim(host, work.part())?;
        self.news.forget(work.part(), Item::is_of_begun);
        self.begun = Some(work);
        self.turn += 1;
        Ok(())
    }

    pub fn keep(&mut self, host: &H, part: Part) -> Result<(), Refusal> {
        self.claim(host, part)?;
        self.keeps = true;
        Ok(())
    }

    /// The job that should run now with this part.
    pub fn job(&self, part: Part) -> Option<Job> {
        if self.is_paused || self.user != Some(part) {
            return None;
        }
        match (self.begun, self.hears) {
            (Some(work), _) => Some(Job::Begun(work)),
            (None, Some(hears)) if !self.is_locked => Some(Job::Hears(hears)),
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
        let Some(work) = self.begun.take() else { return false };
        if let Some(part) = self.user {
            self.news.forget(part, Item::is_of_begun);
        }
        if matches!(work, Work::Antenna(OnCoil::Ask(_))) {
            self.count = 0;
        }
        self.turn += 1;
        self.hears_again();
        true
    }

    /// What the app listens to was not heard for a while.
    fn hears_again(&mut self) {
        // The app cannot tell by itself that it missed something of this.
        if let (Some(part), Some(Hears::Raw(_) | Hears::Contact)) = (self.user, self.hears) {
            self.news.push(Item::Broken(part));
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
            if self.user == Some(part) {
                self.user = None;
                if !matches!(self.bench, Bench::Out) {
                    self.bench = Bench::Free;
                }
            }
        } else if self.user == Some(part) {
            (self.hears, self.begun, self.keeps, self.count) = (None, None, false, 0);
            self.asks = Asks::Nothing;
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
            let is_held = self.is_held();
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

    fn is_held(&self) -> bool {
        self.begun.is_some_and(|work| work.lasts() == Lasts::WhileHeld)
    }

    pub fn key_up(&mut self) {
        if self.is_held() {
            self.end(Ending::Whole);
        }
    }

    pub fn sending(&self) -> Option<Lasts> {
        let lasts = self.begun.as_ref().map(Work::lasts);
        if self.keeps { Some(Lasts::UntilStopped) } else { lasts }
    }
}
