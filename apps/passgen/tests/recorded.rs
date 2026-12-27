// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Battery, Card, Language, Rgb};
use oxiflipper_passgen::{Kind, PasswordGenerator};
use oxiflipper_stage::{Body, Slot, Stage};

/// Momentum throws away one byte too many of each kind, so its last letter comes up less often than the others. Every
/// byte that it keeps gives the same letter here.
#[test]
fn each_byte_gives_the_letter_of_momentum_and_no_letter_comes_up_more_often() {
    let golden = oxiflipper_golden::open("apps/passwords");
    assert_eq!(golden.cases().len(), Kind::ALL.len());
    for (case, kind) in golden.cases().iter().zip(Kind::ALL) {
        assert_eq!(case.name(), kind.name());
        let theirs = case.quoted("letters");
        let mut times = [0; 256];
        for (byte, their) in (0..=u8::MAX).zip(theirs) {
            let our = kind.letter(byte);
            assert!(their == b' ' || our == Some(their), "{}: {byte}", case.name());
            our.into_iter().for_each(|letter| times[usize::from(letter)] += 1);
        }
        let mut times: Vec<i32> = times.into_iter().filter(|times| *times > 0).collect();
        times.dedup();
        assert_eq!(times.len(), 1, "{}", case.name());
    }
}

#[test]
fn the_light_tells_a_new_password_from_an_end() {
    let mut stage = Stage::<PasswordGenerator>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
    // Eight more letters, and then there is nothing further on.
    for at in 0..9 {
        stage.down(Key::Right);
        assert_eq!(stage.light(), Some(if at < 8 { Rgb::BLUE } else { Rgb::RED }), "press {at}");
        stage.up(Key::Right);
        stage.wait(200);
        assert_eq!(stage.light(), None);
    }
}

#[test]
fn without_the_bytes_of_the_chip_there_is_no_password() {
    let broken = Body::new(Battery::default(), Vec::new());
    let (language, turn) = (Language::English, Turn::Landscape);
    let mut stage = Stage::<PasswordGenerator>::with_body(Slot::new(Card::Out), broken, language, turn);
    let told = stage.draw();
    stage.press(Key::Up);
    assert!(stage.draw() == told, "there is nothing to change yet");
    stage.change_body(|body| *body = Body::default());
    stage.press(Key::Ok);
    assert!(stage.draw() == Stage::<PasswordGenerator>::new(Slot::new(Card::Out), language, turn).draw());
}
