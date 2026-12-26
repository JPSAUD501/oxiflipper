// SPDX-License-Identifier: GPL-3.0-only

//! The way between the areas of a device: what one asks of another, what comes back, and how deep it goes.

use oxiflipper_design::Key;
use oxiflipper_protocol::oxi::ProblemCode;

use super::stand_in::Device;

fn screen(device: &mut Device) -> String {
    device.sees().0
}

/// Opens the list on this row of the first screen, and what can be done with the first thing in it.
fn things(row: usize) -> Device {
    let mut device = Device::new();
    (0..row).for_each(|_| device.press(Key::Down));
    device.press(Key::Ok);
    device.press(Key::Ok);
    device
}

#[test]
fn an_errand_says_what_came_of_it() {
    let trash: [(usize, &str, &str); 6] = [
        (0, "Delete", "trash 7"),
        (1, "Delete", "not done"),
        (2, "Delete", "deleted"),
        (0, "Rename", "/ext/nfc/Porta.nfc"),
        (0, "Move", "/ext/nfc/Trabalho/Casa.nfc"),
        (0, "Details", "left"),
    ];
    for (row, action, heard) in trash {
        let mut device = things(row);
        device.does(action);
        if action == "Details" {
            assert_eq!(screen(&mut device), "keeper.details");
            device.press(Key::Back);
        } else {
            assert_eq!(screen(&mut device), "keeper.ask", "{action}");
            device.press(Key::Down);
            device.press(Key::Ok);
            device.wait(1500);
        }
        assert_eq!(device.sees(), ("things.does".to_owned(), heard.to_owned()), "{row} {action}");
    }
}

#[test]
fn a_no_leaves_things_as_they_were() {
    for no in [Key::Ok, Key::Back] {
        let mut device = things(0);
        device.does("Delete");
        device.press(no);
        assert_eq!(device.sees(), ("things.does".to_owned(), "left".to_owned()), "{no:?}");
    }
}

#[test]
fn the_first_screen_is_as_the_person_left_it() {
    let mut device = Device::new();
    device.press(Key::Right);
    device.press(Key::Down);
    device.press(Key::Ok);
    device.press(Key::Back);
    assert_eq!((screen(&mut device).as_str(), device.row()), ("front.right", Some(1)));

    device.press(Key::Ok);
    device.press(Key::Ok);
    assert_eq!(device.shell.open("front", None), Ok(()));
    assert_eq!((screen(&mut device).as_str(), device.row()), ("front.right", Some(1)));
}

/// However deep the person goes, each Back is one step of the same way, until it ends on the first screen.
#[test]
fn what_makes_room_is_there_again_on_the_way_back() {
    let mut device = things(1);
    device.does("Draft");
    device.press(Key::Ok);
    device.press(Key::Ok);
    assert_eq!(screen(&mut device), "draft", "the list made room for the third one");
    for _ in 0..2 {
        device.press(Key::Back);
        assert_eq!(screen(&mut device), "draft");
    }
    device.press(Key::Back);
    assert_eq!(device.sees(), ("things".to_owned(), "left".to_owned()));
    device.press(Key::Back);
    assert_eq!((screen(&mut device).as_str(), device.row()), ("front.left", Some(1)));
}

/// Each one that opens after the third puts the lowest on the card, for as long as there is a way to keep it.
#[test]
fn nothing_closes_what_would_be_lost() {
    for has_card in [true, false] {
        let mut device = things(0);
        device.platform.has_card(has_card);
        device.does("Draft");
        let deep = if has_card { 5 } else { 3 };
        for number in 1..=deep {
            (0..number).for_each(|_| device.press(Key::Up));
            device.press(Key::Ok);
        }
        assert_eq!(device.sees(), ("draft.full".to_owned(), deep.to_string()));
        for number in (1..deep).rev() {
            device.press(Key::Back);
            assert_eq!(device.sees(), ("draft".to_owned(), number.to_string()));
        }
        device.press(Key::Back);
        // The list had nothing to lose, so it went when that was the only room for the last one.
        assert_eq!(screen(&mut device), if has_card { "front.left" } else { "things" });
    }
}

/// A program that opens one after the other takes the place of its own, and never the way back of the person.
#[test]
fn a_program_does_not_shorten_the_way_back() {
    let mut device = things(0);
    device.platform.has_card(false);
    device.does("Draft");
    device.press(Key::Ok);
    device.press(Key::Ok);
    assert_eq!(device.shell.open("things", None), Err(ProblemCode::TooManyOpen));
    device.press(Key::Back);
    for _ in 0..4 {
        assert_eq!(device.shell.open("things", None), Ok(()));
        device.wait(3000);
    }
    device.press(Key::Back);
    assert_eq!(screen(&mut device), "draft");
}

/// The first Back only shows the lock, and the screen is there as it was.
#[test]
fn an_area_can_lock_the_device() {
    let mut device = things(0);
    device.does("Lock");
    assert!(device.shell.is_locked());
    device.hold(Key::Back);
    assert_eq!(screen(&mut device), "things.does");
}
