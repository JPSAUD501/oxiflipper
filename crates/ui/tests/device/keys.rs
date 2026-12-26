// SPDX-License-Identifier: GPL-3.0-only

//! Keys that do two things, and arrows that act for as long as they are down.

use oxiflipper_design::Key;
use oxiflipper_protocol::oxi::ScreenContent;

use super::stand_in::{Device, Work};

/// A press only opens. What a held OK does is tried with its permit in `guests`.
#[test]
fn a_press_opens_what_a_held_ok_sends() {
    for is_program in [false, true] {
        let mut device = Device::new();
        device.press(Key::Up);
        assert_eq!(device.row(), Some(3));
        if is_program {
            let node = device.shell.look(0).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
                let row = rows.rows.iter().find(|row| row.is_selected).expect("one is");
                assert!(screen.held.is_some_and(|held| held.sends) && row.ok.is_some_and(|ok| !ok.sends));
                row.node
            });
            device.shell.choose(0, node).expect("a program does the first of the two");
        } else {
            device.press(Key::Ok);
        }
        assert!(!device.shell.may_send());
        assert_eq!(device.sees(), ("things".to_owned(), "/ext/subghz/Gate.sub".to_owned()));
    }
}

#[test]
fn a_held_arrow_is_another_shortcut() {
    let mut device = Device::new();
    device.shell.open("dolphin", None).expect("it is there");
    device.wait(3000);
    device.press(Key::Right);
    assert_eq!(device.sees().1, "Pressed");
    device.hold(Key::Up);
    assert_eq!(device.sees().1, "Held");
    device.shell.press_key(0, Key::Right, false).expect("it is a shortcut");
    assert_eq!(device.sees().1, "Pressed");
    device.shell.press_key(0, Key::Right, true).expect("and another one");
    assert_eq!(device.sees().1, "Held");
    device.wait(3000);
    device.hold(Key::Left);
    assert!(device.shell.is_locked());
}

/// Each way to go is a job of its own, which begins with the key that asked for it.
#[test]
fn a_pointer_goes_for_as_long_as_an_arrow_is_down() {
    let mut device = Device::new();
    device.shell.open("pointer", None).expect("it is there");
    device.wait(3000);
    let mut jobs = 0;
    let mut goes = |device: &mut Device| {
        jobs += 1;
        device.shell.order(|_| Some(jobs)).map(|order| match order.work {
            Work::Pointer(goes) => (goes.right, goes.down),
            _ => panic!("it is another work"),
        })
    };
    device.down(Key::Up);
    assert_eq!(goes(&mut device), Some((0, -1)));
    device.down(Key::Left);
    assert_eq!(goes(&mut device), Some((-1, -1)));
    device.up(Key::Up);
    assert_eq!(goes(&mut device), Some((-1, 0)));
    assert!(device.shell.may_send());
    device.up(Key::Left);
    assert!(!device.shell.may_send() && goes(&mut device).is_none());

    // Back stops it as it goes down.
    device.down(Key::Up);
    device.down(Key::Back);
    assert!(!device.shell.may_send());
}
