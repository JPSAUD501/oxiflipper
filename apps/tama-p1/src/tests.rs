// SPDX-License-Identifier: GPL-3.0-only

//! With small programs of our own, because the one of the toy is not ours to have here.

use oxiflipper_kit::{Card, Pitch};
use oxiflipper_stage::{Heard, Slot, Stage};

use super::*;

/// The words at the start of a program, with nothing around them.
fn program(words: &[u16]) -> Vec<u8> {
    let mut all = vec![0xFFF_u16; Rom::WORDS];
    all[0x100..][..words.len()].copy_from_slice(words);
    all.into_iter().flat_map(u16::to_be_bytes).collect()
}

/// It counts at M0 to M2 how often it saw A, B and C down, a digit for each.
fn that_counts_keys() -> Vec<u8> {
    program(&[
        // X=F40; the display on
        0xE0F, 0xE80, 0xB71, 0xE20, 0xB40, // 05: LD A,MX; wait for all of them to be up
        0xEC2, 0xDC7, 0x705, // 08: LD A,MX; until one is down
        0xEC2, 0xDC7, 0x608, // FAN A,4; JP NZ,0E; INC M0
        0xD84, 0x70E, 0xF60, // 0E: FAN A,2; JP NZ,11; INC M1
        0xD82, 0x711, 0xF61, // 11: FAN A,1; JP NZ,05; INC M2; JP 05
        0xD81, 0x705, 0xF62, 0x005,
    ])
}

/// It beeps for 31.25 ms, 4 times in a second, as the clock says it.
fn that_beeps() -> Vec<u8> {
    program(&[
        // X=F75; Y=F21, whose second bit comes 4 times in a second
        0xE0F, 0xE80, 0xE90, 0xB75, 0x821, // 05: until it is set; then beep
        0xDB2, 0x605, 0xE28, // 08: until it is not
        0xDB2, 0x708, 0x005,
    ])
}

fn slot(rom: &[u8]) -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(save::ROM, rom);
    slot
}

fn stage(slot: Slot) -> Stage<Tamagotchi> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn counted(stage: &Stage<Tamagotchi>) -> &[u8] {
    &stage.app().toy.chip.state().memory[..3]
}

#[test]
fn the_time_of_the_pet_is_right_at_each_speed_and_stands_still_in_the_pause() {
    let mut stage = stage(slot(&that_beeps()));
    for times in [1, 2, 4] {
        let before = stage.app().toy.chip.state().cycles;
        stage.wait(20_000);
        let seconds = f64::from(stage.app().toy.chip.state().cycles - before) / 32_768.0;
        // A piece at most is not lived yet.
        assert!((seconds - f64::from(20 * times)).abs() < 0.2, "{seconds}");
        stage.press(Key::Back);
        let paused = stage.app().toy.chip.state().cycles;
        stage.wait(10_000);
        assert_eq!(stage.app().toy.chip.state().cycles, paused);
        [Key::Down, Key::Ok, Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
    }
}

#[test]
fn each_key_of_the_toy_is_down_for_as_long_as_that_of_the_device() {
    let mut stage = stage(slot(&that_counts_keys()));
    for (key, count) in [
        (Key::Left, [1, 0, 0]),
        (Key::Ok, [1, 1, 0]),
        (Key::Right, [1, 1, 1]),
        (Key::Up, [2, 1, 2]),
        (Key::Down, [2, 2, 2]),
    ] {
        stage.tap(key);
        assert_eq!(counted(&stage), count, "{key:?}");
    }
    // While one of two keys for the same is down, it is.
    stage.down(Key::Ok);
    stage.wait(100);
    stage.down(Key::Down);
    stage.up(Key::Ok);
    stage.wait(100);
    assert_eq!(counted(&stage), [2, 3, 2]);
    // The pause lets go of it, and it stays so.
    stage.press(Key::Back);
    stage.press(Key::Ok);
    stage.up(Key::Down);
    stage.tap(Key::Left);
    assert_eq!(counted(&stage), [3, 3, 2]);
}

#[test]
fn the_buzzer_is_heard_as_long_and_as_often_as_in_the_toy() {
    let mut stage = stage(slot(&that_beeps()));
    stage.wait(10_000);
    let tones: Vec<&Heard> = stage.heard().iter().filter(|heard| heard.note.volume > 0).collect();
    assert!(tones.iter().all(|heard| heard.note.pitch == Pitch::hertz(4096)));
    let sounded: u32 = tones.iter().filter_map(|heard| Some(heard.until? - heard.from)).sum();
    // 4 in a second, for 31.25 ms each.
    assert!((1_200..=1_340).contains(&sounded), "{sounded}");
    stage.press(Key::Back);
    assert!(!stage.is_sounding());
}

#[test]
fn a_pet_lives_on_behind_the_lock_and_calls_its_person() {
    let mut stage = stage(slot(&that_beeps()));
    // The panel of the firmware.
    stage.hold(Key::Back, 1_000);
    assert!(matches!(stage.app().screen, Screen::Covered));
    let before = stage.app().toy.chip.state().cycles;
    stage.wait(10_000);
    assert!(stage.app().toy.chip.state().cycles - before > 9 * 32_768);
    assert!(stage.app().called.is_some());
}

#[test]
fn a_pet_goes_on_where_it_was() {
    let mut first = stage(slot(&that_counts_keys()));
    first.tap(Key::Left);
    first.press(Key::Back);
    first.press(Key::Back);
    assert!(first.has_left());
    assert_eq!(first.slot().bytes(save::PET).map(<[u8]>::len), Some(save::LENGTH));
    let mut second = stage(first.slot().clone());
    second.tap(Key::Left);
    assert_eq!(counted(&second), [2, 0, 0]);
}

#[test]
fn a_pet_that_is_not_saved_is_not_left_without_a_word() {
    let mut stage = stage(slot(&that_counts_keys()));
    stage.tap(Key::Left);
    let card = stage.slot().clone();
    stage.change_slot(|slot| *slot = Slot::new(Card::Out));
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(!stage.has_left());
    stage.change_slot(|slot| *slot = card);
    // Try again
    stage.press(Key::Ok);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().bytes(save::PET).map(|pet| pet[53]), Some(1));
}

