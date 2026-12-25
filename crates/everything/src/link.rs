// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_link::{Areas, Link, Program};

type Both = Link<2>;

pub fn call() {
    resident![Both];
    keep![Both::new, Both::open, Both::close, Both::feed, Both::take, Both::next, Both::wakes_at, Both::say];
    keep![Both::go_on, Both::reply, Both::app_is, Both::app_says, Both::begin, Both::progress, Both::end, Both::decide];
    keep![Both::pairings, Both::forget, Both::ask_again, Both::stop, Both::let_go_on, Both::acting];
    keep![Both::set_locked, Both::screen_changed, Both::card_changed, Both::drawn, Both::wants_picture];
    keep![Both::show_picture, Both::key, history, Areas::with, Program::end_of, Program::as_str, Program::is_empty];
}

fn history(link: &Both, after: u32) {
    crate::iterator(link.history(after));
}
