// SPDX-License-Identifier: GPL-3.0-only

//! What goes on beside a screen, what changes while it goes on, and a card that is not as the work needs it.

use oxiflipper_design::{Cue, Key, Signal};
use oxiflipper_protocol::oxi::{Effect, JobFound, ProblemCode, Request, SignalSend, TagRead, TagReadResult};
use oxiflipper_ui::{BadCard, Beside, By, Ending, Order, SdCard, Ticket, Told};

use super::stand_in::{
    Device, Found, Work,
    radio::{ROWS, Work as Does},
};

const LOOK: Request<'_> = Request::TagRead(TagRead {
    technology: oxiflipper_protocol::oxi::TagReadTechnology::Nfc,
    way: oxiflipper_protocol::oxi::TagReadWay::AnyWay,
});
const READY: SdCard = SdCard::Ready { serial: 1, has_trash: false };

/// The device, with whoever does the work. Numbers go up.
struct Desk {
    device: Device,
    jobs: u32,
}

impl Desk {
    fn new() -> Self {
        let mut device = Device::new();
        device.shell.sd_card(READY);
        device.press(Key::Down);
        let mut desk = Self { device, jobs: 100 };
        desk.device.shell.settings.lock.after = oxiflipper_ui::settings::LockAfter::Never;
        desk
    }

    /// The person goes there, and does what is on this row.
    fn radio(row: &str) -> Self {
        let mut desk = Self::new();
        [Key::Right, Key::Up, Key::Ok].into_iter().for_each(|key| desk.device.press(key));
        desk.row(row);
        desk
    }

    fn row(&mut self, row: &str) {
        let row = ROWS.iter().position(|other| *other == row).expect("it is one of them");
        for _ in self.device.row().expect("it is the list")..row {
            self.device.press(Key::Down);
        }
        self.device.press(Key::Ok);
    }

    fn screen(&mut self) -> String {
        self.device.sees().0
    }

    /// All that begins now, in front and beside.
    fn begins(&mut self) -> Vec<(u32, Does)> {
        let mut begun = Vec::new();
        while let Some(order) = self.next().and_then(|order| self.device.shell.whole(order).ok()) {
            assert_eq!(order.permit.is_some(), oxiflipper_ui::Work::effect(&order.work) > Effect::Listens);
            let Work::Radio(work) = order.work else { panic!("it is of another area") };
            begun.push((order.number, work));
        }
        begun
    }

    fn next(&mut self) -> Option<Order<Ticket>> {
        let number = self.jobs + 1;
        let order = self.device.shell.order(|_| Some(number));
        let order = order.or_else(|| self.device.shell.order_beside(|_, _| Some(number)))?;
        self.jobs = number;
        Some(order)
    }

    /// Whoever does it ends all of these that nobody wants.
    fn ends(&mut self, jobs: &[(u32, Does)]) -> Vec<Does> {
        let mut ended = Vec::new();
        for (number, work) in jobs {
            if !self.device.shell.wants(*number) {
                self.device.shell.tell(*number, Told::Over(Ending::Stopped));
                ended.push(work.clone());
            }
        }
        ended
    }

    fn tell(&mut self, number: u32, told: Told<u32>) {
        let told = told.of(|count| Some(Found::Radio(count))).expect("it is one of its own");
        self.device.shell.tell(number, told);
        self.device.wait(1000);
    }
}

#[test]
fn a_radio_listens_on_under_its_options_and_pauses_behind_the_panel() {
    let mut desk = Desk::radio("Options");
    let jobs = desk.begins();
    assert_eq!(jobs.iter().map(|(_, work)| work.clone()).collect::<Vec<_>>(), [Does::Listen, Does::Gps]);
    let (listens, _) = jobs[0].clone();
    desk.tell(listens, Told::Found(3));
    assert_eq!(desk.device.sees(), ("radio.options".to_owned(), "3".to_owned()));
    desk.device.press(Key::Back);
    assert!(desk.device.shell.wants(listens), "the options were only over it");

    desk.device.hold(Key::Back);
    assert_eq!(desk.ends(&jobs), [Does::Listen, Does::Gps]);
    assert!(desk.begins().is_empty() && !desk.device.shell.goes_on(Beside::Listening));
    desk.device.press(Key::Back);
    let jobs = desk.begins();
    assert_eq!(jobs.len(), 2, "both go on after it");

    // What the screen itself wants takes the place of one of them, and the other one goes on.
    desk.row("Sweep");
    assert_eq!(desk.ends(&jobs), [Does::Listen]);
    let swept = desk.begins();
    assert!(matches!(swept[..], [(_, Does::Sweep { speed: 1 })]));
    // It gives way when both need the same, and begins again as soon as it can.
    desk.device.shell.gave_way(jobs[1].0);
    assert!(matches!(desk.begins()[..], [(_, Does::Gps)]));
}

