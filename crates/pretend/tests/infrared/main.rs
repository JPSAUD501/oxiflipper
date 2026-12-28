// SPDX-License-Identifier: GPL-3.0-only

//! Infrared from end to end without its screens: a signal is learned, saved in a remote, and sent with the key held.
//! What goes in and what has to come out was recorded from Momentum. Then each job is stopped at every point.

mod jobs;
mod stage;
mod worker;

use jobs::{Fact, Failure};
use oxiflipper_app::{End, News, Why};
use oxiflipper_golden::{Case, Golden};
use oxiflipper_infrared::{Message, Protocol, SILENCE};
use oxiflipper_link::SessionId;
use oxiflipper_pretend::Play;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_storage::{Error, Fault};
use serde_json::json;
use stage::{ON_CARD, Order, Room, Stage, Work, nothing_is_borrowed};

const NEC: &str = "NEC 0x78 0x21";
/// What the remote on the card has already.
const OLD: &str = "NEC 0x0 0x4D";

fn golden(file: &str, case: &str) -> (Golden, usize) {
    let golden = oxiflipper_golden::open(file);
    let at = golden.cases().iter().position(|other| other.name() == case).expect("it was recorded");
    (golden, at)
}

fn pulses(numbers: impl IntoIterator<Item = i32>) -> Vec<Pulse> {
    let level = |number| if number > 0 { Level::High } else { Level::Low };
    numbers.into_iter().map(|number: i32| Pulse::new(level(number), number.unsigned_abs())).collect()
}

/// Reads "NEC 0x78 0x21", as the golden files have it.
fn message(text: &str) -> Message {
    let mut words = text.split(' ');
    let protocol = words.next().and_then(Protocol::named).expect("a protocol");
    let mut number = || u32::from_str_radix(words.next().expect("a number").trim_start_matches("0x"), 16).expect("hex");
    let (address, command) = (number(), number());
    Message::new(protocol, address, command).expect("it fits the protocol")
}

/// The file that Momentum saves with one button called A, for any message.
fn remote(message: Message) -> Vec<u8> {
    let (golden, at) = golden("infrared/files", "one parsed signal");
    let text = String::from_utf8(golden.cases()[at].quoted("saved")).expect("text");
    let bytes = |number: u32| number.to_le_bytes().map(|byte| format!("{byte:02X}")).join(" ");
    text.replace("protocol: NEC", &format!("protocol: {}", message.protocol().name()))
        .replace("address: 04 00 00 00", &format!("address: {}", bytes(message.address())))
        .replace("command: 08 00 00 00", &format!("command: {}", bytes(message.command())))
        .into_bytes()
}

const HEADER: &str = "Filetype: IR signals file\nVersion: 1\n";

fn with_button(old: &[u8], button: Message) -> Vec<u8> {
    [old, &remote(button)[HEADER.len()..]].concat()
}

/// Someone holds a remote in front of the device.
fn point(stage: &mut Stage<'_>, room: &Room, pulses: &[Pulse]) {
    stage.tasks.settle();
    for pulses in pulses.chunks(64) {
        room.device.ear.give(pulses.iter().copied());
        stage.tasks.settle();
        stage.look();
    }
    room.device.ear.give_silence();
    stage.finish();
}

fn learn(stage: &mut Stage<'_>, room: &Room, pulses: &[Pulse]) -> Vec<Fact> {
    let number = stage.start(Work::Learn);
    point(stage, room, pulses);
    if !stage.is_over() {
        stage.stop(Why::Person);
        stage.finish();
    }
    stage.facts(number)
}

