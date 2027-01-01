// SPDX-License-Identifier: GPL-3.0-only

//! Screens that are not there, so that what programs ask of them is called and nothing behind it counts.

use core::hint::black_box;

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::{
    App, AtHome, Change, Device, Favorites, LentPicture, Nature, Needs, Settings, Shown, Work,
};

use crate::doors::anything;

pub struct Screens;

/// As large as one of an area.
#[derive(Clone, PartialEq)]
pub struct Does([u32; 16]);

impl Work for Does {
    fn effect(&self) -> Effect {
        anything()
    }
    fn name(&self) -> &str {
        anything()
    }
    fn needs(&self) -> Needs {
        anything()
    }
}

impl App for Screens {
    type Work = Does;
    type Found = ();
    type Picture = &'static mut LentPicture;
    type Home = &'static mut AtHome;

    fn at_home(&mut self) -> Self::Home {
        anything()
    }
    fn nature(&self) -> Nature {
        anything()
    }
    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        black_box((to, settings, favorites));
    }
    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        black_box((touch, is_ok, device));
        anything()
    }
    fn end(&mut self, device: &mut Device<'_>) -> Change {
        black_box(device);
        anything()
    }
    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        black_box(device);
        anything()
    }
    fn home(&mut self, device: &mut Device<'_>) {
        black_box(device);
    }
    fn work(&self) -> Option<Self::Work> {
        anything()
    }
}
