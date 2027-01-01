// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "commands"))]

use oxiflipper_device::bluetooth::{Bluetooth, NotTested, Test, Version};

use crate::Begun;

/// The radio of the second core, for the commands that test it.
pub trait Tests {
    fn can_test(&self) -> bool;

    fn version(&mut self) -> Begun<'_, Option<Version>>;

    fn has_company(&self) -> bool;

    fn begin(&mut self, test: Test) -> Begun<'_, Result<(), NotTested>>;

    fn goes_on(&self) -> bool;

    fn strength(&mut self) -> Option<i32>;

    fn end(&mut self) -> Begun<'_, u32>;
}

/// What a part has of it.
pub struct LentTests<'p>(pub &'p mut dyn Tests);

impl Bluetooth for LentTests<'_> {
    fn can_test(&self) -> bool {
        self.0.can_test()
    }

    async fn version(&mut self) -> Option<Version> {
        self.0.version().await
    }

    fn has_company(&self) -> bool {
        self.0.has_company()
    }

    async fn begin(&mut self, test: Test) -> Result<(), NotTested> {
        self.0.begin(test).await
    }

    fn goes_on(&self) -> bool {
        self.0.goes_on()
    }

    fn strength(&mut self) -> Option<i32> {
        self.0.strength()
    }

    async fn end(&mut self) -> u32 {
        self.0.end().await
    }
}