#[test]
fn a_signal_is_learned_as_upstream_hears_it() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let golden = oxiflipper_golden::open("infrared/decode");
    // Of RC5X upstream misses a bit, which the tests of the protocol know.
    let is_same = |case: &&Case| !case.all("message").any(|message| message.starts_with("RC5X"));
    // It knows none in some only because it was told of the dark at their end, and a receiver tells that with the next light.
    let is_heard = |case: &&Case| case.all("message").next().is_some() || case.pulses("pulses").last() > Some(&0);
    for case in golden.cases().iter().filter(is_same).filter(is_heard) {
        // It ends with the first signal, so each one of them gets a job.
        let mut heard = Vec::new();
        for signal in pulses(case.pulses("pulses")).split(|pulse| pulse.length() > SILENCE) {
            heard.extend(learn(&mut stage, &room, signal));
            nothing_is_borrowed(&room);
        }
        let first = heard.iter().find(|fact| matches!(fact, Fact::Learned(_))).copied();
        assert_eq!(first, case.all("message").next().map(|text| Fact::Learned(message(text))), "{}", case.name());
    }
}

#[test]
fn what_was_learned_is_saved_as_upstream_saves_it() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let learned = message(NEC);
    let (golden_encode, at) = golden("infrared/encode", NEC);
    assert_eq!(learn(&mut stage, &room, &pulses(golden_encode.cases()[at].pulses("frame"))), [Fact::Learned(learned)]);
    // There is no folder yet.
    assert_eq!(stage.does(Work::Save { name: "A" }), [Fact::Saved]);
    assert_eq!(room.device.card.file(ON_CARD), Some(remote(learned)));

    let (files, at) = golden("infrared/files", "one raw signal");
    let case: &Case = &files.cases()[at];
    assert_eq!(learn(&mut stage, &room, &pulses(case.pulses("pulses"))), [Fact::Recorded(3)]);
    assert_eq!(stage.does(Work::Save { name: "A" }), [Fact::Saved]);
    let both = [remote(learned), case.quoted("saved")[HEADER.len()..].to_vec()].concat();
    assert_eq!(room.device.card.file(ON_CARD), Some(both));
}

#[test]
fn a_recording_is_as_long_as_a_file_can_have_it() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    // Lengths that no protocol has.
    let signal = |count: usize| pulses((0..count).map(|at| if at % 2 == 0 { 40 } else { -30 }));
    assert_eq!(learn(&mut stage, &room, &signal(1025)), [Fact::TooLong]);
    assert_eq!(learn(&mut stage, &room, &signal(1023)), [Fact::Recorded(1023)]);
}

#[test]
fn what_came_too_fast_is_not_a_signal() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let (golden, at) = golden("infrared/encode", NEC);
    let frame = pulses(golden.cases()[at].pulses("frame"));
    let number = stage.start(Work::Learn);
    stage.tasks.settle();
    room.device.ear.give(frame[..20].iter().copied());
    room.device.ear.lose();
    room.device.ear.give(frame[20..].iter().copied());
    room.device.ear.give_silence();
    // The end of that signal is nothing that somebody wants. The device goes on listening, and hears the next one.
    point(&mut stage, &room, &frame);
    assert_eq!(stage.facts(number), [Fact::Missed, Fact::Learned(message(NEC))]);
    nothing_is_borrowed(&room);
}

/// What is in the golden file for a key that is held for this many codes.
fn held(text: &str, codes: usize) -> Vec<Pulse> {
    let (golden, at) = golden("infrared/encode", text);
    let case = &golden.cases()[at];
    let after: Vec<&str> = case.all("held").collect();
    let after = (0..).map(|at| after.get(at).or(after.last()).expect("it changes"));
    let mut all = case.pulses("frame");
    all.extend(after.take(codes - 1).flat_map(|text| oxiflipper_golden::unpack_pulses(text)));
    pulses(all)
}

fn sent(room: &Room) -> Vec<Pulse> {
    room.device.emitter.plays().into_iter().flat_map(|play: Play| play.pulses).collect()
}

fn milliseconds(pulses: &[Pulse]) -> u64 {
    pulses.iter().map(|pulse| u64::from(pulse.length())).sum::<u64>().div_ceil(1000)
}

