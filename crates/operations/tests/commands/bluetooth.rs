// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, rc::Rc};

use oxiflipper_device::bluetooth::{Bluetooth, NotTested, Test, Version};
use oxiflipper_operations::Settings;

use crate::bench::Bench;

/// The radio of the second core. A clone is the same one.
#[derive(Clone, Default)]
pub struct Tester(Rc<Air>);

#[derive(Default)]
struct Air {
    test: Cell<Option<Test>>,
    has_phone: Cell<bool>,
    /// The person opened something that needs it.
    is_taken: Cell<bool>,
}

impl Tester {
    pub fn is_testing(&self) -> bool {
        self.0.test.get().is_some()
    }
}

impl Bluetooth for Tester {
    fn can_test(&self) -> bool {
        true
    }

    async fn version(&mut self) -> Option<Version> {
        None
    }

    fn has_company(&self) -> bool {
        self.0.has_phone.get()
    }

    async fn begin(&mut self, test: Test) -> Result<(), NotTested> {
        if self.0.is_taken.get() {
            return Err(NotTested::InUse);
        }
        self.0.test.set(Some(test));
        Ok(())
    }

    fn goes_on(&self) -> bool {
        self.is_testing() && !self.0.is_taken.get()
    }

    fn strength(&mut self) -> Option<i32> {
        Some(-475)
    }

    async fn end(&mut self) -> u32 {
        self.0.test.take().map_or(0, |_| 1_200)
    }
}

#[test]
fn a_test_says_that_it_hangs_up_and_who_has_the_radio() {
    let mut bench = Bench::new();
    bench.room.calls.turns.know(Settings { is_debug: true, ..Settings::default() });
    let air = &bench.room.tester.0;
    air.has_phone.set(true);
    let said = bench.ask("bt tx_packet 0 5 2");
    assert!(said.starts_with("Whoever is connected by Bluetooth is disconnected"), "{said}");
    assert!(bench.is_marked());

    const IN_USE: &str = "Something else on the device uses Bluetooth. Stop that there first.\r\n\r\n>: ";
    air.is_taken.set(true);
    bench.wait(500);
    let said = bench.says();
    assert!(said.ends_with(IN_USE), "{said}");
    assert!(!bench.room.tester.is_testing());
    assert_eq!(bench.ask("bt rx_carrier 1"), IN_USE);
}
