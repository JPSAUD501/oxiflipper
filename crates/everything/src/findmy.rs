// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_files::Line;
use oxiflipper_findmy::{
    Battery, Contents, Network, Pair, PrivateKey, PublicKey, Seconds, Signal, State, Strength, Tag,
};

pub fn call() {
    keep![Network::length, Network::of, Battery::of_percent];
    keep![Tag::new, Tag::of_key, Tag::network, Tag::address, Tag::data, Tag::data_with];
    keep![Signal::new, Signal::in_file, Signal::data, Signal::network, Signal::tag];
    keep![PublicKey::read, PublicKey::in_file, PublicKey::hash, PrivateKey::new, PrivateKey::bytes];
    keep![Pair::new, Pair::public, Pair::file_name, write];
    keep![State::read, lines, State::beacon, Seconds::new, Seconds::get, Seconds::default];
    keep![Strength::new, Strength::get, Strength::default];
}

fn write(pair: &Pair, contents: Contents, out: &mut &mut dyn fmt::Write) -> fmt::Result {
    pair.write(contents, out)
}

fn lines(state: &State, write: &mut dyn FnMut(&[Line<'_>])) {
    state.lines(|lines| write(&lines));
}
