// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "scripts"))]

pub use oxiflipper_area_scripts::Scripts;
use oxiflipper_area_scripts::Work;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;

/// The engine has the script that is paused and what the last one printed, so it does the works of these screens too, and
/// it is in the flash.
pub(crate) async fn work(_: &Work) -> Ending {
    Ending::Failed(ProblemCode::Unsupported)
}
