// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::{Change, Code, Language, Shell, System};

type Whole = Shell<System>;

pub fn call() {
    keep![Whole::new, Whole::down, Whole::up, Whole::tick, Whole::touch, happened, Whole::picture, Whole::light];
    keep![Whole::is_lit, Whole::started, Whole::may_send, Whole::command, Whole::app];
    keep![System::default, Code::new, Language::turn, Language::grip];
}

fn happened(shell: &mut Whole, event: fn(&mut System) -> Change) {
    shell.happened(event);
}
