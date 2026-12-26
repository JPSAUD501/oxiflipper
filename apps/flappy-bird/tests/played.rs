// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Content, Key, Turn};
use oxiflipper_flappy_bird::App;
use oxiflipper_kit::{App as _, Card, Language};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "flappy_high.save";

fn heading(stage: &Stage<App>) -> String {
    let mut heading = String::new();
    stage.app().show(Language::English, &mut |view| {
        if let Content::Message(message) = &view.content {
            heading = message.heading.to_owned();
        }
    });
    heading
}

#[test]
fn a_best_of_momentum_is_read_as_momentum_reads_it() {
    let mut count = 0;
    for case in oxiflipper_golden::open("apps/flappy_bird").cases() {
        let (Some(best), Some(name)) = (case.find("best"), case.name().strip_prefix("file ")) else { continue };
        let mut slot = Slot::new(Card::In(&[]));
        if name != "none" {
            slot.put(FILE, &case.hex("bytes"));
        }
        let expected = if best == "0" { String::new() } else { format!("Best: {best}") };
        assert_eq!(heading(&Stage::new(slot, Language::English, Turn::Landscape)), expected, "{name}");
        count += 1;
    }
    assert_eq!(count, 6);
}

#[test]
fn a_best_is_written_as_momentum_writes_it() {
    let golden = oxiflipper_golden::open("apps/flappy_bird");
    let is_first_point = |saved: &&oxiflipper_golden::Case| saved.find("saved") == Some("01000000");
    let saved = golden.cases().iter().find(is_first_point).expect("a flight with one point").hex("saved");
    // The last scene has no card, and one pipe is behind the bird in it.
    let scene = App::SCENES.last().expect("a scene");
    for (on_the_card, kept) in [(None, saved.as_slice()), (Some([31, 0, 0, 0]), &[31, 0, 0, 0])] {
        let mut stage = Stage::<App>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| {
            *slot = Slot::new(Card::In(&[]));
            if let Some(best) = on_the_card {
                slot.put(FILE, &best);
            }
        });
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text(FILE).map(str::as_bytes), Some(kept));
    }
}
