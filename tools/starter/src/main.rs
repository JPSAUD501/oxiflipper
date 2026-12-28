// SPDX-License-Identifier: GPL-3.0-only

//! Draws the scenes of the app on a computer, in the folder `pictures`.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    oxiflipper_pictures::draw_app::<oxiflipper_starter::Starter>("pictures".as_ref())
}