/// What it hears goes to the code of its area, and there is only room for that of the one over it.
#[test]
fn what_listens_pauses_without_its_code_and_goes_on_later() {
    let mut desk = Desk::radio("Options");
    let jobs = desk.begins();
    desk.device.memory.most_codes(1);
    desk.device.shell.open("things", None).expect("it is there");
    desk.device.wait(3000);
    assert_eq!(desk.screen(), "things");
    assert_eq!(desk.ends(&jobs), [Does::Listen, Does::Gps]);
    assert!(desk.begins().is_empty());
    desk.device.press(Key::Back);
    assert_eq!(desk.screen(), "radio.options");
    assert_eq!(desk.begins().len(), 2);
}

#[test]
fn a_switch_stays_on_until_the_person_turns_it_off() {
    let mut desk = Desk::radio("5 V");
    let jobs = desk.begins();
    let (power, _) = *jobs.iter().find(|(_, work)| *work == Does::Power).expect("the key turned it on");
    desk.device.press(Key::Back);
    assert_eq!(desk.screen(), "front.right");
    desk.device.shell.lock();
    assert!(desk.device.shell.wants(power));
    desk.device.hold(Key::Back);
    desk.device.hold(Key::Back);
    assert!(desk.device.shell.wants(power));
    // Its row is the one after the lock.
    desk.device.press(Key::Down);
    desk.device.press(Key::Ok);
    assert!(!desk.device.shell.wants(power) && !desk.device.shell.goes_on(Beside::FiveVolts));
    desk.device.shell.tell(power, Told::Over(Ending::Stopped));
    desk.device.press(Key::Ok);
    assert!(matches!(desk.begins()[..], [(_, Does::Power)]), "the same row is the way back");
}

/// Nobody is told that something is on when it is not.
#[test]
fn a_switch_that_fails_is_off() {
    let mut desk = Desk::radio("5 V");
    let jobs = desk.begins();
    let (power, _) = *jobs.iter().find(|(_, work)| *work == Does::Power).expect("the key turned it on");
    desk.tell(power, Told::Over(Ending::Failed(ProblemCode::Failed)));
    assert!(!desk.device.shell.goes_on(Beside::FiveVolts) && desk.begins().is_empty());
}

#[test]
fn only_what_finds_the_flipper_comes_back_after_a_restart() {
    let mut desk = Desk::new();
    Beside::ALL.into_iter().for_each(|beside| desk.device.shell.was_on(beside));
    assert!(matches!(desk.begins()[..], [(_, Does::Beacon { .. })]));
}

#[test]
fn what_a_program_turned_on_ends_with_back_and_with_the_lock() {
    for stops in [|device: &mut Device| device.press(Key::Back), |device: &mut Device| device.shell.lock()] {
        let mut desk = Desk::new();
        desk.device.shell.open("radio", None).expect("it is there");
        desk.device.wait(3000);
        let node = desk.device.shell.look(0).lend(|screen| match screen.content {
            oxiflipper_protocol::oxi::ScreenContent::Rows(rows) => rows.rows[0].node,
            _ => panic!("it is a list"),
        });
        desk.device.shell.choose(0, node).expect("the program turns it on");
        let jobs = desk.begins();
        assert!(jobs.iter().any(|(_, work)| *work == Does::Power));
        stops(&mut desk.device);
        assert_eq!(desk.ends(&jobs).len(), jobs.len());
        assert!(desk.begins().iter().all(|(_, work)| *work != Does::Power));
    }
}

#[test]
fn a_work_goes_on_with_another_value() {
    let mut desk = Desk::radio("Sweep");
    let jobs = desk.begins();
    let (sweep, _) = *jobs.iter().find(|(_, work)| matches!(work, Does::Sweep { .. })).expect("it began");
    assert!(desk.device.shell.change(sweep).is_none());
    desk.device.press(Key::Up);
    desk.device.press(Key::Up);
    let changed = desk.device.shell.change(sweep).expect("it is faster now");
    let changed = desk.device.shell.whole(changed).expect("its screen is on");
    assert!(changed.number == sweep && changed.work == Work::Radio(Does::Sweep { speed: 3 }));
    assert!(desk.device.shell.change(sweep).is_none() && desk.device.shell.wants(sweep));
    assert!(desk.begins().is_empty(), "nothing begins again");
}

