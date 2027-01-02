// SPDX-License-Identifier: GPL-3.0-only

//! The power goes at every single write and at every page that is erased, and the device has to come back.

mod common;

use common::{Boot, Cut, Flipper, ours, package, package_of_another, theirs};
use oxiflipper_rescue::{Journal, Notes, PAGE, Page, State};
use oxiflipper_update::{End, Reason, Step};

const SETTING: (&str, &[u8]) = (".int/.desktop.settings", b"the settings of the person");

/// Counts the writes to the flash of a whole update, and then does it again and again with a cut at each of them.
fn cut_everywhere(prepare: impl Fn() -> Flipper, check: impl Fn(&mut Flipper, usize, Cut)) {
    let mut whole = prepare();
    whole.update().expect("an update that nobody cuts");
    let writes = whole.chip.power.writes;
    assert!(writes > 1000, "only {writes}");
    for cut in [Cut::Before, Cut::Torn, Cut::Weak] {
        for at in 0..writes {
            let mut flipper = prepare();
            flipper.chip.cut_after(at, cut);
            _ = flipper.update();
            assert!(flipper.chip.was_cut(), "nothing was written {at} writes in");
            check(&mut flipper, at, cut);
        }
    }
}

/// Starts the device until it starts something else than the updater.
fn settle(flipper: &mut Flipper) -> Boot {
    for _ in 0..3 {
        match flipper.boot() {
            Boot::Updater => {
                flipper.update().expect("it goes on");
            }
            other => return other,
        }
    }
    panic!("the updater never ends")
}

#[test]
fn a_new_version_of_ours_can_be_cut_at_any_write() {
    let (old, new) = (ours(2, 2 * PAGE + 700), ours(3, 3 * PAGE + 40));
    let files = package(Some(&new), &[("apps/snake.txt", "new")]).files();
    let prepare = || {
        let mut flipper = Flipper::new(&old);
        flipper.card.put(SETTING.0, SETTING.1);
        flipper.put("new", &files);
        flipper.ask("new");
        flipper
    };
    cut_everywhere(prepare, |flipper, at, cut| {
        match flipper.boot() {
            Boot::Firmware => {
                assert!(flipper.chip.has_firmware(&old) || flipper.chip.has_firmware(&new), "{cut:?} at {at}");
            }
            Boot::Updater => {
                flipper.update().expect("it goes on");
                assert_eq!(flipper.boot(), Boot::Firmware);
                assert!(flipper.chip.has_firmware(&new), "{cut:?} at {at}");
            }
            other => panic!("{other:?} after {cut:?} at {at}"),
        }
        assert_eq!(flipper.card.file(SETTING.0).as_deref(), Some(SETTING.1));
    });
}

#[test]
fn a_cut_while_it_goes_on_is_as_good_as_the_first_one() {
    let (old, new) = (ours(2, 2 * PAGE), ours(3, 2 * PAGE));
    let files = package(Some(&new), &[]).files();
    for first in (3..1100).step_by(97) {
        for second in (0..1100).step_by(61) {
            let mut flipper = Flipper::new(&old);
            flipper.put("new", &files);
            flipper.ask("new");
            for (at, cut) in [(first, Cut::Torn), (second, Cut::Weak)] {
                flipper.chip.cut_after(at, cut);
                _ = flipper.update();
                flipper.chip.restart();
            }
            assert_eq!(settle(&mut flipper), Boot::Firmware);
            assert!(flipper.chip.has_firmware(&new) || flipper.chip.has_firmware(&old), "{first} and {second}");
        }
    }
}

