// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_badusb::{Check, Layout, Problem, Run, Summary};

pub fn call() {
    keep![check, finish, Check::new, Layout::read, Layout::stroke];
    keep![
        Run::new,
        Run::read,
        Run::next,
        Run::status,
        Run::set_lamps,
        Run::connected,
        Run::disconnected,
        Run::cannot_read,
        Run::pause,
        Run::resume,
        Run::go_on,
        Run::stop,
    ];
}

fn check(check: &mut Check<'_>, part: &[u8], found: &mut dyn FnMut(Problem)) {
    check.read(part, found);
}

fn finish(check: Check<'_>, found: &mut dyn FnMut(Problem)) -> Summary {
    check.finish(found)
}
