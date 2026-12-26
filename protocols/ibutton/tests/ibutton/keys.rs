// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Dallas, Key, Metakom, Model, Protocol, Rom};

/// The key of application note 27 of Maxim.
#[test]
fn a_check_is_that_of_maxim() {
    let rom = Rom([0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2]);
    assert!(rom.is_right());
    let wrong = Rom([0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA3]);
    assert_eq!((wrong.is_right(), wrong.check(), wrong.right_check()), (false, 0xA3, 0xA2));
    assert_eq!(wrong.corrected(), rom);
}

/// As the `apply_edits` of each key does upstream: the family is not up to the person, except for a generic key.
#[test]
fn a_key_made_by_hand_has_its_family_and_its_check() {
    let typed = [0x55, 0xDE, 0xAD, 0xBE, 0xEF, 0xFA, 0xCE, 0x00];
    let key = Dallas::by_hand(Model::Ds1992, typed);
    assert_eq!(key.rom, Rom([0x08, 0xDE, 0xAD, 0xBE, 0xEF, 0xFA, 0xCE, 0x4E]));
    assert_eq!(Dallas::by_hand(Model::Generic, typed).rom, Rom(typed));
    assert_eq!(Key::by_hand(Protocol::Cyfral, &[1, 2, 3]), None);
}

/// Upstream takes any Metakom that is typed, and then does not hear it when it is sent.
#[test]
fn a_metakom_needs_an_even_number_of_ones_in_each_byte() {
    assert!(Metakom([0x03, 0xFF, 0x00, 0x81]).is_right());
    assert!(!Metakom([0x03, 0xFF, 0x01, 0x81]).is_right());
}
