// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_kit::With;

/// How far the device is leant from lying flat, in tenths of a degree, as the person sees the picture: `right` is over
/// zero when its right side is down, and `down` when the side towards them is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tilt {
    pub right: i32,
    pub down: i32,
}

impl Tilt {
    /// What the sensor of the Video Game Module says now. None is that there is no module, and then a game has its
    /// keys.
    ///
    /// This is the one place where our games ask for it. The kit has no such value yet, so there never is one. When it
    /// has, its two angles go through [`Tilt::seen`] here, and no game changes.
    pub const fn now(_with: &With<'_>) -> Option<Self> {
        None
    }

    /// From the two angles that Momentum's filter makes of the sensor. They are of the device in landscape: `pitch` is
    /// over zero when its left side is down, and `roll` when the side away from the person is.
    pub const fn seen(pitch: i32, roll: i32, turn: Turn) -> Self {
        match turn {
            Turn::Landscape => Self { right: -pitch, down: -roll },
            Turn::LeftHanded => Self { right: pitch, down: roll },
            // The right of the picture is where the display has its top, and the foot of the picture is on its right.
            Turn::Portrait => Self { right: roll, down: -pitch },
        }
    }

    /// Which way a thing goes that has one pace, to the right and down: each is -1, 0 or 1. The angles are those of
    /// Momentum's Air Labyrinth. Whoever plays holds the device leant towards them, so up takes more than down.
    pub const fn ways(self) -> (i32, i32) {
        let across = match self.right {
            91.. => 1,
            ..=-91 => -1,
            _ => 0,
        };
        let down = match self.down {
            51.. => 1,
            ..=-201 => -1,
            _ => 0,
        };
        (across, down)
    }
}