#[test]
fn back_says_how_much_was_sent() {
    let mut desk = Desk::radio("Send");
    let jobs = desk.begins();
    let (send, _) = *jobs.iter().find(|(_, work)| *work == Does::Send).expect("it began");
    desk.tell(send, Told::Progress { done: 2, total: 9 });
    desk.device.press(Key::Back);
    // One more was on its way.
    desk.tell(send, Told::Progress { done: 3, total: 9 });
    desk.tell(send, Told::Over(Ending::Stopped));
    assert_eq!(desk.device.sees(), ("radio.sent".to_owned(), "3".to_owned()));
}

/// Something is saved, and this comes of it.
fn saves(code: ProblemCode) -> Desk {
    let mut desk = Desk::radio("Save");
    let jobs = desk.begins();
    let (save, _) = *jobs.iter().find(|(_, work)| *work == Does::Save).expect("it began");
    if code == ProblemCode::NoCard {
        desk.device.shell.sd_card(SdCard::Missing);
    }
    desk.tell(save, Told::Over(Ending::Failed(code)));
    desk
}

/// Nothing is written on a card because it came back: the person does it again.
#[test]
fn what_the_card_refuses_waits_for_the_person() {
    type Way = (ProblemCode, &'static str, fn(&mut Desk), &'static str);
    let ways: [Way; 5] = [
        (ProblemCode::CardLocked, "sdcard.locked", |desk| desk.device.press(Key::Ok), "radio.save"),
        (ProblemCode::CardLocked, "sdcard.locked", |desk| desk.device.press(Key::Back), "radio"),
        (ProblemCode::Full, "sdcard.full", |desk| desk.device.press(Key::Back), "radio"),
        (ProblemCode::NoCard, "sdcard.gone", |desk| desk.device.shell.sd_card(READY), "radio"),
        (ProblemCode::NoCard, "sdcard.gone", |desk| desk.device.press(Key::Back), "radio"),
    ];
    for (code, first, does, then) in ways {
        let mut desk = saves(code);
        assert_eq!(desk.screen(), first, "{code:?}");
        assert!(desk.begins().iter().all(|(_, work)| *work != Does::Save));
        does(&mut desk);
        assert_eq!(desk.screen(), then, "{code:?}");
        let saves_again = desk.begins().iter().any(|(_, work)| *work == Does::Save);
        assert_eq!(saves_again, then == "radio.save", "{code:?}");
    }
}

/// Sending ends with the lock, and so does what listens where no screen says that it goes on.
#[test]
fn what_was_left_listening_is_heard_behind_the_lock() {
    let mut desk = Desk::radio("Sweep");
    let jobs = desk.begins();
    let (sweep, _) = *jobs.iter().find(|(_, work)| matches!(work, Does::Sweep { .. })).expect("it began");
    desk.device.shell.lock();
    desk.device.wait(1000);
    assert!(desk.device.shell.is_locked() && desk.device.shell.wants(sweep));
    desk.device.shell.started();
    desk.tell(sweep, Told::Found(7));
    assert_eq!(desk.device.shell.started(), Some(Signal::Done.pattern()));

    desk.device.hold(Key::Back);
    assert!(!desk.device.shell.is_locked() && desk.device.shell.wants(sweep));
    assert_eq!(desk.screen(), "radio.sweep");
}

/// A program opens the same area over a trouble with the card, and has one there too.
#[test]
fn a_trouble_with_the_card_is_still_said_after_another_one() {
    let two = || {
        let mut desk = saves(ProblemCode::CardLocked);
        assert_eq!(desk.device.shell.open("radio", None), Ok(()));
        desk.device.wait(1500);
        desk.row("Save");
        let jobs = desk.begins();
        let (save, _) = *jobs.iter().find(|(_, work)| *work == Does::Save).expect("it began");
        desk.tell(save, Told::Over(Ending::Failed(ProblemCode::Full)));
        assert_eq!(desk.screen(), "sdcard.full");
        desk
    };
    let mut desk = two();
    desk.device.press(Key::Back);
    desk.device.press(Key::Back);
    assert_eq!(desk.screen(), "sdcard.locked");

    // The card that comes back meanwhile is in the way of neither.
    let mut desk = two();
    desk.device.shell.sd_card(SdCard::Missing);
    desk.device.shell.sd_card(READY);
    assert_eq!(desk.screen(), "radio");
    desk.device.press(Key::Back);
    assert_eq!(desk.screen(), "radio");
    assert!(desk.begins().iter().all(|(_, work)| *work != Does::Save));
}

