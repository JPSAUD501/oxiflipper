// SPDX-License-Identifier: GPL-3.0-only

//! After an update the resident part only starts this firmware a few times without hearing that it works, and then waits
//! in the recovery. It is told in a word beside the clock, which stays there over a restart.

use embassy_stm32::pac::{PWR, RTC, rtc::regs::Bkpr};
use oxiflipper_rescue::Notes;

/// This firmware works. It does no harm where nobody asks.
pub fn passed() {
    PWR.cr1().modify(|w| w.set_dbp(true));
    RTC.bkpr(Notes::WORD).write_value(Bkpr(Notes { starts: 0, works: true }.word()));
}
