// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_qrcode::QrCode;
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_typed_text_is_there_until_it_is_saved() {
    for turn in [Turn::Landscape, Turn::Portrait] {
        let mut stage = Stage::<QrCode>::new(Slot::new(Card::In(&[])), Language::English, turn);
        let press = |stage: &mut Stage<QrCode>, keys: &[Key]| keys.iter().for_each(|key| stage.press(*key));
        press(&mut stage, &[Key::Down, Key::Ok]);
        stage.type_text("Hello");

        // The card says no, and then the person does.
        stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
        stage.type_text("Greeting");
        assert!(!stage.is_typing(), "{turn:?}");
        press(&mut stage, &[Key::Back, Key::Right, Key::Up, Key::Ok, Key::Back]);
        assert_eq!(stage.slot().names().count(), 0, "{turn:?}");
        // Nobody loses it with one key too many.
        press(&mut stage, &[Key::Back, Key::Back, Key::Ok]);

        stage.change_slot(|slot| slot.trouble = None);
        press(&mut stage, &[Key::Right, Key::Up, Key::Ok]);
        stage.type_text("Greeting");
        let saved = "Filetype: QRCode\nVersion: 0\nMessage: Hello\n";
        assert_eq!(stage.slot().text("Greeting.qrcode"), Some(saved), "{turn:?}");
    }
}
