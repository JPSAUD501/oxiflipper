// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_bluetooth::{
    Address, Beacon, Name, Pace, Pairings, Power, Properties, ReportReference, Service, Size, Structures, battery,
    information, read_switch, serial, structures, switch,
};

pub fn call() {
    keep![Name::<19>::new, Name::<19>::push, Name::<19>::as_str, Name::<19>::is_empty];
    keep![Address::chosen, Address::of_chip, Address::reversed];
    keep![Beacon::new, Beacon::data, Pace::between, Power::up_to_dbm, Power::step, structures, Structures::next];
    keep![Properties::and, Properties::has, Properties::bits, Properties::can_be_written, Properties::can_tell];
    keep![Size::longest, ReportReference::bytes, Service::<serial::Part>::new, Service::<serial::Part>::places];
    keep![Pairings::read, Pairings::start, read_switch, switch];
    keep![information::software_revision, battery::state];
    keep![serial::profile, serial::Room::new, serial::Room::value, serial::Room::receive, serial::Room::emptied];
    keep![serial::session, serial::wants_restart, serial::longest];
    black_box((&information::SERVICE, &battery::SERVICE, &serial::SERVICE));
}
