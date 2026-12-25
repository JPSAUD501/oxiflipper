// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{cell::RefCell, future::pending, pin::pin};

use embassy_futures::{poll_once, select::select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use oxiflipper_turns::Rest;
use oxiflipper_usb::Cable;

/// What the computer sees.
#[derive(Default)]
struct Port<'l>(Option<&'static str>, Option<&'l RefCell<Vec<&'static str>>>);

impl Port<'_> {
    fn be(&mut self, role: &'static str) {
        assert_eq!(self.0.replace(role), None, "{role} came before the last one went away");
        self.1.inspect(|log| log.borrow_mut().push(role));
    }
}

impl Rest for Port<'_> {
    fn rest(&mut self) {
        self.0 = None;
    }
}

#[test]
fn the_command_line_makes_room_for_a_job_and_comes_back() {
    let log = RefCell::default();
    let cable = Cable::<NoopRawMutex, _>::new(Port(None, Some(&log)));
    let mut usual = pin!(async {
        loop {
            let mut port = cable.idle().await;
            port.be("command line");
            select(pending::<()>(), cable.recalled()).await;
        }
    });
    let job = async |role| {
        let mut port = cable.borrow().await;
        port.be(role);
        pending::<()>().await;
    };
    let mut goes_on = || assert!(poll_once(usual.as_mut()).is_pending());
    goes_on();

    // Two jobs, one after the other, with nothing between them.
    let mut keyboard = Box::pin(job("keyboard"));
    let mut key = Box::pin(job("security key"));
    assert!(poll_once(keyboard.as_mut()).is_pending());
    assert!(poll_once(key.as_mut()).is_pending());
    goes_on();
    assert!(poll_once(keyboard.as_mut()).is_pending());
    drop(keyboard);
    goes_on();
    assert!(poll_once(key.as_mut()).is_pending());
    drop(key);
    goes_on();
    assert_eq!(log.take(), ["command line", "keyboard", "security key", "command line"]);

    // One that gives up before anybody noticed.
    let mut hasty = Box::pin(job("disk"));
    assert!(poll_once(hasty.as_mut()).is_pending());
    drop(hasty);
    goes_on();
    assert!(log.borrow().is_empty(), "the command line never had to leave");

    // While the device is locked there is no command line, and a job still has its turn.
    let mut closed = pin!(cable.closed());
    assert!(poll_once(closed.as_mut()).is_pending());
    cable.close(true);
    assert!(poll_once(closed.as_mut()).is_ready());
    goes_on();
    let mut disk = Box::pin(job("disk"));
    assert!(poll_once(disk.as_mut()).is_pending());
    drop(disk);
    goes_on();
    assert_eq!(log.take(), ["disk"]);
    cable.close(false);
    goes_on();
    assert_eq!(log.take(), ["command line"]);
}