#[test]
fn the_pet_of_another_card_stays_there() {
    let mut other = stage(slot(&that_counts_keys()));
    other.tap(Key::Right);
    other.press(Key::Back);
    let other = other.slot().clone();
    let mut stage = stage(slot(&that_counts_keys()));
    stage.tap(Key::Left);
    stage.press(Key::Back);
    let own = stage.slot().clone();
    stage.press(Key::Ok);
    stage.tap(Key::Left);
    stage.change_slot(|slot| *slot = other.clone());
    stage.press(Key::Back);
    assert_eq!(stage.app().saved, Saved::Not(NotSaved::Another));
    assert_eq!(stage.slot().bytes(save::PET), other.bytes(save::PET));
    // Its own card is back.
    stage.change_slot(|slot| *slot = own);
    stage.press(Key::Back);
    assert!(stage.has_left());
}

/// No way through the app loses the file of a pet that it cannot read.
#[test]
fn a_file_that_is_no_pet_stays_on_the_card() {
    let mut slot = slot(&that_counts_keys());
    slot.put(save::PET, b"TLST\x01 of another version");
    let before = slot.clone();
    let mut stage = stage(slot);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().bytes(save::PET), before.bytes(save::PET));
    let mut stage = self::stage(before.clone());
    stage.press(Key::Ok);
    assert!(stage.app().is_playing());
    assert_eq!(stage.slot().bytes(save::OLD_PET), before.bytes(save::PET));
}

#[test]
fn a_card_that_fails_for_a_moment_does_not_bring_a_new_pet() {
    let mut first = stage(slot(&that_counts_keys()));
    first.tap(Key::Left);
    first.press(Key::Back);
    let mut slot = first.slot().clone();
    slot.trouble = Some(Trouble::Damaged);
    let mut stage = stage(slot);
    assert!(!stage.app().has_pet());
    stage.change_slot(|slot| slot.trouble = None);
    stage.press(Key::Ok);
    assert_eq!(counted(&stage), [1, 0, 0]);
}

#[test]
fn a_program_is_chosen_once_and_checked_before_it_is_kept() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("toy.bin", &that_counts_keys());
    let mut stage = stage(slot);
    // The list of the files, and the only one in it, which is two folders down.
    while !stage.app().has_pet() {
        assert!(stage.slot().bytes(save::ROM).is_none());
        stage.press(Key::Ok);
    }
    assert_eq!(stage.slot().bytes(save::ROM), stage.slot().bytes("toy.bin"));

    let mut slot = self::slot(&that_counts_keys());
    slot.choose("/ext/other.bin", b"not a program");
    let stage = Stage::<Tamagotchi>::with_file(slot, "/ext/other.bin", Language::English, Turn::Landscape);
    assert!(matches!(stage.app().screen, Screen::Waiting(Waiting::WrongSize)));
    assert_eq!(stage.slot().bytes(save::ROM), Some(that_counts_keys().as_slice()));
}

#[test]
fn the_pet_does_not_keep_the_display_lit() {
    // It turns all dots on and off with the clock: F71 is 4 or 0.
    let mut stage = stage(slot(&program(&[0xE0F, 0xE80, 0xE90, 0xB71, 0x821, 0xEC3, 0xC84, 0xEC8, 0x005])));
    stage.wait(60_000);
    assert!(!stage.is_lit());
}

#[test]
fn the_screen_that_the_person_chose_is_there_the_next_time() {
    let mut first = stage(slot(&that_counts_keys()));
    [Key::Back, Key::Down, Key::Down, Key::Right, Key::Back].into_iter().for_each(|key| first.press(key));
    let mut second = stage(first.slot().clone());
    second.press(Key::Back);
    assert_eq!(second.app().layout, Layout::Full);
}
