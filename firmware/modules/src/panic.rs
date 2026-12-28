// SPDX-License-Identifier: GPL-3.0-only

use core::panic::PanicInfo;

use crate::entry::PANICS;

/// Whoever reads the `PanicInfo` brings the path of every file with a panic into the part.
#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    PANICS.tell()
}
