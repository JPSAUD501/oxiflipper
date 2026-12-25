// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App as _, Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_t_rex_runner::App;

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper T-Rex Runner Best\nVersion: 1\nBest: 24\n";
    const TWO: &str = "Filetype: Oxiflipper T-Rex Runner Best\nVersion: 1\nBest: 2\n";
    // The last scene has no card, and two cactuses are behind the dinosaur in it.
    let scene = App::SCENES.last().expect("a scene");
    for (card, kept) in [(Card::In(&[]), TWO), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        let mut stage = Stage::<App>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
    }
}
