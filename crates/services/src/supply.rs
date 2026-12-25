// SPDX-License-Identifier: GPL-3.0-only

//! The 5 V of the header, which the charger makes from the battery. It refuses while a cable feeds the device, and it
//! stops by itself when too much is taken.

use oxiflipper_parts::charger::State;

/// How often it is tried, one look after the other, before the person is told. Upstream tries as often at once.
const TRIES: u8 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FiveVolts {
    #[default]
    Off,
    /// Somebody wants them. They come from the cable while there is one, and from the battery once it leaves.
    Wanted {
        failed: u8,
    },
    On,
    /// They do not come back until everybody who wanted them let go.
    Failed(Why),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Too much was taken from them, or the battery is nearly empty.
    BrokeDown,
    /// They never came.
    NeverStarted,
}

/// What to tell the charger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    None,
    /// [`FiveVolts::tried`] has to hear how it went.
    Start,
    Stop,
}

impl FiveVolts {
    pub fn look(&mut self, is_wanted: bool, charger: &State) -> Order {
        match *self {
            _ if !is_wanted => {
                *self = Self::Off;
                if charger.has_five_volts { Order::Stop } else { Order::None }
            }
            Self::On if charger.faults.five_volts() => {
                *self = Self::Failed(Why::BrokeDown);
                Order::Stop
            }
            Self::On if charger.has_five_volts => Order::None,
            Self::Off | Self::On => {
                *self = Self::Wanted { failed: 0 };
                self.start(charger)
            }
            Self::Wanted { .. } => self.start(charger),
            Self::Failed(_) => Order::None,
        }
    }

    fn start(&self, charger: &State) -> Order {
        if charger.has_cable() { Order::None } else { Order::Start }
    }

    pub fn tried(&mut self, is_on: bool) {
        if let Self::Wanted { failed } = *self {
            *self = match failed + 1 {
                _ if is_on => Self::On,
                TRIES.. => Self::Failed(Why::NeverStarted),
                failed => Self::Wanted { failed },
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The registers as the datasheet has them: what feeds the device, the faults, and the voltage outside.
    fn charger(status: u8, faults: u8, cable: u8) -> State {
        State::read([status, faults, 0, 0, 0, 0, cable, 0])
    }

    #[test]
    fn waits_for_the_cable_to_leave_and_comes_back_after_it() {
        let (alone, cable, on) = (charger(0, 0, 0), charger(2 << 5, 0, 0x80 | 24), charger(7 << 5, 0, 0x80 | 24));
        let mut volts = FiveVolts::default();
        assert_eq!(volts.look(true, &cable), Order::None);
        assert_eq!(volts.look(true, &alone), Order::Start);
        volts.tried(true);
        assert_eq!(volts.look(true, &on), Order::None);
        // With the cable in, the charger turns them off by itself.
        assert_eq!(volts.look(true, &cable), Order::None);
        assert_eq!(volts.look(true, &alone), Order::Start);
        volts.tried(true);
        assert_eq!(volts.look(false, &on), Order::Stop);
        assert_eq!(volts, FiveVolts::Off);
    }

    #[test]
    fn stays_off_after_a_short_circuit_until_it_is_asked_for_again() {
        let mut volts = FiveVolts::On;
        assert_eq!(volts.look(true, &charger(0, 1 << 6, 0)), Order::Stop);
        assert_eq!(volts, FiveVolts::Failed(Why::BrokeDown));
        assert_eq!(volts.look(true, &charger(0, 0, 0)), Order::None);
        assert_eq!(volts.look(false, &charger(0, 0, 0)), Order::None);
        assert_eq!(volts.look(true, &charger(0, 0, 0)), Order::Start);
    }

    #[test]
    fn gives_up_after_five_tries() {
        let mut volts = FiveVolts::default();
        let alone = charger(0, 0, 0);
        for _ in 0..5 {
            assert_eq!(volts.look(true, &alone), Order::Start);
            volts.tried(false);
        }
        assert_eq!(volts, FiveVolts::Failed(Why::NeverStarted));
        assert_eq!(volts.look(true, &alone), Order::None);
    }
}
