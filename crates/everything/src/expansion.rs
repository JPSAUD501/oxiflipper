// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Deref;

use oxiflipper_expansion::{Data, Frame, Host, Module, Packet, Port, Reader};

pub fn call() {
    // It waits for a module for as long as the device is on.
    resident![Host];
    keep![Host::new, Host::listen, Host::lend, Host::take_back, Host::is_connected, Host::called, Host::feed];
    keep![Host::line_error, Host::next, Host::opened, Host::session_over, Host::heard, Host::took, say];
    keep![Host::wakes_at, Host::tick, Port::from_momentum];
    // The side of a module. The device never needs it, and nothing here says that of a function.
    keep![Module::new, Module::ask, Module::feed, Module::line_error, Module::next, Module::heard, Module::took];
    keep![module_say, Module::wakes_at, Module::tick];
    keep![Frame::packet, Data::first_of, Data::deref, Packet::deref, Reader::new, Reader::default, Reader::read];
}

fn say(host: &mut Host, now: u64, fill: fn(&mut [u8]) -> usize) {
    host.say(now, fill);
}

fn module_say(module: &mut Module, now: u64, fill: fn(&mut [u8]) -> usize) {
    module.say(now, fill);
}
