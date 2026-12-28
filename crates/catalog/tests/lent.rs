// SPDX-License-Identifier: GPL-3.0-only

//! The display while a program has it: whose it is, what comes over it, and how the person gets it back.

use oxiflipper_area_home as home;
use oxiflipper_catalog::System;
use oxiflipper_design::{HOLD, Key, Turn};
use oxiflipper_protocol::{
    gui::{InputKey, InputType},
    oxi::{ActorWay, ProblemCode},
};
use oxiflipper_ui::{Arrival, LENT_PICTURE, Language};

use crate::device;

use device::Device;

const DARK: [u8; LENT_PICTURE] = [0xFF; LENT_PICTURE];

/// The person is in a list, on its second row, and a program has the display since then.
fn lent() -> (Device, String) {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    device.press_for(Key::Ok, 50, &mut |_| {});
    device.press_for(Key::Down, 50, &mut |_| {});
    let was_on = device.screen();
    assert_eq!(device.shell.lends("remote play", ActorWay::Bluetooth), Ok(()));
    (device, was_on)
}

fn wait(device: &mut Device, milliseconds: u32) {
    device.wait_and(milliseconds, &mut |_| {});
}

fn press(device: &mut Device, key: Key) {
    device.press_for(key, 50, &mut |_| {});
}

fn given(device: &mut Device) -> Vec<(InputKey, InputType)> {
    let mut all = Vec::new();
    device.shell.give_keys(|key, r#type| {
        all.push((key, r#type));
        true
    });
    all
}

#[test]
fn the_person_reads_who_it_is_before_the_first_picture() {
    let (mut device, _) = lent();
    device.shell.draws(&DARK);
    press(&mut device, Key::Ok);
    wait(&mut device, 900);
    assert_eq!((device.screen().as_str(), given(&mut device)), ("lent", vec![]));
    wait(&mut device, 300);
    assert_eq!(device.screen(), "lent.picture");
    // It is dark up to the edge, which is never the program's.
    let frame = device.shell.draw();
    assert!((1..127).all(|x| frame.is_dark(x, 1)) && (0..128).any(|x| !frame.is_dark(x, 0)));
}

#[test]
fn a_program_hears_keys_as_programs_of_a_flipper_do() {
    use InputType::{Long, Press, Release, Repeat, Short};
    let (mut device, _) = lent();
    wait(&mut device, 1_600);
    press(&mut device, Key::Left);
    assert_eq!(given(&mut device), [Press, Short, Release].map(|r#type| (InputKey::Left, r#type)));
    device.press_for(Key::Ok, 500, &mut |_| {});
    assert_eq!(given(&mut device), [Press, Long, Repeat, Release].map(|r#type| (InputKey::Ok, r#type)));

    // Its link has no room for a while, and no key stays down for that.
    device.shell.down(Key::Up, device.now);
    wait(&mut device, 5_000);
    press(&mut device, Key::Down);
    device.shell.up(Key::Up, device.now);
    let given = given(&mut device);
    assert_eq!((given[0], given.last()), ((InputKey::Up, Press), Some(&(InputKey::Up, Release))));
}

#[test]
fn back_takes_it_back_while_a_picture_comes() {
    let (mut device, was_on) = lent();
    wait(&mut device, 2_000);
    device.shell.draws(&DARK);
    device.shell.down(Key::Back, device.now);
    assert_eq!(device.screen(), was_on);
    device.shell.draws(&DARK);
    assert_eq!(device.shell.lends("remote play", ActorWay::Bluetooth), Err(ProblemCode::StoppedByPerson));
    // The link hears of it a little later, and that changes nothing.
    device.shell.lent_is_over();
    device.shell.up(Key::Back, device.now);
    wait(&mut device, 100);
    assert_eq!((device.screen(), given(&mut device)), (was_on, vec![]));
}

#[test]
fn back_that_is_held_opens_the_shortcuts_too() {
    let (mut device, _) = lent();
    device.press_for(Key::Back, HOLD + 100, &mut |_| {});
    assert_eq!(device.screen(), "quick");
}

#[test]
fn a_link_that_ends_leaves_the_person_where_they_were() {
    let (mut device, was_on) = lent();
    wait(&mut device, 2_000);
    device.shell.lent_is_over();
    assert_eq!(device.screen(), was_on);

    // Also behind the lock.
    assert_eq!(device.shell.lends("", ActorWay::Usb), Ok(()));
    device.shell.lock();
    device.shell.lent_is_over();
    assert!(device.shell.is_locked() && !device.shell.is_over_lent());
    device.press_for(Key::Back, 1_200, &mut |_| {});
    assert_eq!((device.shell.is_locked(), device.screen()), (false, was_on));
}

#[test]
fn the_lock_comes_before_it_and_lets_go_of_its_keys() {
    let (mut device, _) = lent();
    wait(&mut device, 2_000);
    device.shell.down(Key::Ok, device.now);
    device.shell.lock();
    wait(&mut device, 10);
    assert_eq!(given(&mut device), [InputType::Press, InputType::Release].map(|r#type| (InputKey::Ok, r#type)));
    device.shell.up(Key::Ok, device.now);
    assert!(device.shell.is_over_lent());
    press(&mut device, Key::Up);
    assert_eq!(given(&mut device), []);
}

#[test]
fn an_alarm_and_an_empty_battery_come_before_it_and_the_rest_waits() {
    let (mut device, was_on) = lent();
    wait(&mut device, 2_000);
    device.shell.come(Arrival::new(&home::BATTERY_LOW).with(9)).expect("room");
    wait(&mut device, 100);
    assert_eq!(device.screen(), "lent");
    device.shell.come(Arrival::new(&home::BATTERY_EMPTY).with(90)).expect("room");
    wait(&mut device, 1_000);
    assert_eq!(device.screen(), "home.notice.battery.empty");
    device.shell.come(Arrival::new(&home::ALARM)).expect("room");
    wait(&mut device, 1_000);
    assert_eq!(device.screen(), "home.alarm");

    // Back is for each of them, and takes the display from nobody.
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "home.notice.battery.empty");
    assert!(device.shell.is_over_lent());
    device.press_for(Key::Back, HOLD + 100, &mut |_| {});
    assert_eq!((device.screen().as_str(), device.shell.is_over_lent()), ("lent", false));
    press(&mut device, Key::Back);
    wait(&mut device, 3_000);
    assert_eq!(device.screen(), "home.notice.battery.low");
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), was_on);
}
