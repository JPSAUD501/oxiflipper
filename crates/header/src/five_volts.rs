// SPDX-License-Identifier: GPL-3.0-only

/// When the charger makes 5 V for pin 1 out of the battery.
///
/// Several can want them, and they stay on for as long as one does. A cable brings 5 V of its own, so the charger makes
/// none then, and goes on when it is gone. After a fault everybody has to ask again, because what drew too much is still
/// there.
#[derive(Debug)]
pub struct FiveVolts {
    /// The person's switch.
    is_on: bool,
    shares: u16,
    /// How many faults there were. A share from before the last one counts for nothing.
    faults: u32,
    /// What the last one was.
    fault: Why,
    /// How often it was told in vain.
    tries: u8,
    /// There was a fault. A cable that was just put in makes one too, so the next look says which it was.
    is_in_doubt: bool,
    state: State,
}

/// What keeps them on for a module, an app, a script or an agent, until it is given back.
#[derive(Debug)]
#[must_use]
pub struct Share {
    faults: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    FromCable,
    FromBattery,
    Failed(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    TooMuchCurrent,
    BatteryLow,
    /// The charger does not answer, or does not do it.
    Charger,
}

/// What the charger says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub feeds: bool,
    pub has_cable: bool,
    pub has_fault: bool,
    /// Of the battery.
    pub millivolts: u16,
}

/// What the charger has to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Feed,
    Stop,
}

/// As upstream tries it.
const TRIES: u8 = 5;
/// The charger stops at about 2.9 V. Under a load it gets there from a little more.
const LOW: u16 = 3_100;

impl FiveVolts {
    pub const fn new() -> Self {
        Self {
            is_on: false,
            shares: 0,
            faults: 0,
            fault: Why::Charger,
            tries: 0,
            is_in_doubt: false,
            state: State::Off,
        }
    }

    /// The person's switch, which stays as it is until somebody turns it or there is a fault.
    pub const fn switch(&mut self, is_on: bool) {
        if is_on {
            self.wake_up();
        }
        self.is_on = is_on;
        self.tries = 0;
    }

    pub const fn share(&mut self) -> Share {
        self.wake_up();
        self.shares += 1;
        self.tries = 0;
        Share { faults: self.faults }
    }

    pub const fn give_back(&mut self, share: Share) {
        if share.faults == self.faults {
            self.shares -= 1;
        }
    }

    /// Why this share counts for nothing any more, once there was a fault.
    pub fn lost(&self, share: &Share) -> Option<Why> {
        (share.faults != self.faults).then_some(self.fault)
    }

    /// Nobody looked while nobody wanted them, so what was seen last says nothing any more.
    const fn wake_up(&mut self) {
        if self.is_done() {
            self.state = State::Off;
        }
    }

    /// Whether the person's switch is on.
    pub const fn is_on(&self) -> bool {
        self.is_on
    }

    pub const fn is_wanted(&self) -> bool {
        self.is_on || self.shares > 0
    }

    /// Nobody looks at a cable for who wants nothing, so it may be gone by now.
    pub const fn state(&self) -> State {
        match self.state {
            State::FromCable if self.is_done() => State::Off,
            state => state,
        }
    }

    /// Whether somebody has to go on looking. Nobody has to when nobody wants them and they are off.
    pub const fn is_done(&self) -> bool {
        !self.is_wanted() && !matches!(self.state, State::FromBattery) && !self.is_in_doubt
    }

    /// What to do now that the charger said this. None is one that did not answer.
    pub fn look(&mut self, seen: Option<Seen>) -> Option<Do> {
        let Some(seen) = seen else {
            self.try_again();
            return None;
        };
        if seen.has_fault && !self.is_in_doubt {
            self.is_in_doubt = true;
            return Some(Do::Stop);
        }
        let was_fault = core::mem::take(&mut self.is_in_doubt);
        if seen.has_cable {
            self.state = State::FromCable;
            return seen.feeds.then_some(Do::Stop);
        }
        if was_fault {
            self.give_up(if seen.millivolts < LOW { Why::BatteryLow } else { Why::TooMuchCurrent });
            return seen.feeds.then_some(Do::Stop);
        }
        match (self.is_wanted(), seen.feeds) {
            (true, true) => {
                self.tries = 0;
                self.state = State::FromBattery;
                None
            }
            (true, false) => {
                // Also when a cable or the battery had them on until now.
                self.state = State::Off;
                self.try_again().then_some(Do::Feed)
            }
            (false, feeds) => {
                if !matches!(self.state, State::Failed(_)) {
                    self.state = State::Off;
                }
                feeds.then_some(Do::Stop)
            }
        }
    }

    fn try_again(&mut self) -> bool {
        self.tries += 1;
        let may = self.tries <= TRIES;
        if !may {
            self.give_up(Why::Charger);
        }
        may
    }

    const fn give_up(&mut self, why: Why) {
        self.is_on = false;
        self.shares = 0;
        self.faults = self.faults.wrapping_add(1);
        self.fault = why;
        self.tries = 0;
        self.state = State::Failed(why);
    }
}

impl Default for FiveVolts {
    fn default() -> Self {
        Self::new()
    }
}
