// SPDX-License-Identifier: GPL-3.0-only

use core::panic::PanicInfo;

use crate::entry::PANICS;

/// The firmware gets no message, so that no part has the code that would put one together.
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    PANICS.tell(info.location())
}
