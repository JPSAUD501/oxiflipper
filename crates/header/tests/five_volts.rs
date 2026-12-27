// SPDX-License-Identifier: GPL-3.0-only

//! Pin 1, with a charger that does what it is told until something happens.

use oxiflipper_header::{Do, FiveVolts, Seen, State, Why};

struct Device {
    charger: Seen,
    five: FiveVolts,
}

impl Device {
    fn new() -> Self {
        let charger = Seen { feeds: false, has_cable: false, has_fault: false, millivolts: 3_900 };
        Self { charger, five: FiveVolts::new() }
    }

    fn look(&mut self) -> State {
        // Whatever it is told takes until the next look to be seen.
        for _ in 0..2 {
            match self.five.look(Some(self.charger)) {
                Some(Do::Feed) => self.charger.feeds = true,
                Some(Do::Stop) => (self.charger.feeds, self.charger.has_fault) = (false, false),
                None => {}
            }
        }
        self.five.state()
    }
}

#[test]
fn they_stay_on_for_as_long_as_one_wants_them() {
    let mut device = Device::new();
    device.five.switch(true);
    let (module, script) = (device.five.share(), device.five.share());
    assert_eq!(device.look(), State::FromBattery);
    device.five.switch(false);
    device.five.give_back(module);
    assert_eq!(device.look(), State::FromBattery);
    device.five.give_back(script);
    assert_eq!(device.look(), State::Off);
    assert!(device.five.is_done() && !device.charger.feeds);
}

#[test]
fn a_cable_takes_over_and_the_battery_goes_on_after_it() {
    let mut device = Device::new();
    let _script = device.five.share();
    assert_eq!(device.look(), State::FromBattery);
    // The charger may take the two at once for a fault.
    device.charger.has_cable = true;
    device.charger.has_fault = true;
    assert_eq!(device.look(), State::FromCable);
    assert!(!device.charger.feeds);
    device.charger.has_cable = false;
    device.five.look(Some(device.charger));
    assert_eq!(device.five.state(), State::Off, "nobody gives them until the battery does");
    device.charger.feeds = true;
    assert_eq!(device.look(), State::FromBattery);
}

#[test]
fn a_cable_that_nobody_looks_at_any_more_gives_nothing() {
    let mut device = Device::new();
    device.charger.has_cable = true;
    device.five.switch(true);
    assert_eq!(device.look(), State::FromCable);
    device.five.switch(false);
    assert_eq!((device.five.state(), device.five.is_done()), (State::Off, true));
}

#[test]
fn a_fault_says_why_and_waits_for_somebody_to_ask_again() {
    for (millivolts, why) in [(3_900, Why::TooMuchCurrent), (2_950, Why::BatteryLow)] {
        let mut device = Device::new();
        device.five.switch(true);
        let before = device.five.share();
        assert_eq!(device.look(), State::FromBattery);
        assert_eq!(device.five.lost(&before), None);
        // The charger stops by itself.
        (device.charger.feeds, device.charger.has_fault, device.charger.millivolts) = (false, true, millivolts);
        assert_eq!(device.look(), State::Failed(why));
        assert_eq!(device.look(), State::Failed(why));
        assert!(device.five.is_done() && !device.charger.feeds);
        let after = device.five.share();
        assert_eq!(device.look(), State::FromBattery);
        assert_eq!((device.five.lost(&before), device.five.lost(&after)), (Some(why), None));
        device.five.give_back(before);
        assert_eq!(device.look(), State::FromBattery, "one from before the fault turned them off for another");
    }
}

#[test]
fn a_charger_that_does_not_do_it_is_given_up() {
    let deaf = Seen { feeds: false, has_cable: false, has_fault: false, millivolts: 3_900 };
    for seen in [None, Some(deaf)] {
        let mut five = FiveVolts::new();
        let _module = five.share();
        let looks = (0..100).take_while(|_| {
            five.look(seen);
            !five.is_done()
        });
        assert!(looks.count() < 10);
        assert_eq!(five.state(), State::Failed(Why::Charger));
    }
}