#[test]
fn the_card_can_be_in_the_way_of_two_areas_at_once() {
    let mut desk = saves(ProblemCode::InTheWay);
    let ways = [
        (Key::Ok, "keeper.ask"),
        (Key::Down, "keeper.ask"),
        (Key::Ok, "sdcard.locked"),
        (Key::Back, "keeper.ask"),
        (Key::Back, "sdcard.blocked"),
        (Key::Ok, "keeper.ask"),
    ];
    for (key, then) in ways {
        desk.device.press(key);
        assert_eq!(desk.screen(), then);
    }
    // Another start of the card, while something else is over what it was in the way of.
    desk.device.shell.sd_card(SdCard::Missing);
    desk.device.shell.sd_card(READY);
    desk.device.press(Key::Back);
    assert_eq!(desk.screen(), "radio");
    assert!(desk.begins().iter().all(|(_, work)| *work != Does::Save));
}

/// Only what a person does with the card is said: nobody put in the one that was there when the device started.
#[test]
fn a_card_that_nothing_waits_for_is_said_once() {
    let mut desk = Desk::new();
    let mut says = |card| {
        desk.device.shell.sd_card(card);
        desk.device.shell.started()
    };
    let (put_in, taken_out) = (Cue::CardIn.pattern(), Cue::CardOut.pattern());
    assert_eq!(says(SdCard::Missing), Some(taken_out));
    assert_eq!(says(SdCard::Missing), None);
    assert_eq!(says(SdCard::Reading), None);
    assert_eq!(says(READY), Some(put_in));
    assert_eq!(says(SdCard::Reading), None, "it is read again, and stayed where it was");
    assert_eq!(says(READY), None);
    assert_eq!(says(SdCard::Missing), Some(taken_out));
    assert_eq!(says(SdCard::Reading), None);
    assert_eq!(says(SdCard::Bad(BadCard::FileSystem)), Some(Signal::Failed.pattern()));

    let mut empty = Device::new();
    empty.shell.started();
    empty.shell.sd_card(SdCard::Missing);
    assert_eq!(empty.shell.started(), None, "it was never there");
}

#[test]
fn an_operation_without_a_screen_leaves_what_is_open() {
    let mut desk = Desk::new();
    let ask =
        |desk: &mut Desk, number| desk.device.shell.ask(number, &LOOK, None).map(|order| (order.by, order.beside));
    assert_eq!(ask(&mut desk, 1), Ok((By::Agent, Some(Beside::Asked))));
    assert_eq!((desk.screen().as_str(), desk.device.row()), ("front.left", Some(1)));
    assert_eq!(ask(&mut desk, 2), Err(ProblemCode::Busy));
    desk.tell(1, Told::Found(4));
    desk.tell(1, Told::Over(Ending::Done));
    assert_eq!(
        desk.device.shell.found_by(1).message,
        JobFound::TagRead(TagReadResult { count: 4, ..TagReadResult::default() })
    );

    assert!(ask(&mut desk, 3).is_ok());
    desk.device.press(Key::Back);
    assert!(!desk.device.shell.wants(3), "Back stops a program");
    assert_eq!((desk.screen().as_str(), desk.device.row()), ("front.left", Some(1)));
}

/// Two go on together only where they share no part of the device, whoever was first.
#[test]
fn a_program_takes_no_radio_from_what_goes_on() {
    let ask =
        |desk: &mut Desk, number, request| desk.device.shell.ask(number, &request, None).map(|order| order.beside);
    let mut desk = Desk::radio("Sweep");
    assert!(!desk.begins().is_empty());
    assert_eq!(ask(&mut desk, 1, LOOK), Err(ProblemCode::Busy));
    let mut desk = Desk::radio("Save");
    assert!(!desk.begins().is_empty());
    assert_eq!(ask(&mut desk, 1, LOOK), Ok(Some(Beside::Asked)), "a file needs no radio");

    let mut desk = Desk::new();
    desk.device.wait(3000);
    let send = Request::SignalSend(SignalSend { path: "/ext/subghz/Gate.sub", button: "", times: 0, is_held: false });
    assert!(ask(&mut desk, 1, LOOK).is_ok());
    let before = desk.screen();
    assert_eq!(ask(&mut desk, 2, send), Err(ProblemCode::Busy));
    assert_eq!(desk.screen(), before);
    desk.tell(1, Told::Over(Ending::Done));
    assert_eq!(ask(&mut desk, 3, send), Ok(None));
}
