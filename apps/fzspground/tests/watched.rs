// SPDX-License-Identifier: GPL-3.0-only AND MIT

use oxiflipper_design::{Key, Turn};
use oxiflipper_fzspground::App;
use oxiflipper_kit::{Card, Language, Rights};
use oxiflipper_stage::{Slot, Stage};

const SHARED: &str = "/ext/spground.cfg";

#[test]
fn the_options_go_to_the_file_of_momentum_or_to_our_own() {
    for (is_allowed, name) in [(true, SHARED), (false, "spground.cfg")] {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put(SHARED, b"70000 4 1000 16000 16 1 2 10");
        let mut stage = Stage::<App>::new(slot, Language::English, Turn::Landscape);
        if !is_allowed {
            stage.allow(Rights::NONE);
        }
        for key in [Key::Ok, Key::Right, Key::Back] {
            stage.press(key);
        }
        // What was there is still there, but for the one that changed, and for the time that nobody chose.
        assert_eq!(stage.slot().text(name), Some("71000 4 500 16000 16 1 2 10\n"), "{name}");
    }
}
