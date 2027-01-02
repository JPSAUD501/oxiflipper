// SPDX-License-Identifier: GPL-3.0-only

//! Code that is not always there: it makes room for other code, and comes from the card in its own time.

use oxiflipper_design::{Frame, Key};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::Waited;

use super::stand_in::{Device, Work, tape::Play};

fn is_on(device: &mut Device, screen: &str, title: &str) {
    assert_eq!(device.sees(), (screen.to_owned(), title.to_owned()));
}

/// Whether there is something to do within this time. Whoever does it asks this often.
fn begins_within(device: &mut Device, milliseconds: u32) -> bool {
    (0..milliseconds / 10).any(|_| {
        device.wait(10);
        device.order(1).is_some()
    })
}

/// A press that waits for nothing.
fn tap(device: &mut Device, key: Key) {
    device.down(key);
    device.wait(50);
    device.up(key);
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

/// The first screen, on what a held OK sends.
fn favorite(takes: u32) -> Device {
    let mut device = Device::new();
    (0..3).for_each(|_| device.press(Key::Down));
    device.memory.takes(takes);
    device
}

/// There is only room for the code of one part, and each has what the other one left.
#[test]
fn two_parts_of_an_area_share_what_it_knows() {
    let mut device = recorded();
    device.memory.most_codes(1);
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
    device.memory.most_codes(1);
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.does("Draft");
    is_on(&mut device, "draft", "0");
    device.press(Key::Back);
    is_on(&mut device, "things.does", "left");
}

/// Most parts are there before a picture would do more than flash.
#[test]
fn only_a_slow_part_has_a_picture() {
    let mut device = Device::new();
    device.memory.takes(600);
    let before = device.shell.draw();
    tap(&mut device, Key::Ok);
    device.wait(50);
    assert!(!device.shell.show_on(&mut Frame::new()), "what was there stays for a moment");
    device.wait(100);
    is_on(&mut device, "opening", "Area");
    assert!(device.shell.draw() != before);
    device.press(Key::Down);
    is_on(&mut device, "things", "/ext/nfc");
    device.press(Key::Back);
    assert_eq!(device.row(), Some(0), "no key did anything under it");
}

#[test]
fn back_stops_what_is_on_its_way() {
    let mut device = Device::new();
    device.memory.takes(500);
    tap(&mut device, Key::Ok);
    device.wait(200);
    device.down(Key::Back);
    is_on(&mut device, "front.left", "Front");
    device.up(Key::Back);
    device.wait(1000);
    is_on(&mut device, "front.left", "Front");
}

/// The code that knows the scene before is gone by then, so it comes back first. No key does anything before that.
#[test]
fn back_brings_the_part_before_the_one_that_is_on_its_way() {
    let mut device = recorded();
    device.memory.most_codes(1);
    device.memory.takes(500);
    tap(&mut device, Key::Ok);
    device.wait(200);
    tap(&mut device, Key::Back);
    tap(&mut device, Key::Up);
    device.wait(1000);
    is_on(&mut device, "tape", "2");
    assert!(device.order(1).is_none());
}

/// It says why, and what opened it is under that.
#[test]
fn what_does_not_come_is_tried_again() {
    let mut device = Device::new();
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.memory.takes(300);
    device.memory.breaks(Some(ProblemCode::Failed));
    device.does("Delete");
    is_on(&mut device, "opening.failed", "Area");
    device.memory.breaks(None);
    device.press(Key::Ok);
    is_on(&mut device, "keeper.ask", "Do it?");
    device.press(Key::Back);

    device.memory.forget();
    device.memory.breaks(Some(ProblemCode::NotFound));
    device.press(Key::Ok);
    is_on(&mut device, "opening.missing", "Area");
    device.press(Key::Back);
    is_on(&mut device, "things.does", "left");
}

/// The card is pulled out halfway, so the way back needs code as well, and what was recorded is nowhere else.
#[test]
fn back_leaves_nothing_behind_that_is_not_saved() {
    let mut device = recorded();
    device.memory.most_codes(1);
    device.memory.takes(300);
    tap(&mut device, Key::Ok);
    device.memory.has_card(false);
    device.wait(1000);
    [Key::Back, Key::Back, Key::Back].into_iter().for_each(|key| {
        is_on(&mut device, "opening.no-card", "Area");
        device.press(key);
    });
    device.memory.has_card(true);
    device.press(Key::Ok);
    device.wait(1000);
    is_on(&mut device, "tape", "2");
}

/// What a tap allowed still counts for a second after it, and not at some later time that nobody waits for.
#[test]
fn a_tap_that_sends_counts_for_a_second() {
    for (takes, is_sent) in [(700, true), (1500, false)] {
        let mut device = recorded();
        device.memory.takes(takes);
        tap(&mut device, Key::Ok);
        assert!(!device.shell.may_send());
        assert_eq!(begins_within(&mut device, 2000), is_sent, "after {takes}");
        is_on(&mut device, if is_sent { "tape.plays" } else { "tape" }, "2");
    }
}

/// However slow the card is, the finger is still there and wants it. It ends with the finger.
#[test]
fn a_held_key_sends_as_soon_as_it_can() {
    let mut device = favorite(2500);
    device.down(Key::Ok);
    device.wait(1000);
    is_on(&mut device, "opening", "Area");
    assert!(begins_within(&mut device, 3000) && device.shell.may_send() && device.shell.wants(1));
    device.up(Key::Ok);
    assert!(!device.shell.wants(1));
    is_on(&mut device, "front.left", "Front");
}

/// The command goes out whole, once, when the part is there within a second of the press.
#[test]
fn a_held_key_that_is_let_go_sends_once() {
    for (takes, is_sent) in [(300, true), (900, false)] {
        let mut device = favorite(takes);
        device.down(Key::Ok);
        device.wait(600);
        device.up(Key::Ok);
        assert_eq!(begins_within(&mut device, 2000), is_sent, "after {takes}");
        device.wait(100);
        assert!(!device.shell.may_send() && !device.shell.wants(1) && device.order(2).is_none());
        assert_eq!(device.sees().0, if is_sent { "front.left" } else { "gate" });
    }
}

/// The lock takes the permission away, and the screen is there for another key.
#[test]
fn nothing_goes_out_behind_the_lock() {
    let mut device = recorded();
    device.memory.takes(700);
    tap(&mut device, Key::Ok);
    device.shell.lock();
    assert!(!begins_within(&mut device, 1000));
    device.hold(Key::Back);
    is_on(&mut device, "tape", "2");
    assert!(device.order(1).is_none() && !device.shell.may_send());
}

/// A part that is needed again on the way back may be gone too. What came of the errand waits for it.
#[test]
fn an_answer_waits_for_whoever_asked() {
    let mut device = Device::new();
    device.press(Key::Ok);
    device.press(Key::Ok);
    device.memory.most_codes(1);
    device.does("Delete");
    device.press(Key::Down);
    device.press(Key::Ok);
    device.memory.takes(1500);
    device.wait(1500);
    is_on(&mut device, "opening", "Area");
    device.wait(1000);
    is_on(&mut device, "things.does", "trash 7");
}

/// Nobody keeps a request, so whoever has it asks for the same once more when the code is there.
#[test]
fn a_program_asks_again_once_it_is_there() {
    let mut device = Device::new();
    device.memory.takes(300);
    assert_eq!(device.shell.open("tape", None), Err(ProblemCode::Busy));
    assert_eq!(device.shell.waited(), Some(Waited::Still));
    device.wait(400);
    assert_eq!(device.shell.waited(), Some(Waited::There));
    assert_eq!(device.shell.open("tape", None), Ok(()));
    assert_eq!(device.shell.waited(), None);
    is_on(&mut device, "tape", "0");
}

#[test]
fn a_program_hears_why_it_waited_for_nothing() {
    type Ends = fn(&mut Device);
    let ends: [(Ends, ProblemCode); 4] = [
        (|device| device.memory.breaks(Some(ProblemCode::Damaged)), ProblemCode::Damaged),
        (|device| tap(device, Key::Back), ProblemCode::StoppedByPerson),
        (|device| tap(device, Key::Down), ProblemCode::Busy),
        (|device| device.shell.lock(), ProblemCode::Locked),
    ];
    for (ends, why) in ends {
        let mut device = Device::new();
        device.memory.takes(500);
        assert_eq!(device.shell.open("tape", None), Err(ProblemCode::Busy));
        ends(&mut device);
        device.wait(500);
        assert_eq!(device.shell.waited(), Some(Waited::Not(why)));
        assert_eq!(device.shell.waited(), None);
        assert!(device.shell.loading().is_none(), "{why:?}");
    }
}