#[test]
fn a_held_key_sends_what_upstream_sends_until_it_is_let_go() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    // Let go before the job had a turn, at once, during the third code, and before it is known whether there is a fourth.
    let third = [milliseconds(&held(NEC, 2)) + 20, milliseconds(&held(NEC, 3)) - 70];
    for (moment, codes) in [(None, 1), (Some(1), 1), (Some(third[0]), 3), (Some(third[1]), 3)] {
        let number = stage.start(Work::Send { button: 0 });
        let before = room.device.emitter.plays().len();
        if let Some(moment) = moment {
            stage.tasks.run_for(&room.device.clock, moment);
        }
        stage.stop(Why::LetGo);
        stage.finish();
        assert_eq!(stage.facts(number), [Fact::Sent]);
        let plays = room.device.emitter.plays();
        let [play] = &plays[before..] else { panic!("it went out once: {plays:?}") };
        assert_eq!(play.pulses, held(NEC, codes));
        assert_eq!(play.carrier, message(NEC).protocol().carrier());
        nothing_is_borrowed(&room);
    }
}

#[test]
fn nothing_goes_out_after_back() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    for moment in [0, 109, 110, 125, 300, 1000] {
        let before = sent(&room).len();
        let number = stage.start(Work::Send { button: 0 });
        stage.tasks.run_for(&room.device.clock, moment);
        let until_back = sent(&room);
        stage.stop(Why::Person);
        stage.finish();
        assert_eq!(sent(&room), until_back, "{moment}");
        assert_eq!(stage.facts(number), []);
        // Only what a held key sends, cut anywhere.
        let new = &until_back[before..];
        let whole = held(NEC, 20);
        if let Some((last, rest)) = new.split_last() {
            assert_eq!(rest, &whole[..rest.len()], "{moment}");
            assert!(last.level() == whole[rest.len()].level() && last.length() <= whole[rest.len()].length());
        }
        nothing_is_borrowed(&room);
    }
}

#[test]
fn back_cuts_the_code_that_a_key_left_on_its_way() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    let number = stage.start(Work::Send { button: 0 });
    stage.tasks.run_for(&room.device.clock, 20);
    stage.stop(Why::LetGo);
    stage.tasks.run_for(&room.device.clock, 20);
    let until_back = sent(&room);
    assert!(room.device.emitter.is_sending());
    stage.stop(Why::Person);
    stage.finish();
    assert_eq!(sent(&room), until_back);
    assert_eq!(stage.take_news(), [(number, News::Ended(End { why: Some(Why::Person), is_whole: true }))]);
}

/// What can end a job from outside. The person, the lock and a link do it with the same call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Stopped,
    LetGo,
    /// The task that works is dropped, with whatever it does.
    Dropped,
    CardGone,
}

const WAYS: [Way; 4] = [Way::Stopped, Way::LetGo, Way::Dropped, Way::CardGone];

