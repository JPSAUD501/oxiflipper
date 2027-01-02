// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself, what only the person can answer, and what an answer lets a work do.

use oxiflipper_design::Key;
use oxiflipper_protocol::oxi::{CardFormat, Effect, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    By, Ending, Lets, Reply, Told,
    settings::{LockAfter, ModsSend},
};

use super::stand_in::{ALARM, Device, FORMAT, Found, GOES_OFF, NEWS, PAIRING, RUN, script::Script};

const FORMATS: Request<'_> = Request::CardFormat(CardFormat { serial: 7 });

fn screen(device: &mut Device) -> String {
    device.sees().0
}

/// What the person said to each of them, in the order that they did.
fn replies(device: &mut Device) -> Vec<(u32, String)> {
    core::iter::from_fn(|| device.shell.reply(|_| true))
        .map(|(number, reply)| {
            let said = match reply {
                Reply::Yes(_) => "yes",
                Reply::No => "no",
                Reply::Right => "right",
                Reply::NotAnswered => "not answered",
                Reply::Locked => "locked",
                Reply::NotDone(_) => "not done",
            };
            (number, said.to_owned())
        })
        .collect()
}

fn reply(device: &mut Device) -> String {
    let mut replies = replies(device);
    assert_eq!(replies.len(), 1, "{replies:?}");
    replies.remove(0).1
}

