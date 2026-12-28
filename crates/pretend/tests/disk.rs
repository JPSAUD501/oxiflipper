// SPDX-License-Identifier: GPL-3.0-only

//! The job that lends a file to the computer.

use std::cell::RefCell;

use oxiflipper_ports::disk::{End, Image, Passed, State, User, lend};
use oxiflipper_ports::{Folder, Permit, Stop};
use oxiflipper_pretend::{Device, Tasks};

struct Asked;

impl Permit for Asked {}

const FOLDER: Folder = Folder::new("apps_data/mass_storage");

/// Lends a file while something happens to it, and gives what the job told and how it ended.
fn lend_while(
    device: &Device,
    takes_over: bool,
    happens: impl FnOnce(&mut Tasks<'_>, &Stop),
) -> (Vec<State>, Result<End, User>) {
    let (told, end, stop) = (RefCell::new(Vec::new()), RefCell::new(None), Stop::new());
    {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let path = FOLDER.path("a.img").expect("a name");
            let image = Image { path, is_read_only: true, identity: None };
            let mut disk = device.disk.clone();
            let mut tell = async |state| told.borrow_mut().push(state);
            let lent = lend(&mut disk, &Asked, &image, takes_over, &stop, &device.clock, &mut tell).await;
            *end.borrow_mut() = Some(lent);
        });
        tasks.settle();
        happens(&mut tasks, &stop);
        tasks.settle();
    }
    (told.into_inner(), end.into_inner().expect("it ended"))
}

#[test]
fn a_disk_waits_for_the_cable_and_tells_no_more_often_than_one_can_read() {
    let device = Device::new();
    device.disk.set_cable(false);
    let passed = |written| Passed { read: 0, written };
    let (told, end) = lend_while(&device, false, |tasks, _| {
        tasks.run_for(&device.clock, 1000);
        device.disk.set_cable(true);
        for written in 1..=100 {
            tasks.run_for(&device.clock, 5);
            device.disk.set_passed(passed(written));
        }
        assert_eq!(device.disk.lent(), Some(("apps_data/mass_storage/a.img".to_owned(), true)));
        device.disk.end(End::Ejected);
        tasks.run_for(&device.clock, 250);
    });
    assert_eq!(end, Ok(End::Ejected));
    assert_eq!(device.disk.lent(), None);
    assert_eq!(told[..2], [State::NoCable, State::Out(passed(0))]);
    assert_eq!(told.last(), Some(&State::Over(End::Ejected)));
    assert!(told.len() <= 5, "{told:?}");
}

#[test]
fn after_back_the_job_ends_only_when_the_file_is_back() {
    let device = Device::new();
    let mut was_over = true;
    let (_, end) = lend_while(&device, false, |tasks, stop| {
        device.disk.set_writing(true);
        stop.stop();
        tasks.run_for(&device.clock, 500);
        was_over = tasks.is_over(0);
        device.disk.set_writing(false);
    });
    assert!(!was_over, "the computer was still writing");
    assert_eq!(end, Ok(End::Stopped));
}

#[test]
fn whoever_uses_the_cable_keeps_it_until_the_person_says_so() {
    let device = Device::new();
    device.disk.set_user(Some("oxi on laptop"));
    assert_eq!(lend_while(&device, false, |_, _| {}), (Vec::new(), Err(User::of("oxi on laptop"))));
    let (_, end) = lend_while(&device, true, |_, stop| stop.stop());
    assert_eq!(end, Ok(End::Stopped));
}