/// The first pages belong to the other firmware until ours come, and the other way around. While they are changed there
/// is neither, and that is when the chip starts its own bootloader. It is the only time.
#[test]
fn only_the_first_pages_of_a_change_of_firmware_need_a_computer() {
    let (other, new) = (theirs(4, 10 * PAGE + 90), ours(3, 2 * PAGE));
    let resident = usize::from(Page::RESIDENT) * 513 + 65;
    let files = package(Some(&new), &[]).files();
    let prepare = || {
        let mut flipper = Flipper::new(&other);
        flipper.put("new", &files);
        flipper.ask("new");
        flipper
    };
    cut_everywhere(prepare, |flipper, at, cut| match flipper.boot() {
        Boot::Another => assert!(flipper.chip.has(&other), "{cut:?} at {at}"),
        Boot::Rom => assert!(at < resident, "{cut:?} at {at}"),
        Boot::Updater => {
            assert_eq!(settle(flipper), Boot::Firmware);
            assert!(flipper.chip.has_firmware(&new), "{cut:?} at {at}");
        }
        Boot::Firmware => assert!(flipper.chip.has_firmware(&new), "{cut:?} at {at}"),
        Boot::Recovery => panic!("{cut:?} at {at}"),
    });
}

#[test]
fn the_way_to_another_firmware_goes_on_until_the_last_pages() {
    let (old, other) = (ours(2, 3 * PAGE), theirs(4, 11 * PAGE));
    let files = package_of_another(&other).files();
    let prepare = || {
        let mut flipper = Flipper::new(&old);
        flipper.card.put(SETTING.0, SETTING.1);
        flipper.put("mntm", &files);
        flipper.ask("mntm");
        flipper
    };
    let mut whole = prepare();
    assert_eq!(whole.update(), Ok(End::Other));
    // Each of them has 512 pieces and is erased once, and the first is erased before all of them, too.
    let last_pages = whole.chip.power.writes - (usize::from(Page::FIRMWARE) * 513 + 1);
    cut_everywhere(prepare, |flipper, at, cut| match flipper.boot() {
        Boot::Firmware => assert!(flipper.chip.has_firmware(&old), "{cut:?} at {at}"),
        Boot::Updater => {
            assert_eq!(flipper.update(), Ok(End::Other), "{cut:?} at {at}");
            assert_eq!(flipper.boot(), Boot::Another);
            assert!(flipper.chip.has(&other), "{cut:?} at {at}");
        }
        Boot::Rom => assert!(at >= last_pages, "{cut:?} at {at}"),
        // The piece that was cut last was the last one.
        Boot::Another => assert!(flipper.chip.has(&other), "{cut:?} at {at}"),
        Boot::Recovery => panic!("{cut:?} at {at}"),
    });
}

