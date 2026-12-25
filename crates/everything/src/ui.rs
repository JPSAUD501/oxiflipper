// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::{Change, Code, Language, Shell, System};

type Whole = Shell<System>;

pub fn call() {
    keep![
        Whole::new,
        Whole::down,
        Whole::up,
        Whole::tick,
        Whole::start_up,
        Whole::is_off,
        Whole::is_stopping,
        went_on,
        happened,
        Whole::picture,
        Whole::light
    ];
    keep![Whole::is_lit, Whole::started, Whole::may_send, Whole::command, Whole::app, Whole::lock];
    keep![System::default, Code::new, Language::turn, Language::grip];
}

fn happened(shell: &mut Whole, event: fn(&mut System) -> Change) -> bool {
    shell.happened(event)
}

fn went_on(shell: &mut Whole, event: fn(&mut System) -> Change) {
    shell.went_on(event);
}
