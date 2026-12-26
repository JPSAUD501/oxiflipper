// SPDX-License-Identifier: GPL-3.0-only

//! Which package the updater takes, and what it says on the way.

mod common;

use common::{Flipper, ours, package};
use oxiflipper_rescue::{PAGE, POINTER, Page};
use oxiflipper_update::{End, Part, Problem, Reason, Step};

/// Two packages on the card, and nothing that says which of them is meant.
fn with_two(image: &[u8], first: &[u8], second: &[u8]) -> Flipper {
    let flipper = Flipper::new(image);
    flipper.put("one", &package(Some(first), &[]).files());
    flipper.put("two", &package(Some(second), &[]).files());
    flipper
}

#[test]
fn the_bar_goes_forward_over_all_of_an_update() {
    let mut flipper = Flipper::new(&ours(2, 2 * PAGE));
    let text = "a line of a file\n".repeat(4000);
    let files: Vec<_> = (0..12).map(|number| format!("apps/{number}.txt")).collect();
    let files: Vec<_> = files.iter().map(|name| (name.as_str(), text.as_str())).collect();
    flipper.put("new", &package(Some(&ours(3, 40 * PAGE)), &files).files());
    flipper.ask("new");
    assert_eq!(flipper.update(), Ok(End::Ours(None)));

    let bar: Vec<u8> = flipper.told.iter().map(|(_, done)| *done).collect();
    assert!(bar.is_sorted(), "{bar:?}");
    assert!(bar.windows(2).all(|two| two[1] - two[0] <= 10), "{bar:?}");
    assert!((95..=100).contains(bar.last().expect("it says something")), "{bar:?}");
    let mut steps: Vec<Step> = flipper.told.iter().map(|(step, _)| *step).collect();
    steps.dedup();
    assert!(steps.starts_with(&[Step::Package, Step::Check, Step::Save, Step::Write, Step::Compare]), "{steps:?}");
    assert_eq!(steps.last(), Some(&Step::Files), "{steps:?}");
}

#[test]
fn a_file_that_names_no_package_leads_to_another_one_only_without_a_firmware() {
    let (old, first, second) = (ours(2, 2 * PAGE), ours(3, 2 * PAGE), ours(4, 2 * PAGE));
    let refused = |reason| Err::<End, Problem>(Step::Package.problem(reason).with(Part::Pointer));
    for pointer in ["", "/ext/", "\u{0}\u{0}\u{0}", &"/ext/update/".repeat(40)] {
        let mut flipper = with_two(&old, &first, &second);
        flipper.card.put(POINTER, pointer.as_bytes());
        assert_eq!(flipper.update(), refused(Reason::NotWhole), "{pointer:?}");
        assert!(flipper.chip.has(&old), "{pointer:?}");

        let mut empty = with_two(&old[..Page::FIRMWARE as usize * PAGE], &first, &second);
        empty.card.put(POINTER, pointer.as_bytes());
        assert_eq!(empty.update(), Ok(End::Ours(None)), "{pointer:?}");
        assert!(empty.chip.has_firmware(&first), "{pointer:?}");
    }
}

#[test]
fn a_number_from_an_old_firmware_names_a_package() {
    let (old, first, second) = (ours(2, 2 * PAGE), ours(3, 2 * PAGE), ours(4, 2 * PAGE));
    let mut flipper = with_two(&old, &first, &second);
    flipper.old_number = Some(2);
    assert_eq!(flipper.update(), Ok(End::Ours(None)));
    assert!(flipper.chip.has_firmware(&second));

    // The file counts more, because the firmware that wrote it is the newer one of the two.
    let mut flipper = with_two(&old, &first, &second);
    flipper.old_number = Some(2);
    flipper.ask("one");
    assert_eq!(flipper.update(), Ok(End::Ours(None)));
    assert!(flipper.chip.has_firmware(&first));
}
