// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Protocol::{self, *};
use oxiflipper_nfc::Scan;

/// What is asked and what is found with a card that knows these protocols, and nothing near for the first few times.
fn scan(knows: &[Protocol], alone: usize) -> (Vec<Protocol>, Vec<Protocol>) {
    let mut scan = Scan::new();
    let mut asked = Vec::new();
    while let Some(protocol) = scan.next() {
        scan.tried(asked.len() >= alone && knows.contains(&protocol));
        asked.push(protocol);
    }
    (asked, scan.found().collect())
}

/// Momentum's order, read in `nfc_scanner.c`: each root once from the first that is there, and then what stands on it.
#[test]
fn a_card_is_asked_in_momentums_order() {
    let (asked, found) = scan(&[Iso14443_3a, Classic], 0);
    let children = [Iso14443_4a, Ultralight, Classic];
    assert_eq!(asked, [&[Iso14443_3a, Iso14443_3b, Iso15693_3, Felica, St25tb][..], &children].concat());
    assert_eq!(found, [Classic]);
}

#[test]
fn a_card_that_comes_late_is_found_too() {
    let (asked, found) = scan(&[Felica], 5 + 1);
    assert_eq!(asked.len(), 5 + 3 + 5, "a round without a card, three roots, and all from FeliCa on");
    assert_eq!(found, [Felica]);
}

#[test]
fn only_what_nothing_stands_on_is_told() {
    let phone = [Iso14443_3a, Iso14443_4a, Emv, Type4, Felica, Iso14443_3b];
    assert_eq!(scan(&phone, 2).1, [Iso14443_3b, Felica, Type4, Emv]);
    let (asked, found) = scan(&[Iso15693_3], 0);
    assert_eq!((asked.last(), found), (Some(&Slix), vec![Iso15693_3]));
}