#[test]
fn a_job_that_is_stopped_anywhere_leaves_nothing_behind() {
    let (golden, at) = golden("infrared/encode", NEC);
    let frame = pulses(golden.cases()[at].pulses("frame"));
    let old = remote(message(OLD));
    let both = with_button(&old, message(NEC));
    // A held key would go on forever, so it is let go after three codes at the latest.
    let codes: Vec<_> = (1..=5).map(|codes| held(OLD, codes)).collect();
    let mut points = 0;
    for way in WAYS {
        for work in Work::ALL {
            for steps in 0.. {
                let room = Room::new();
                room.device.card.put(ON_CARD, &old);
                let free = room.device.card.free();
                let mut stage = Stage::new(&room);
                if let Work::Save { .. } = work {
                    assert_eq!(learn(&mut stage, &room, &frame), [Fact::Learned(message(NEC))]);
                }
                stage.take_news();

                let number = stage.start(work);
                let mut is_over = false;
                let mut signal = frame.iter().copied();
                for _ in 0..steps {
                    // It comes while the job goes on, as it would.
                    if work == Work::Learn && room.device.ear.is_listening() {
                        room.device.ear.give(signal.next());
                    }
                    let goes_on = stage.step();
                    is_over = !goes_on || stage.is_over() || sent(&room).len() > codes[2].len();
                    if is_over {
                        break;
                    }
                }
                let sent_until_then = sent(&room);
                match way {
                    Way::Stopped => stage.stop(Why::Person),
                    Way::LetGo => stage.stop(Why::LetGo),
                    Way::Dropped => {
                        stage.restart_worker();
                        // One that nobody had begun goes on with the new task.
                        stage.look();
                        stage.stop(Why::Person);
                    }
                    Way::CardGone => {
                        room.device.card.pull_out();
                        stage.stop(Why::LetGo);
                    }
                }
                stage.finish();
                let place = format!("{work:?}, {way:?} after {steps} steps");
                assert!(stage.is_over(), "{place}: it goes on");
                let news = stage.take_news();
                let ends = news.iter().filter(|(of, news)| *of == number && matches!(news, News::Ended(_))).count();
                assert_eq!(ends, 1, "{place}: {news:?}");
                nothing_is_borrowed(&room);
                let has_told = |fact| news.contains(&(number, News::Fact(fact)));
                match way {
                    Way::Stopped | Way::Dropped => {
                        assert_eq!(sent(&room), sent_until_then, "{place}: it sent after that");
                    }
                    Way::LetGo if work == Work::Send { button: 0 } => {
                        assert!(has_told(Fact::Sent), "{place}: {news:?}");
                        assert!(codes.contains(&sent(&room)), "{place}: not a whole code");
                    }
                    Way::LetGo | Way::CardGone => {}
                }

                // The card is as if the file was saved or was never touched, and nothing on it is lost.
                room.device.card.put_in();
                stage.mount();
                let file = room.device.card.file(ON_CARD).expect("it was there");
                assert!(file == old || work == Work::Save { name: "A" } && file == both, "{place}: another file");
                if matches!(way, Way::Stopped | Way::LetGo) {
                    assert_eq!(file == both, has_told(Fact::Saved), "{place}: the person heard something else");
                }
                if way != Way::CardGone {
                    assert_eq!(room.device.card.free(), free, "{place}: some of the card is lost");
                }

                // And the next one works as if there had been none before it.
                assert_eq!(learn(&mut stage, &room, &frame), [Fact::Learned(message(NEC))], "{place}");
                assert_eq!(stage.does(Work::Save { name: "A" }), [Fact::Saved], "{place}");
                nothing_is_borrowed(&room);
                points += 1;
                if is_over {
                    break;
                }
            }
        }
    }
    println!("stopped at {points} points");
}

#[test]
fn a_card_that_fails_says_so_and_keeps_a_whole_file() {
    let (golden, at) = golden("infrared/encode", NEC);
    let frame = pulses(golden.cases()[at].pulses("frame"));
    let old = remote(message(OLD));
    let both = with_button(&old, message(NEC));
    for (fault, error) in [(Fault::Gone, Error::Gone), (Fault::Damaged, Error::Damaged)] {
        for writes in 0.. {
            let room = Room::new();
            room.device.card.put(ON_CARD, &old);
            let mut stage = Stage::new(&room);
            learn(&mut stage, &room, &frame);
            room.device.card.fail_after(writes, fault);
            let facts = stage.does(Work::Save { name: "A" });
            room.device.card.heal();
            if facts == [Fact::Saved] {
                assert!(writes > 0);
                break;
            }
            assert_eq!(facts, [Fact::Failed(Failure::Card(error))], "after {writes}");
            // The last writes only tidy up, and then the new file is there already.
            stage.mount();
            let file = room.device.card.file(ON_CARD).expect("it was there");
            assert!(file == old || file == both, "after {writes}: another file");
            assert_eq!(stage.does(Work::Save { name: "A" }), [Fact::Saved], "after {writes}");
        }
    }
}

#[test]
fn what_cannot_be_sent_turns_nothing_on() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::Send { button: 0 }), [Fact::Failed(Failure::Card(Error::NotFound))]);
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    stage.mount();
    assert_eq!(stage.does(Work::Send { button: 1 }), [Fact::Failed(Failure::NoSuchButton)]);
    assert_eq!(room.device.emitter.plays(), []);
}

#[test]
fn a_signal_with_a_hole_is_not_one_that_was_sent() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    room.device.emitter.be_late_after(10);
    let number = stage.start(Work::Send { button: 0 });
    stage.finish();
    assert_eq!(stage.facts(number), [Fact::Failed(Failure::Late)]);
    nothing_is_borrowed(&room);
}

