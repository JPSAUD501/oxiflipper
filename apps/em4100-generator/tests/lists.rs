// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_em4100_generator::{Em4100Generator, codes::list};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_card_gives_the_list_that_momentum_writes() {
    for case in oxiflipper_golden::open("apps/em4100-generator").cases() {
        let byte = |at: usize| u8::from_str_radix(&case.name()[at..at + 2], 16).expect("a number");
        assert_eq!(list([byte(0), byte(2)]).to_vec(), case.quoted("list"), "{}", case.name());
    }
}

#[test]
fn a_list_from_before_is_only_replaced_when_the_person_says_so() {
    const LIST: &str = "/ext/lfrfid_fuzzer/em4100_gen.txt";
    const SECOND: &str = "/ext/lfrfid_fuzzer/em4100_gen 2.txt";
    let new = list([0xDC, 0x69]);
    let stage = || {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put(LIST, b"old");
        slot.choose(
            "/ext/lfrfid/Gym.rfid",
            b"Filetype: Flipper RFID key\nVersion: 1\nKey type: EM4100\nData: DC 69 66 0F 12\n",
        );
        let stage =
            Stage::<Em4100Generator>::with_file(slot, "/ext/lfrfid/Gym.rfid", Language::English, Turn::Landscape);
        assert_eq!(stage.slot().text(LIST), Some("old"));
        stage
    };
    let mut both = stage();
    both.press(Key::Ok);
    assert_eq!((both.slot().text(LIST), both.slot().bytes(SECOND)), (Some("old"), Some(&new[..])));

    let mut one = stage();
    one.press(Key::Down);
    // That key lit the display, and OK waits until there was time to read it.
    one.wait(2_000);
    one.press(Key::Ok);
    assert_eq!((one.slot().bytes(LIST), one.slot().bytes(SECOND)), (Some(&new[..]), None));
}
