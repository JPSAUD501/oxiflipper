// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_malveke_gb_photo::GbPhoto;
use oxiflipper_stage::{Slot, Stage};

const SAVE: &str = "/ext/apps_data/malveke/rams/Camera.sav";
const IMAGE: usize = 54 + 3 * 128 * 112;

/// A whole save, with the third and the last picture deleted.
fn camera() -> Vec<u8> {
    let mut save = vec![0; 0x20000];
    for at in [2, 29] {
        save[0x11B2 + at] = 0xFF;
    }
    // The first dot of each picture is black, and the rest of its line in the shade that it has.
    for at in 0..30 {
        save[0x2000 + 0x1000 * at] = 0x80 | at as u8;
        save[0x2001 + 0x1000 * at] = 0x80;
    }
    save
}

/// With the list of the save on.
fn stage() -> Stage<GbPhoto> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose(SAVE, &camera());
    let mut stage = Stage::new(slot, Language::English, Turn::Landscape);
    press(&mut stage, &[Key::Ok, Key::Ok]);
    stage
}

fn press(stage: &mut Stage<GbPhoto>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn images(stage: &Stage<GbPhoto>) -> Vec<String> {
    stage.slot().names().filter(|name| name.starts_with("photos/")).map(str::to_owned).collect()
}

#[test]
fn all_but_the_deleted_are_saved_and_the_save_stays_as_it_is() {
    let mut stage = stage();
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    stage.wait(5000);
    let images = images(&stage);
    assert_eq!(images.len(), 28);
    for at in [2, 29] {
        assert!(!images.iter().any(|name| name.ends_with(&format!("-{at}.bmp"))), "{at} was deleted");
    }
    assert!(images.iter().all(|name| stage.slot().bytes(name).is_some_and(|image| image.len() == IMAGE)));
    assert!(stage.slot().bytes("rams/Camera.sav") == Some(camera().as_slice()));
}

#[test]
fn it_goes_on_from_the_picture_that_did_not_fit() {
    let mut stage = stage();
    press(&mut stage, &[Key::Down]);
    // One of them has 85 pieces, so the card is full in the third.
    stage.change_slot(|slot| slot.room = Some(IMAGE - 1));
    press(&mut stage, &[Key::Ok]);
    stage.wait(5000);
    assert_eq!(images(&stage).len(), 0);

    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[Key::Ok]);
    stage.wait(5000);
    assert_eq!(images(&stage).len(), 30);
}

#[test]
fn the_colors_stay_for_the_next_time() {
    let mut first = stage();
    // The second palette, and the first dot of the first picture in its darkest shade.
    press(&mut first, &[Key::Down, Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    press(&mut first, &[Key::Back, Key::Back]);
    assert!(first.has_left());

    let mut second = Stage::<GbPhoto>::new(first.slot().clone(), Language::English, Turn::Landscape);
    press(&mut second, &[Key::Ok, Key::Ok, Key::Ok, Key::Ok]);
    let images = images(&second);
    let image = second.slot().bytes(&images[0]).expect("it is saved");
    assert_eq!(image[54..57], [0x0F, 0x38, 0x0F]);
}
