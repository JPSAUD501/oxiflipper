// SPDX-License-Identifier: GPL-3.0-only

/// When the charger makes 5 V for pin 1 out of the battery.
///
/// Several can want them, and they stay on for as long as one does. A cable brings 5 V of its own, so the charger makes
/// none then, and goes on when it is gone. After a fault everybody has to ask again, because what drew too much is still
/// there.
#[derive(Debug)]
pub struct FiveVolts {
    asked: u8,
    /// How often it was told in vain.
    tries: u8,
    /// There was a fault. A cable that was just put in makes one too, so the next look says which it was.
    is_in_doubt: bool,
    state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Asker {
    Person = 1,
    /// An expansion module.
    Module = 2,
    /// An app, a script or an agent, for as long as it runs.
    Job = 4,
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
        Self { asked: 0, tries: 0, is_in_doubt: false, state: State::Off }
    }

    pub const fn ask(&mut self, asker: Asker, wants: bool) {
        if wants {
            self.asked |= asker as u8;
            self.tries = 0;
        } else {
            self.asked &= !(asker as u8);
        }
    }

    pub const fn state(&self) -> State {
        self.state
    }

    /// Whether somebody has to go on looking. Nobody has to when nobody wants them and they are off.
    pub const fn is_done(&self) -> bool {
        self.asked == 0 && !matches!(self.state, State::FromBattery) && !self.is_in_doubt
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
        match (self.asked != 0, seen.feeds) {
            (true, true) => {
                self.tries = 0;
                self.state = State::FromBattery;
                None
            }
            (true, false) => self.try_again().then_some(Do::Feed),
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
        self.asked = 0;
        self.tries = 0;
        self.state = State::Failed(why);
    }
}

impl Default for FiveVolts {
    fn default() -> Self {
        Self::new()
    }
}
