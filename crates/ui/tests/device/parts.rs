// SPDX-License-Identifier: GPL-3.0-only

//! Code that is not always there: it makes room for other code, and comes from the card in its own time.

use oxiflipper_design::Key;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};

use super::stand_in::{Device, Work, tape::Play};

fn sees(device: &mut Device) -> (String, String) {
    device.sees()
}

fn is_on(device: &mut Device, screen: &str, title: &str) {
    assert_eq!(sees(device), (screen.to_owned(), title.to_owned()));
}

/// What is waited for is there now, or never comes.
fn comes(device: &mut Device, how: Result<(), ProblemCode>) {
    let part = device.shell.loading().expect("something waits").part;
    if how.is_ok() {
        device.platform.comes(part);
    }
    device.shell.arrived(how);
    device.wait(100);
}

/// The tape with two on it, on a device that has all of the code.
fn recorded() -> Device {
    let mut device = Device::new();
    device.shell.open("tape", None).expect("it is there");
    device.wait(3000);
    device.press(Key::Up);
    device.press(Key::Up);
    is_on(&mut device, "tape", "2");
    device
}

/// There is only room for the code of one part, and each has what the other one left.
#[test]
fn two_parts_of_an_area_share_what_it_knows() {
    let mut device = recorded();
    device.platform.most_codes(1);
    device.press(Key::Ok);
    is_on(&mut device, "tape.plays", "2");
    let order = device.order(1).expect("it plays");
    assert!(oxiflipper_ui::Work::effect(&order.work) == Effect::Sends && order.permit.is_some());
    assert!(order.work == Work::Tape(Play { length: 2 }));
    device.press(Key::Back);
    is_on(&mut device, "tape", "2");
}

/// The code under another area goes when it is in the way, and is there again on the way back.
#[test]
fn code_that_nobody_sees_makes_room() {
    let mut device = Device::new();
    device.platform.most_codes(1);
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.does("Draft");
    is_on(&mut device, "draft", "0");
    device.press(Key::Back);
    is_on(&mut device, "things.does", "left");
}

#[test]
fn a_screen_opens_when_its_code_is_there() {
    let mut device = Device::new();
    device.platform.is_slow();
    device.press(Key::Ok);
    assert!(device.shell.loading().is_some_and(|loading| loading.failed.is_none()));
    is_on(&mut device, "front.left", "Front");
    device.press(Key::Down);
    comes(&mut device, Ok(()));
    is_on(&mut device, "things", "/ext/nfc");
    device.press(Key::Back);
    assert_eq!(device.row(), Some(0), "no key did anything under it");
}

#[test]
fn back_stops_what_is_on_its_way() {
    let mut device = Device::new();
    device.platform.is_slow();
    device.press(Key::Ok);
    device.press(Key::Back);
    assert!(device.shell.loading().is_none());
    device.shell.arrived(Ok(()));
    is_on(&mut device, "front.left", "Front");
}

/// Whoever wanted it hears why, as of anything else that does not open.
#[test]
fn what_does_not_come_is_said_where_it_was_asked_for() {
    let mut device = Device::new();
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.platform.is_slow();
    device.does("Delete");
    comes(&mut device, Err(ProblemCode::NoCard));
    is_on(&mut device, "things.does", "not here");
}

/// The key that asked for it allows it, but not to send at some later time that nobody waits for.
#[test]
fn a_key_that_sends_counts_for_a_second() {
    for (waits, is_sent) in [(300, true), (1500, false)] {
        let mut device = recorded();
        device.platform.is_slow();
        device.press(Key::Ok);
        assert!(device.order(1).is_none() && !device.shell.may_send());
        device.wait(waits);
        comes(&mut device, Ok(()));
        assert_eq!(device.order(2).is_some(), is_sent, "after {waits}");
    }
}

/// A part that is needed again on the way back may be gone too. What came of the errand waits for it.
#[test]
fn an_answer_waits_for_whoever_asked() {
    let mut device = Device::new();
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.platform.most_codes(1);
    device.does("Delete");
    device.press(Key::Down);
    device.press(Key::Ok);
    device.platform.is_slow();
    device.wait(1500);
    assert!(device.shell.loading().is_some());
    comes(&mut device, Ok(()));
    is_on(&mut device, "things.does", "trash 7");
}

#[test]
fn a_program_asks_again_once_it_is_there() {
    let mut device = Device::new();
    device.platform.is_slow();
    assert_eq!(device.shell.open("tape", None), Err(ProblemCode::Busy));
    comes(&mut device, Ok(()));
    is_on(&mut device, "front.left", "Front");
    assert_eq!(device.shell.open("tape", None), Ok(()));
    is_on(&mut device, "tape", "0");
}
