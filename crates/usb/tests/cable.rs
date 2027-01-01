// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{cell::RefCell, pin::Pin, pin::pin};

use embassy_futures::poll_once;
use embassy_time::{Duration, MockDriver};
use oxiflipper_usb::{By, GOODBYE, State, User, Users, Who};

/// Plays every role, and the computer sees each at once.
struct Player<'u> {
    log: &'u RefCell<Vec<&'static str>>,
    goes_on: Pin<Box<dyn Future<Output = ()> + 'u>>,
}

impl<'u> Player<'u> {
    fn new(users: &'u Users<&'static str>, log: &'u RefCell<Vec<&'static str>>) -> Self {
        let goes_on = Box::pin(async move {
            loop {
                let part = users.next().await;
                log.borrow_mut().push(part.role.unwrap_or("command line"));
                users.has_room(true);
                users.seen(true);
                users.recalled().await;
            }
        });
        Self { log, goes_on }
    }

    /// What the computer sees since the last time.
    fn plays(&mut self) -> Vec<&'static str> {
        assert!(poll_once(self.goes_on.as_mut()).is_pending());
        self.log.take()
    }
}

fn job(name: &str) -> Option<User> {
    Some(User::Job(Who::new(name)))
}

#[test]
fn the_command_line_makes_room_for_a_job_and_comes_back() {
    let (users, log) = (Users::new(), RefCell::default());
    let mut player = Player::new(&users, &log);
    assert!(player.plays().is_empty(), "no cable is in");
    users.plugged(true);
    users.plugged(true);
    assert_eq!(player.plays(), ["command line"]);

    let keyboard = users.claim("Keyboard", By::Person, "keyboard").unwrap();
    assert_eq!(keyboard.state(), State::Waits);
    assert_eq!(player.plays(), ["keyboard"]);
    assert_eq!((keyboard.state(), users.look().user), (State::Here, job("Keyboard")));
    let key = users.claim("Login key", By::Person, "security key").unwrap();
    assert_eq!((keyboard.state(), users.look().user), (State::Lost, job("Login key")));
    assert_eq!(player.plays(), ["security key"]);
    drop(keyboard);
    assert!(player.plays().is_empty(), "the one before has nothing to give back");
    drop(key);
    assert_eq!(player.plays(), ["command line"]);

    drop(users.claim("Disk", By::Person, "disk"));
    assert!(player.plays().is_empty(), "nobody noticed");

    // While the device is locked there is no command line, and a job still has the cable.
    assert!(poll_once(pin!(users.closed())).is_pending());
    users.close(true);
    assert!(player.plays().is_empty());
    assert!(!users.look().is_connected);
    let disk = users.claim("Disk", By::Person, "disk").unwrap();
    assert!(poll_once(pin!(users.closed())).is_ready());
    assert_eq!(player.plays(), ["disk"]);
    drop(disk);
    assert!(player.plays().is_empty());
    users.close(false);
    assert_eq!(player.plays(), ["command line"]);
}

#[test]
fn a_cable_that_comes_back_is_another_one() {
    let (users, log) = (Users::new(), RefCell::default());
    let mut player = Player::new(&users, &log);
    users.plugged(true);
    let first = users.look().plug;
    assert_eq!(player.plays(), ["command line"]);
    assert!(poll_once(users.doubted()).is_pending());

    // The computer sleeps, or the cable is out: only the charger knows.
    users.seen(false);
    assert!(poll_once(users.doubted()).is_ready());
    users.plugged(true);
    assert_eq!(users.look().plug, first);
    users.plugged(false);
    assert_eq!((player.plays().len(), users.look().plug, users.look().is_connected), (0, None, false));

    let keyboard = users.claim("Keyboard", By::Person, "keyboard").unwrap();
    assert!(poll_once(users.doubted()).is_ready(), "it may have come in just now");
    assert!(player.plays().is_empty());
    assert_eq!(keyboard.state(), State::NoCable);
    users.plugged(true);
    assert!(users.look().plug.is_some_and(|plug| Some(plug) != first));
    assert_eq!(player.plays(), ["keyboard"]);

    // Out and in again before the role heard of it.
    users.plugged(false);
    users.plugged(true);
    assert_eq!(player.plays(), ["keyboard"]);
}