/// Whatever is answered, the person is back where they were.
#[test]
fn a_question_comes_over_a_screen_and_leaves_it_as_it_was() {
    /// What is done, with its number, what the reply is and which screen comes.
    type Way = (&'static str, fn(&mut Device, u32), Option<&'static str>, &'static str);
    let ways: [Way; 5] = [
        ("OK", |device, _| device.press(Key::Ok), Some("yes"), "script.done"),
        ("Back", |device, _| device.press(Key::Back), Some("no"), "front.left"),
        ("nothing", |device, _| device.wait(59_500), Some("not answered"), "script.expired"),
        ("the program", |device, number| device.shell.withdraw(number), None, "script.expired"),
        ("the lock", |device, _| device.shell.lock(), Some("locked"), "lock"),
    ];
    for (name, does, said, after) in ways {
        let mut device = Device::new();
        device.shell.settings.lock.after = LockAfter::Never;
        device.press(Key::Down);
        let number = device.come(&PAIRING);
        assert_eq!(device.sees(), ("script.pairing".to_owned(), "Maria's phone".to_owned()), "{name}");
        does(&mut device, number);
        assert_eq!(screen(&mut device), after, "{name}");
        assert_eq!(replies(&mut device), said.map(|said| (number, said.to_owned())).into_iter().collect::<Vec<_>>());
        if device.shell.is_locked() {
            device.hold(Key::Back);
        }
        device.wait(3000);
        assert_eq!((screen(&mut device).as_str(), device.row()), ("front.left", Some(1)), "{name}");
    }
}

#[test]
fn what_matters_most_comes_first() {
    let mut device = Device::new();
    let news = device.come(&NEWS);
    assert_eq!(screen(&mut device), "script.news");
    let first = device.come(&PAIRING);
    let second = device.come(&FORMAT);
    let alarm = device.come(&ALARM);
    assert!(device.shell.come(oxiflipper_ui::Posed::scene(&NEWS)).is_err(), "there are four");
    for (screen, number) in
        [("script.alarm", alarm), ("script.pairing", first), ("script.format", second), ("script.news", news)]
    {
        device.wait(3000);
        assert_eq!(device.sees().0, screen);
        device.press(Key::Back);
        assert_eq!(replies(&mut device), [(number, "no".to_owned())], "{screen}");
    }
    assert_eq!(screen(&mut device), "front.left");
}

/// What it says is about the device, whose time does not wait for the person.
#[test]
fn one_that_counts_down_goes_on_under_what_matters_more() {
    let mut device = Device::new();
    device.come(&GOES_OFF);
    assert_eq!(screen(&mut device), "script.goes-off");
    device.come(&ALARM);
    device.wait(30_000);
    device.press(Key::Ok);
    assert_eq!((screen(&mut device).as_str(), reply(&mut device).as_str()), ("script.goes-off", "yes"));
    device.wait(29_000);
    assert_eq!((screen(&mut device).as_str(), reply(&mut device).as_str()), ("front.left", "not answered"));

    device.come(&GOES_OFF);
    device.press(Key::Right);
    assert_eq!((screen(&mut device).as_str(), reply(&mut device).as_str()), ("front.left", "right"));
}

#[test]
fn only_an_alarm_comes_over_the_lock_and_it_opens_nothing() {
    let mut device = Device::new();
    device.shell.lock();
    let question = device.come(&PAIRING);
    assert_eq!((screen(&mut device).as_str(), replies(&mut device)), ("lock", vec![(question, "locked".to_owned())]));
    device.come(&NEWS);
    assert_eq!(screen(&mut device), "lock");
    device.come(&ALARM);
    assert_eq!(screen(&mut device), "script.alarm");
    device.come(&PAIRING);
    assert_eq!((screen(&mut device).as_str(), reply(&mut device).as_str()), ("script.alarm", "locked"));
    device.press(Key::Up);
    assert!(device.shell.is_locked() && reply(&mut device) == "yes");
    device.hold(Key::Back);
    assert_eq!(screen(&mut device), "script.news");
}

/// A script goes on under it, and is there again afterwards.
#[test]
fn work_goes_on_under_what_comes() {
    for guest in [&NEWS, &PAIRING, &ALARM] {
        let mut device = script();
        device.come(guest);
        assert_ne!(screen(&mut device), "script");
        assert!(device.shell.wants(JOB));
        // It may say something meanwhile, which the person sees next.
        device.shell.tell(JOB, Told::Found(Found::Script(Script::Asks { selected: 0 })));
        device.press(Key::Back);
        device.wait(3000);
        assert!(device.shell.wants(JOB) && screen(&mut device) == "script.asks");
    }
}

#[test]
fn a_notice_does_not_come_while_something_is_sent() {
    let mut device = Device::new();
    device.press(Key::Up);
    device.shell.down(Key::Ok, device.now);
    device.wait(700);
    device.come(&NEWS);
    assert_eq!(screen(&mut device), "gate.sends");
    device.shell.up(Key::Ok, device.now);
    device.wait(1000);
    assert_eq!(screen(&mut device), "script.news");
    device.press(Key::Ok);
    assert_eq!((screen(&mut device).as_str(), reply(&mut device).as_str()), ("things", "yes"));
}

#[test]
fn a_notice_waits_for_a_screen_that_keeps_it_away() {
    let mut device = Device::new();
    device.press(Key::Right);
    device.come(&NEWS);
    device.wait(3000);
    assert_eq!(screen(&mut device), "front.right");
    device.press(Key::Left);
    device.wait(3000);
    assert_eq!(screen(&mut device), "script.news");
}

/// The row said that it sends when it is held, so what opens may send, for as long as OK is down.
#[test]
fn a_held_row_sends_in_the_area_that_it_opens() {
    let mut device = Device::new();
    device.press(Key::Up);
    device.shell.down(Key::Ok, device.now);
    device.wait(700);
    let order = device.shell.order(|_| Some(JOB)).expect("it is what the key was held for");
    assert_eq!(order.permit.map(|permit| permit.by()), Some(By::Person));
    assert!(device.shell.wants(JOB) && device.shell.may_send());
    device.shell.up(Key::Ok, device.now);
    assert!(!device.shell.wants(JOB));
    assert_eq!((screen(&mut device).as_str(), device.row()), ("front.left", Some(3)));
}

#[test]
fn a_program_needs_the_yes_of_the_person() {
    let mut device = Device::new();
    let ask = |device: &mut Device, yes| device.shell.ask(JOB, &FORMATS, yes).map(|_| ());
    assert_eq!(ask(&mut device, None), Err(ProblemCode::Refused));

    let come = |device: &mut Device| {
        let number = device.shell.come_for(Operation::CardFormat, "Claude", "SANDISK").expect("nothing is in its way");
        device.wait(1000);
        number
    };
    let number = come(&mut device);
    assert_eq!(device.sees(), ("script.format".to_owned(), "Claude".to_owned()));
    for key in [Key::Down, Key::Ok] {
        assert_eq!(device.shell.press_key(0, key, false), Err(ProblemCode::Refused), "{key:?}");
    }
    device.press(Key::Ok);
    assert_eq!(replies(&mut device), [(number, "no".to_owned())], "the first one keeps it");

    come(&mut device);
    device.press(Key::Down);
    device.press(Key::Ok);
    let Some((_, Reply::Yes(yes))) = device.shell.reply(|_| true) else { panic!("it was a yes") };
    assert_eq!(ask(&mut device, Some(yes)), Ok(()));
    assert_eq!(screen(&mut device), "script");

    device.come(&PAIRING);
    device.press(Key::Ok);
    let Some((_, Reply::Yes(other))) = device.shell.reply(|_| true) else { panic!("it was a yes") };
    assert_eq!(ask(&mut device, Some(other)), Err(ProblemCode::Refused), "it was a yes to something else");
}

/// Nobody is asked twice because the card is slow, and nothing else gets that yes.
#[test]
fn a_yes_is_kept_until_the_code_is_there() {
    let mut device = Device::new();
    device.memory.takes(300);
    device.shell.come_for(Operation::CardFormat, "Claude", "SANDISK").expect("nothing is in its way");
    device.wait(1000);
    device.press(Key::Down);
    device.press(Key::Ok);
    let Some((_, Reply::Yes(yes))) = device.shell.reply(|_| true) else { panic!("it was a yes") };
    let ask = |device: &mut Device, number, yes| device.shell.ask(number, &FORMATS, yes).map(|_| ());
    assert_eq!(ask(&mut device, JOB, Some(yes)), Err(ProblemCode::Busy));
    device.wait(400);
    assert_eq!(ask(&mut device, JOB + 1, None), Err(ProblemCode::Refused));
    assert_eq!(ask(&mut device, JOB, None), Ok(()));
    assert_eq!(screen(&mut device), "script");
}

#[test]
fn a_program_can_say_no_and_nothing_else() {
    let mut device = Device::new();
    for guest in [&PAIRING, &FORMAT, &RUN] {
        let number = device.come(guest);
        assert_eq!(device.shell.press_key(0, Key::Ok, false), Err(ProblemCode::Refused));
        assert_eq!(device.shell.press_key(0, Key::Back, true), Err(ProblemCode::Refused));
        assert_eq!(device.shell.press_key(0, Key::Back, false), Ok(()));
        assert_eq!(replies(&mut device), [(number, "no".to_owned())]);
        assert_eq!(screen(&mut device), "front.left");
    }
    // What a script of the person asks is a question like any other, and the script goes on without it.
    let mut device = script();
    assert!(!wants_to_send(&mut device));
    assert_eq!(device.shell.press_key(0, Key::Back, false), Ok(()));
    assert!(device.shell.wants(JOB) && matches!(device.shell.lets(JOB, Effect::Sends), Lets::No));
}

#[test]
fn a_program_cannot_use_what_is_only_for_the_person() {
    let mut device = Device::new();
    device.press(Key::Right);
    assert_eq!(device.shell.press_key(0, Key::Down, false), Ok(()));
    assert_eq!(device.row(), Some(1));
    for key in [Key::Ok, Key::Left] {
        assert_eq!(device.shell.press_key(0, key, false), Err(ProblemCode::Refused), "{key:?}");
    }
    assert_eq!(screen(&mut device), "front.right");
}

const JOB: u32 = 7;

/// One that the person started, from the question whether to.
fn script() -> Device {
    let mut device = Device::new();
    device.come(&RUN);
    device.press(Key::Down);
    device.press(Key::Ok);
    let order = device.shell.order(|_| Some(JOB)).expect("the yes is for this");
    assert_eq!(order.permit.map(|permit| permit.by()), Some(By::Person));
    device
}

/// Wants to send, as whoever runs the script does, and says whether it was let without a question.
fn wants_to_send(device: &mut Device) -> bool {
    let is_let = match device.shell.lets(JOB, Effect::Sends) {
        Lets::Yes(permit) => {
            assert_eq!(permit.effect(), Effect::Sends);
            device.shell.tell(JOB, Told::Found(Found::Script(Script::Sends)));
            assert!(device.shell.may_send());
            true
        }
        Lets::NotYet => {
            device.shell.tell(JOB, Told::Found(Found::Script(Script::Asks { selected: 0 })));
            assert!(!device.shell.may_send());
            false
        }
        Lets::No => panic!("nobody said no yet"),
    };
    device.wait(1000);
    is_let
}

fn is_over(device: &mut Device) {
    device.shell.tell(JOB, Told::Found(Found::Script(Script::Runs)));
    device.wait(1000);
}

fn say_yes(device: &mut Device) {
    device.press(Key::Down);
    device.press(Key::Ok);
}

#[test]
fn a_script_asks_for_each_signal_or_once() {
    for send in [ModsSend::EachTime, ModsSend::Once] {
        let mut device = script();
        device.shell.settings.mods.send = send;
        assert!(!wants_to_send(&mut device));
        say_yes(&mut device);
        assert!(device.shell.wants(JOB) && !device.shell.may_send(), "the script says when it begins");
        assert!(wants_to_send(&mut device));
        is_over(&mut device);
        assert_eq!(wants_to_send(&mut device), send == ModsSend::Once);
    }
}

#[test]
fn a_no_is_for_one_signal_and_the_script_goes_on() {
    for no in [Key::Ok, Key::Back] {
        let mut device = script();
        wants_to_send(&mut device);
        device.press(no);
        assert_eq!(device.shell.lets(JOB, Effect::Sends), Lets::No, "{no:?}");
        assert!(device.shell.wants(JOB));
        assert!(!wants_to_send(&mut device), "the next one is asked for again");
    }
}

/// What the person allowed once is over with the first thing that says that they do not want it any more.
#[test]
fn a_yes_for_all_signals_does_not_outlive_its_script() {
    let started = || {
        let mut device = script();
        device.shell.settings.mods.send = ModsSend::Once;
        wants_to_send(&mut device);
        say_yes(&mut device);
        assert!(wants_to_send(&mut device));
        device
    };
    let mut stopped = started();
    stopped.press(Key::Back);
    assert!(!stopped.shell.may_send() && stopped.shell.wants(JOB), "Back stops the signal, and not the script");
    assert!(!wants_to_send(&mut stopped));

    let mut locked = started();
    locked.shell.lock();
    assert_eq!(locked.shell.lets(JOB, Effect::Sends), Lets::No);

    let mut ended = started();
    is_over(&mut ended);
    ended.shell.tell(JOB, Told::Over(Ending::Done));
    ended.wait(1000);
    ended.come(&RUN);
    say_yes(&mut ended);
    assert!(ended.shell.order(|_| Some(JOB)).is_some());
    assert!(!wants_to_send(&mut ended));

    // It is for what is sent, and nothing else.
    let mut writes = started();
    is_over(&mut writes);
    assert_eq!(writes.shell.lets(JOB, Effect::WritesTag), Lets::NotYet);
}

/// The device can be set to ask once for what a script sends. What writes or logs in is asked for each time, and its yes
/// counts all the same.
#[test]
fn a_yes_that_is_not_for_a_signal_counts_once_however_the_device_asks() {
    for send in [ModsSend::EachTime, ModsSend::Once] {
        let mut device = script();
        device.shell.settings.mods.send = send;
        assert_eq!(device.shell.lets(JOB, Effect::WritesTag), Lets::NotYet);
        device.shell.tell(JOB, Told::Found(Found::Script(Script::Asks { selected: 0 })));
        device.wait(1000);
        say_yes(&mut device);
        assert!(matches!(device.shell.lets(JOB, Effect::WritesTag), Lets::Yes(_)), "{send:?}");
        assert_eq!(device.shell.lets(JOB, Effect::WritesTag), Lets::NotYet, "{send:?}");
    }
}

/// The question went away as the person answered it, and another one is there before the work heard of the answer.
#[test]
fn an_answer_is_never_to_the_question_after_it() {
    let mut device = script();
    for _ in 0..2 {
        device.shell.tell(JOB, Told::Found(Found::Script(Script::Asks { selected: 0 })));
        assert_eq!(device.shell.lets(JOB, Effect::Sends), Lets::NotYet);
        device.wait(1000);
        say_yes(&mut device);
    }
}