/// The card is written before and after the flash. A cut there leaves the old firmware, or the new one with its files on
/// their way.
#[test]
fn a_cut_while_the_card_is_written_loses_no_file() {
    let (old, new) = (ours(2, PAGE), ours(3, PAGE));
    let before = package(Some(&old), &[("a/one.txt", "1"), ("a/two.txt", "2"), ("a/three.txt", "3")]);
    let after = package(Some(&new), &[("a/one.txt", "1"), ("a/two.txt", "two"), ("b/four.txt", "4")]);
    let prepare = || {
        let mut flipper = Flipper::new(&old);
        flipper.card.put(SETTING.0, SETTING.1);
        flipper.put("old", &before.files());
        flipper.ask("old");
        flipper.update().expect("the version before");
        flipper.notes = Notes { starts: 1, works: true };
        flipper.card.put("a/three.txt", b"changed by the person");
        flipper.card.put("a/mine.txt", b"mine");
        flipper.put("new", &after.files());
        flipper.ask("new");
        flipper
    };
    let mut whole = prepare();
    let from = whole.card.written();
    whole.update().expect("an update that nobody cuts");
    let writes = whole.card.written() - from;
    let mut told = Vec::new();
    for at in 0..writes {
        let mut flipper = prepare();
        flipper.card.fail_after(at, oxiflipper_storage::Fault::Gone);
        // A card that is pulled out is the harder case: the flash still takes what comes after it.
        match flipper.update() {
            Err(problem) | Ok(End::Ours(Some(problem))) => told.push((problem.step, problem.reason)),
            Ok(_) => {}
        }
        flipper.chip.restart();
        assert_eq!(settle(&mut flipper), Boot::Firmware, "at {at}");
        flipper.ask("new");
        flipper.update().unwrap_or_else(|problem| panic!("{problem:?} at {at}"));
        assert!(flipper.chip.has_firmware(&new), "at {at}");
        let file = |path: &str| flipper.card.file(path).map(|bytes| String::from_utf8(bytes).expect("a text"));
        assert_eq!(file("a/one.txt").as_deref(), Some("1"), "at {at}");
        assert_eq!(file("a/two.txt").as_deref(), Some("two"), "at {at}");
        assert_eq!(file("a/three.txt"), None, "at {at}");
        let mut folders = flipper.card.names(".trash");
        folders.retain(|name| !name.ends_with(".txt"));
        let thrown = folders.iter().find_map(|id| file(&format!(".trash/{id}/three.txt")));
        assert_eq!(thrown.as_deref(), Some("changed by the person"), "at {at}");
        assert_eq!(file("a/mine.txt").as_deref(), Some("mine"), "at {at}");
        assert_eq!(file("b/four.txt").as_deref(), Some("4"), "at {at}");
        assert_eq!(file(SETTING.0).map(String::into_bytes).as_deref(), Some(SETTING.1), "at {at}");
    }
    // The person hears in which step the card was gone, and whether it was to be read or written.
    assert!(told.iter().all(|(_, reason)| matches!(reason, Reason::CardRead | Reason::CardWrite)), "{told:?}");
    told.retain(|(_, reason)| *reason == Reason::CardWrite);
    told.dedup();
    let steps: Vec<_> = told.into_iter().map(|(step, _)| step).collect();
    assert_eq!(steps, [Step::Save, Step::Files, Step::Clean, Step::Files]);
}

/// The firmware is there and only its files are not, so a package that is gone or broken is no reason to try forever.
#[test]
fn files_that_cannot_be_put_in_do_not_keep_the_firmware_from_starting() {
    let new = ours(3, PAGE);
    let mut flipper = Flipper::new(&ours(2, PAGE));
    let files = package(Some(&new), &[("a.txt", "a")]).files();
    flipper.put("new", &files);
    flipper.ask("new");
    let mut journal = Journal::read(&mut flipper.chip);
    let path = oxiflipper_rescue::Path::of(&["update/new/update.fuf"]).expect("it fits");
    journal.note(&mut flipper.chip, State::Files(path)).expect("a note");
    flipper.card.put("update/new/resources.tar.gz", b"not an archive");
    assert_eq!(flipper.boot(), Boot::Updater);
    assert!(matches!(flipper.update(), Ok(End::Ours(Some(_)))));
    assert_eq!(flipper.boot(), Boot::Firmware);
}

/// The resident part finds the updater with less of the card than the updater needs, so only the journal ends this.
#[test]
fn a_card_that_cannot_be_mounted_does_not_keep_the_firmware_from_starting() {
    let mut flipper = Flipper::new(&ours(2, PAGE));
    flipper.put("new", &package(None, &[("a.txt", "a")]).files());
    let path = oxiflipper_rescue::Path::of(&["update/new/update.fuf"]).expect("it fits");
    Journal::read(&mut flipper.chip).note(&mut flipper.chip, State::Files(path)).expect("a note");
    assert_eq!(flipper.boot(), Boot::Updater);
    flipper.card.damage(0);
    assert!(matches!(flipper.update(), Ok(End::Ours(Some(_)))));
    assert!(matches!(Journal::read(&mut flipper.chip).state(), State::Trying(_)));
    flipper.card.pull_out();
    Journal::read(&mut flipper.chip).note(&mut flipper.chip, State::Files(path)).expect("a note");
    assert!(matches!(flipper.update(), Ok(End::Ours(Some(_)))));
    assert!(matches!(Journal::read(&mut flipper.chip).state(), State::Files(_)));
}