#[test]
fn a_program_takes_the_cable_from_nobody() {
    let users = Users::new();
    users.plugged(true);
    let guest = users.guest();
    let unnamed = User::Program(Who::EMPTY);
    assert_eq!(users.claim("Keyboard", By::Program, ()).err(), Some(unnamed));
    guest.is_called("oxi on laptop");
    let named = User::Program(Who::new("oxi on laptop"));
    assert_eq!(users.claim("Keyboard", By::Program, ()).err(), Some(named));
    let disk = users.claim("Disk", By::Person, ()).unwrap();
    drop(guest);
    assert_eq!(users.claim("Keyboard", By::Program, ()).err(), job("Disk"));
    disk.stays(Duration::from_secs(5));
    assert_eq!(users.look().user, None);
    let keyboard = users.claim("Keyboard", By::Program, ()).unwrap();
    assert_eq!((disk.state(), keyboard.state()), (State::Lost, State::Waits));
    assert!(!disk.goes_on());
    assert_eq!(users.look().user, job("Keyboard"));
}

#[test]
fn a_program_hears_that_it_has_to_go_before_it_is_cut() {
    let (users, clock) = (Users::new(), MockDriver::get());
    users.plugged(true);
    let std::task::Poll::Ready(_part) = poll_once(users.next()) else { panic!("the command line is next") };
    for is_quick in [true, false] {
        let guest = users.guest();
        let (mut hears, mut dismissed) = (Box::pin(guest.recalled()), Box::pin(users.dismissed()));
        assert!(poll_once(hears.as_mut()).is_pending() && poll_once(dismissed.as_mut()).is_pending());
        let _keyboard = users.claim("Keyboard", By::Person, ()).unwrap();
        assert!(poll_once(hears).is_ready());
        assert!(poll_once(dismissed.as_mut()).is_pending(), "it still has a word to say");
        if is_quick {
            drop(guest);
        } else {
            clock.advance(GOODBYE);
        }
        assert!(poll_once(dismissed.as_mut()).is_ready());
    }
}

#[test]
fn a_role_stays_for_who_comes_back_soon_and_ends_by_itself() {
    let (users, log) = (Users::new(), RefCell::default());
    let mut player = Player::new(&users, &log);
    users.plugged(true);
    let clock = MockDriver::get();
    let remote = users.claim("Remote", By::Person, "keyboard").unwrap();
    assert_eq!(player.plays(), ["keyboard"]);
    remote.stays(Duration::from_secs(5));
    assert!(player.plays().is_empty());
    clock.advance(Duration::from_secs(4));
    assert!(player.plays().is_empty());
    assert!(remote.goes_on());
    assert!(player.plays().is_empty());
    clock.advance(Duration::from_secs(4));
    assert!(player.plays().is_empty(), "the same computer sees the same keyboard");
    remote.stays(Duration::from_secs(1));
    assert!(player.plays().is_empty());
    clock.advance(Duration::from_secs(2));
    assert_eq!(player.plays(), ["command line"]);
    assert!(!remote.goes_on());
    drop(player);

    let disk = users.claim("Disk", By::Person, "disk").unwrap();
    let part = poll_once(users.next());
    let std::task::Poll::Ready(part) = part else { panic!("the disk is next") };
    users.has_room(false);
    assert_eq!(disk.state(), State::NoRoom);
    users.has_room(true);
    part.is_over();
    assert_eq!((disk.state(), users.look().user), (State::Over, None));
    assert_eq!(Player::new(&users, &log).plays(), ["command line"]);
}
