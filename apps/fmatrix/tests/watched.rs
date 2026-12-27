// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_fmatrix::App;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

fn press(stage: &mut Stage<App>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

#[test]
fn the_options_are_there_the_next_time() {
    let mut stage = Stage::<App>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    // The capitals go away, and come back because nothing else would fall. Then the slowest goes over the fastest.
    let down = [Key::Down; 6];
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Down, Key::Right, Key::Up]);
    press(&mut stage, &down);
    press(&mut stage, &[Key::Right, Key::Right, Key::Right, Key::Right, Key::Back]);
    let saved = "Filetype: Oxiflipper Fmatrix Settings\nVersion: 1\nCapitals: true\nSmall_letters: true\nNumbers: false\n\
                 Symbols: false\nInverted: false\nMax_speed: 5\nMin_speed: 5\nSpawn_rate: 5\nMax_length: 10\n\
                 Min_length: 3\n";
    assert_eq!(stage.slot().text("settings.txt"), Some(saved));

    // The next time it reads that, and a Reset puts the first ones back.
    let mut next = Stage::<App>::new(stage.slot().clone(), Language::English, Turn::Portrait);
    press(&mut next, &[Key::Ok, Key::Up]);
    // It is only done once the person had the time to read it.
    next.wait(2_000);
    press(&mut next, &[Key::Ok, Key::Back]);
    let first = saved.replace("Small_letters: true", "Small_letters: false");
    let first = first.replace("Max_speed: 5", "Max_speed: 3").replace("Min_speed: 5", "Min_speed: 1");
    assert_eq!(next.slot().text("settings.txt"), Some(first.as_str()));
}
