// SPDX-License-Identifier: GPL-3.0-only

//! For the Flipper this is the program that goes in the package. On a computer it draws the scenes of the app, in the
//! folder `pictures`.

#![cfg_attr(target_os = "none", no_std, no_main)]

// The number is how much stack the app gets, in bytes. With too little the app ends the first time that it goes that deep.
#[cfg(target_os = "none")]
oxiflipper_program::app!(oxiflipper_starter::Starter, stack: 4096);

#[cfg(not(target_os = "none"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    oxiflipper_pictures::draw_app::<oxiflipper_starter::Starter>("pictures".as_ref())
}
