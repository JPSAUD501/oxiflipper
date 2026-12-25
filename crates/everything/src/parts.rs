// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_parts::{
    charger::{self, Change},
    gauge::{self, Entry, Operation},
    identity::{Identity, Panel},
    keys::{Contacts, Pace},
    light,
};

pub fn call() {
    keep![Change::over, charger::is_charging, gauge::is_first_battery];
    keep![Operation::access, Operation::has_started, Operation::is_updating, Entry::select, Entry::is, Entry::change];
    keep![Identity::read, Identity::name, Panel::contrast, Contacts::read, Contacts::is_at_rest, Pace::wait];
    keep![light::color, light::display, light::towards];
    black_box((&charger::START, &gauge::BATTERY, &light::START));
}