#[test]
fn nothing_is_sent_without_a_permit() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    let number = stage.start_with(Order { work: Work::Send { button: 0 }, permit: None });
    stage.finish();
    assert_eq!(stage.take_news(), [(number, News::Ended(End { why: None, is_whole: false }))]);
    assert_eq!(room.device.emitter.plays(), []);
}

#[test]
fn a_job_has_one_number_whoever_started_it() {
    let room = Room::new();
    room.device.card.put(ON_CARD, &remote(message(NEC)));
    let mut stage = Stage::new(&room);
    let program = stage.connect("remote");
    let of_person = stage.start(Work::Learn);
    stage.tasks.settle();
    // What listens leaves room for others, and here both need the same radio.
    let refused = stage.ask(program, "signal.send", json!({ "path": "/ext/infrared/tv.ir" }));
    let refused = stage.ask(program, "job.get", json!({ "job": refused["job"] }));
    assert_eq!((&refused["job"], &refused["problem"]["code"]), (&json!(of_person + 1), &json!("BUSY")));

    // It may end what is in its way, as the person can.
    stage.ask(program, "job.stop", json!({ "job": of_person }));
    stage.finish();
    let why = Some(Why::Link(ProblemCode::Stopped));
    assert_eq!(stage.take_news(), [(of_person, News::Ended(End { why, is_whole: true }))]);

    let started = stage.ask(program, "signal.send", json!({ "path": "/ext/infrared/tv.ir" }));
    assert_eq!(started["job"], of_person + 2);
    assert_eq!(room.jobs.front(), Some(of_person + 2));
}

#[test]
fn what_a_program_sends_ends_for_the_reason_that_the_link_has() {
    type End = fn(&mut Stage<'_>, &Room, SessionId, u32);
    let ways: [(ProblemCode, &str, End); 6] = [
        (ProblemCode::LinkLost, "LINK_LOST", |stage, _, program, _| stage.link.close(program)),
        (ProblemCode::Locked, "LOCKED", |stage, _, _, _| stage.link.set_locked(true)),
        (ProblemCode::Stopped, "STOPPED", |stage, _, program, job| {
            stage.ask(program, "job.stop", json!({ "job": job }));
        }),
        (ProblemCode::StoppedByPerson, "OTHER_STOPPED", |stage, room, _, _| {
            assert!(stage.link.stop(room.device.clock.time()));
        }),
        (ProblemCode::NotPaired, "OTHER_NOT_PAIRED", |stage, _, _, _| {
            let first = stage.link.pairings()[0].expect("it was paired").program;
            stage.link.forget(&first);
        }),
        (ProblemCode::TooLong, "TOO_LONG", |stage, room, _, _| stage.tasks.run_for(&room.device.clock, 60_000)),
    ];
    for (code, name, end) in ways {
        let room = Room::new();
        room.device.card.put(ON_CARD, &remote(message(NEC)));
        let mut stage = Stage::new(&room);
        let (program, other) = (stage.connect("remote"), stage.connect("other"));
        let started = stage.ask(program, "signal.send", json!({ "path": "/ext/infrared/tv.ir" }));
        let number = room.jobs.front().expect("it started");
        assert_eq!(started["job"], number);
        stage.tasks.run_for(&room.device.clock, 150);
        assert!(room.device.emitter.is_sending());

        end(&mut stage, &room, program, number);
        let sent_until_then = sent(&room);
        stage.finish();
        assert_eq!(sent(&room), sent_until_then, "{name}: it sent after that");
        let why = Some(Why::Link(code));
        assert_eq!(stage.take_news(), [(number, News::Ended(oxiflipper_app::End { why, is_whole: true }))], "{name}");
        nothing_is_borrowed(&room);

        stage.link.set_locked(false);
        let job = stage.ask(other, "job.get", json!({ "job": number }));
        assert_eq!((&job["state"], &job["problem"]["code"]), (&json!("STOPPED"), &json!(name)));
        assert_eq!(stage.start(Work::Learn), number + 1);
    }
}
