// SPDX-License-Identifier: GPL-3.0-only

//! Devices that talk through the command that the person types, over an air that is made up.

mod air;
mod terminal;

use oxiflipper_chat::{Around, Chat, Trouble};
use oxiflipper_design::Signal;
use oxiflipper_ports::{Antenna, Barred, Limits, Packets, Permit, Stop};
use oxiflipper_pretend::{Device, Said, Tasks};

use air::{Air, Side};
use terminal::{Flipper, HERTZ};

const LEAVES: &str = "\x03";

#[test]
fn two_people_talk() {
    let device = Device::new();
    let air = Air::new(&device.clock);
    let (ana, rui) = (Flipper::new("Ana", &air), Flipper::new("Rui", &air));
    let mut tasks = Tasks::new();
    ana.live(&mut tasks);
    rui.live(&mut tasks);
    ana.types("subghz chat 433920000 0\r");
    rui.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 2_000);
    let started = "Receiving at frequency 433920000 Hz\r\nPress CTRL+C to stop\r\n\x1b[0;33mAna\x1b[0m: ";
    assert!(ana.sees().contains(started));
    assert!(rui.sees().ends_with("\x1b[0;33mRui\x1b[0m: "));
    device.person.take();
    rui.person.take();

    // Longer than a packet, and with letters of more than a byte.
    let text = "Olá! ".repeat(25);
    ana.types(&text);
    ana.types("\r");
    tasks.run_for(&device.clock, 2_000);
    assert!(rui.sees().contains(&format!("\x1b[0;33mAna\x1b[0m: {text}\r\n")));
    assert_eq!(rui.person.take(), [Said::Signal(Signal::Done)], "one message is one vibration");
    rui.types("oi\r");
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().contains("\x1b[0;33mRui\x1b[0m: oi\r\n"));

    ana.types(LEAVES);
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().ends_with("\r\nExit chat\r\n\r\n>: "));
    assert!(rui.sees().contains("\x1b[0;31mAna left chat.\x1b[0m\r\n"));
    let sent = air.sent(ana.number);
    rui.types("nobody\r");
    tasks.run_for(&device.clock, 1_000);
    assert_eq!(ana.sees(), "", "who left hears nothing");
    assert_eq!(air.sent(ana.number), sent);
    assert!(air.packets().iter().all(|packet| (1..=60).contains(&packet.len())));
}

/// With one packet after the other, and no look at what comes, each would talk over the other.
#[test]
fn two_who_talk_at_once_both_get_through() {
    let device = Device::new();
    let air = Air::new(&device.clock);
    let (ana, rui) = (Flipper::new("Ana", &air), Flipper::new("Rui", &air));
    let mut tasks = Tasks::new();
    ana.live(&mut tasks);
    rui.live(&mut tasks);
    ana.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 1_000);
    rui.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 1_000);
    let (long, other) = ("a".repeat(180), "b".repeat(150));
    ana.types(&format!("{long}\r"));
    tasks.run_for(&device.clock, 60);
    rui.types(&format!("{other}\r"));
    tasks.run_for(&device.clock, 3_000);
    assert!(rui.sees().contains(&format!("\x1b[0;33mAna\x1b[0m: {long}\r\n")));
    assert!(ana.sees().contains(&format!("\x1b[0;33mRui\x1b[0m: {other}\r\n")));
}

#[test]
fn what_did_not_go_out_is_said() {
    let device = Device::new();
    let air = Air::new(&device.clock);
    let ana = Flipper::new("Ana", &air);
    let mut tasks = Tasks::new();
    ana.live(&mut tasks);
    air.bar(Some(Barred::NoRegion));
    ana.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().contains("In your settings/region, only reception on this frequency (433920000) is allowed"));
    air.bar(None);
    ana.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 1_000);
    ana.sees();

    let sent = air.sent(ana.number);
    for (why, says) in [
        (Barred::TimeUp { minutes: 7 }, "allows no more in this hour. Try again in 7 min"),
        (Barred::Region, "do not allow it here any more"),
    ] {
        air.bar(Some(why));
        ana.types("hello\r");
        tasks.run_for(&device.clock, 1_000);
        assert!(ana.sees().contains(says));
        // Nothing of it comes later.
        air.bar(None);
        tasks.run_for(&device.clock, 1_000);
        assert_eq!(air.sent(ana.number), sent);
    }
    air.lose(ana.number);
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().contains("The radio does not answer"));
    ana.types("hello\r");
    ana.types(LEAVES);
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().ends_with("Exit chat\r\n\r\n>: "));

    ana.types("subghz chat 433920000 0\r");
    tasks.run_for(&device.clock, 1_000);
    assert!(ana.sees().contains("Startup error SubGhzChatWorker"));
}

struct Typed;

impl Permit for Typed {}

#[test]
fn back_ends_it_in_the_middle_of_a_packet() {
    let device = Device::new();
    let air = Air::new(&device.clock);
    let (chat, stop, mut side) = (Chat::new(), Stop::new(), air.side());
    let mut tasks = Tasks::new();
    let around =
        Around { clock: &device.clock, person: &device.person, permit: &Typed, limits: Limits::Wider, stop: &stop };
    let job = tasks.add(chat.run(&mut side, HERTZ, Antenna::Inside, around));
    assert!(chat.say(&[b'a'; 300]));
    tasks.run_for(&device.clock, 30);
    assert!(air.is_busy());
    stop.stop();
    tasks.settle();
    assert!(tasks.is_over(job));
    assert!(!air.is_busy());
    assert_eq!(air.packets().len(), 1);
    // Whoever still has something to say does not wait for ever.
    let left = tasks.add(chat.leave());
    tasks.settle();
    assert!(tasks.is_over(left));
    assert!(chat.say(&[b'a'; 300]) && chat.say(&[b'a'; 300]));
    assert_eq!(chat.trouble(), Some(Trouble::Gone));
}

#[test]
fn what_nobody_reads_is_not_lost_in_silence() {
    let device = Device::new();
    let air = Air::new(&device.clock);
    let (chat, stop, mut side) = (Chat::new(), Stop::new(), air.side());
    let mut other: Side = air.side();
    let mut tasks = Tasks::new();
    let around =
        Around { clock: &device.clock, person: &device.person, permit: &Typed, limits: Limits::Wider, stop: &stop };
    tasks.add(chat.run(&mut side, HERTZ, Antenna::Inside, around));
    tasks.settle();
    let mut comes = |text: &[u8]| {
        other.send(text, Default::default()).expect("it may");
        tasks.run_for(&device.clock, 200);
    };
    for _ in 0..17 {
        comes(&[b'a'; 60]);
    }
    assert_eq!(chat.trouble(), None);
    comes(b"more than fits");
    assert_eq!(chat.trouble(), Some(Trouble::Lost));
    let mut heard = [0; 2_000];
    assert_eq!(chat.hear(&mut heard), 17 * 60);
    comes(b"again");
    assert_eq!(chat.hear(&mut heard), 5);
    assert_eq!(heard[..5], *b"again");
    assert_eq!(chat.trouble(), None);
}
