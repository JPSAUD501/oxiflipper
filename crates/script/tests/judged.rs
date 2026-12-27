// SPDX-License-Identifier: GPL-3.0-only

//! What our engine does with the JavaScript and the TypeScript of today, against what Node does. `tools/script-judges`
//! says how the answers are recorded.

extern crate alloc;

#[allow(dead_code, reason = "the other tests need the rest")]
mod shell;

use std::collections::BTreeSet;

use shell::judged;

/// The list of what does not work yet is in `failing.txt`. It gets shorter, and never longer.
#[test]
fn every_script_does_what_it_does_on_node() {
    let list = std::fs::read_to_string(judged::folder("failing.txt")).expect("the list is there");
    let mut known: BTreeSet<&str> = list.lines().collect();
    let (mut wrong, mut better) = (String::new(), String::new());
    for script in judged::all() {
        match (script.fault(), known.remove(script.name.as_str())) {
            (Some(why), false) => wrong += &format!("{}\n{}{why}\n", script.name, script.source),
            (None, true) => better += &format!("{}\n", script.name),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
    assert!(better.is_empty(), "these work now, so take them off failing.txt:\n{better}");
    assert!(known.is_empty(), "failing.txt has names that nothing has: {known:?}");
}