#[test]
fn what_was_asked_for_last_goes_before_the_files_of_an_update_that_was_cut() {
    let (second, third) = (ours(3, PAGE), ours(4, PAGE));
    for is_first_there in [true, false] {
        let mut flipper = Flipper::new(&ours(2, PAGE));
        if is_first_there {
            flipper.put("second", &package(Some(&second), &[("a.txt", "2")]).files());
        }
        let path = oxiflipper_rescue::Path::of(&["update/second/update.fuf"]).expect("it fits");
        Journal::read(&mut flipper.chip).note(&mut flipper.chip, State::Files(path)).expect("a note");
        flipper.put("third", &package(Some(&third), &[("a.txt", "3")]).files());
        flipper.ask("third");
        assert_eq!(flipper.update(), Ok(End::Ours(None)));
        assert!(flipper.chip.has_firmware(&third));
        assert_eq!(flipper.card.file("a.txt").as_deref(), Some(&b"3"[..]));
    }
}

#[test]
fn a_firmware_that_never_says_that_it_works_ends_in_the_recovery() {
    let (old, new) = (ours(2, PAGE), ours(3, PAGE));
    let mut flipper = Flipper::new(&old);
    flipper.put("new", &package(Some(&new), &[]).files());
    flipper.ask("new");
    flipper.update().expect("an update");
    let mut starts = Vec::new();
    for _ in 0..4 {
        let boot = flipper.boot();
        starts.push(boot);
        flipper.notes.starts += u8::from(boot == Boot::Firmware);
    }
    assert_eq!(starts, [Boot::Firmware, Boot::Firmware, Boot::Firmware, Boot::Recovery]);
    flipper.notes.works = true;
    assert_eq!(flipper.boot(), Boot::Firmware);
}

#[test]
fn a_device_without_a_firmware_and_without_a_card_waits_in_the_recovery() {
    let mut flipper = Flipper::new(&ours(2, PAGE));
    let path = oxiflipper_rescue::Path::of(&["update/new/update.fuf"]).expect("it fits");
    let mut journal = Journal::read(&mut flipper.chip);
    journal.note(&mut flipper.chip, State::Writing(path)).expect("a note");
    assert_eq!(flipper.boot(), Boot::Recovery);
    flipper.card.pull_out();
    assert_eq!(flipper.boot(), Boot::Recovery);
}

/// The person puts in another card, which asks for a package that has only files.
#[test]
fn a_firmware_that_was_cut_is_never_whole_because_of_files_alone() {
    let new = ours(3, 2 * PAGE);
    let mut flipper = Flipper::new(&ours(2, 2 * PAGE));
    let path = oxiflipper_rescue::Path::of(&["update/gone/update.fuf"]).expect("it fits");
    Journal::read(&mut flipper.chip).note(&mut flipper.chip, State::Writing(path)).expect("a note");
    flipper.put("files", &package(None, &[("a.txt", "a")]).files());
    flipper.ask("files");
    flipper.update().expect_err("nothing here has a firmware");
    assert!(matches!(Journal::read(&mut flipper.chip).state(), State::Writing(_)));
    flipper.put("whole", &package(Some(&new), &[]).files());
    assert_eq!(settle(&mut flipper), Boot::Firmware);
    assert!(flipper.chip.has_firmware(&new));
}

#[test]
fn a_damaged_list_of_the_version_before_keeps_no_new_file_away() {
    let new = ours(3, PAGE);
    let mut flipper = Flipper::new(&ours(2, PAGE));
    flipper.card.put("Manifest", b"V:0\nF:ff\0\0\0");
    flipper.put("new", &package(Some(&new), &[("a.txt", "a")]).files());
    flipper.ask("new");
    assert_eq!(flipper.update(), Ok(End::Ours(None)));
    assert_eq!(flipper.card.file("a.txt").as_deref(), Some(&b"a"[..]));
    assert!(flipper.card.file("Manifest").is_some_and(|list| list.ends_with(b":a.txt\n")));
}
