// SPDX-License-Identifier: GPL-3.0-only

//! What happens when things come in an order that nobody planned. The other end is the crate that a computer uses, so
//! both sides of the protocol are tried against each other.

use oxiflipper_client::{
    oxi::{Event, Message as Ours, event, message::Body},
    pb::{CommandStatus as Status, Main, main::Content},
    pb_gui, pb_storage as storage, pb_system as system, result,
};
use oxiflipper_link::{Area, Areas, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Order, SessionId, Ticket};
use oxiflipper_protocol::{
    gui::{InputKey, ScreenFrame},
    oxi::{ActorWay, JobFound, Problem, ProblemCode, Reply, StatusResult, TagReadResult},
    pb::{CommandStatus, SaidMainContent},
};
use prost::Message as _;
use serde_json::{Value, json};

const TOKEN: [u8; 16] = [7; 16];
const ASKS: Manners = Manners { asks: true, works_locked: false };
const AREAS: Areas = Areas::NONE
    .with(Area::Device)
    .with(Area::Storage)
    .with(Area::Keys)
    .with(Area::Mirror)
    .with(Area::Screen)
    .with(Area::Tags)
    .with(Area::Signals);

/// An [`Order`] that does not borrow.
#[derive(Clone, Debug, PartialEq)]
enum Did {
    Do(Ticket),
    Start(u32),
    Stop(u32),
    Abandon(Ticket),
    Ask(String, Option<u32>),
    AskNoMore,
    Release(InputKey),
    Close(SessionId),
}

struct Device {
    link: Link<2>,
    now: u64,
}

impl Device {
    fn new() -> Self {
        Self { link: Link::new(AREAS, [None; MOST_PAIRINGS]), now: 1_000 }
    }

    fn connect(&mut self) -> SessionId {
        self.link.open(ActorWay::Usb, ASKS).expect("a free place")
    }

    /// One with a program that was paired, with nothing left to say or to do.
    fn paired(&mut self) -> SessionId {
        let id = self.connect();
        self.ask(id, 1, "pair", json!({ "program": "claude" }));
        self.link.decide(Decision::Yes(TOKEN));
        self.settle();
        assert_eq!(self.replies(id)[0].1["token"], "BwcHBwcHBwcHBwcHBwcHBw==");
        id
    }

    /// Sends in the pieces that USB has, and gives all that the device has to do.
    fn send(&mut self, id: SessionId, main: Main) -> Vec<Did> {
        self.send_bytes(id, &main.encode_length_delimited_to_vec())
    }

    fn send_bytes(&mut self, id: SessionId, bytes: &[u8]) -> Vec<Did> {
        let mut did = Vec::new();
        for mut piece in bytes.chunks(64) {
            while !piece.is_empty() {
                piece = &piece[self.link.feed(id, piece)..];
                did.extend(self.settle());
            }
        }
        did
    }

    fn ask(&mut self, id: SessionId, command_id: u32, operation: &str, arguments: Value) -> Vec<Did> {
        let request = oxiflipper_client::request(operation, arguments).expect("a request");
        let content = Content::Oxi(Ours { body: Some(Body::Request(request)) });
        self.send(id, old(command_id, content))
    }

    fn settle(&mut self) -> Vec<Did> {
        let mut did = Vec::new();
        while let Some(order) = self.link.next(self.now) {
            did.push(match order {
                Order::Do { ticket, .. } => Did::Do(ticket),
                Order::Start { job, .. } => Did::Start(job),
                Order::Stop { job } => Did::Stop(job),
                Order::Abandon(ticket) => Did::Abandon(ticket),
                Order::Ask(question) => Did::Ask(question.who.program.as_str().into(), question.code),
                Order::AskNoMore => Did::AskNoMore,
                Order::Release(key) => Did::Release(key),
                Order::Close(id) => Did::Close(id),
                Order::Draw(_) | Order::EndDisplay => panic!("nobody has the display here"),
            });
        }
        did
    }

    /// Takes all that is sent, as the program reads it.
    fn received(&mut self, id: SessionId) -> Vec<Main> {
        let mut bytes = Vec::new();
        let mut packet = [0; 64];
        loop {
            assert_eq!(self.settle(), []);
            let length = self.link.take(id, &mut packet);
            if length == 0 {
                break;
            }
            bytes.extend_from_slice(&packet[..length]);
        }
        let mut rest = bytes.as_slice();
        let mut messages = Vec::new();
        while !rest.is_empty() {
            messages.push(Main::decode_length_delimited(&mut rest).expect("a message"));
        }
        messages
    }

    /// The answers of ours, each with what it answers.
    fn replies(&mut self, id: SessionId) -> Vec<(u32, Value)> {
        let ours = |main: Main| match main.content {
            Some(Content::Oxi(Ours { body: Some(Body::Reply(reply)) })) => (main.command_id, result(&reply)),
            other => panic!("not a reply: {other:?}"),
        };
        self.received(id).into_iter().map(ours).collect()
    }

    fn events(&mut self, id: SessionId) -> Vec<Event> {
        let event = |main: Main| match main.content {
            Some(Content::Oxi(Ours { body: Some(Body::Event(event)) })) => Some(event),
            _ => None,
        };
        self.received(id).into_iter().filter_map(event).collect()
    }

    /// The `command_id` and the status of each answer to an old program.
    fn statuses(&mut self, id: SessionId) -> Vec<(u32, Status)> {
        self.received(id).iter().map(|main| (main.command_id, main.command_status())).collect()
    }

    /// Lets the time go by until there is something to do.
    fn wait(&mut self) -> Vec<Did> {
        while let Some(until) = self.link.wakes_at() {
            self.now = until;
            let did = self.settle();
            if !did.is_empty() {
                return did;
            }
        }
        Vec::new()
    }

    fn done(&mut self, did: &[Did]) {
        let [Did::Do(ticket)] = did else { panic!("{did:?}") };
        assert_eq!(self.link.say(*ticket, CommandStatus::Ok, SaidMainContent::Empty, false), Ok(()));
    }
}

fn old(command_id: u32, content: Content) -> Main {
    Main { command_id, content: Some(content), ..Default::default() }
}

fn delete(command_id: u32, path: &str) -> Main {
    old(command_id, Content::StorageDeleteRequest(storage::DeleteRequest { path: path.into(), recursive: false }))
}

fn write(command_id: u32, has_next: bool) -> Main {
    let file = storage::File { data: vec![0; 512], ..Default::default() };
    let content = storage::WriteRequest { path: "/ext/a".into(), file: Some(file) };
    Main { has_next, ..old(command_id, Content::StorageWriteRequest(content)) }
}

fn send_signal() -> Value {
    json!({ "path": "/ext/subghz/gate.sub" })
}

#[test]
fn a_program_acts_only_after_the_person_accepted_it() {
    let mut device = Device::new();
    let id = device.connect();
    assert_eq!(device.ask(id, 1, "signal.send", send_signal()), []);
    assert_eq!(device.replies(id)[0].1["code"], "NOT_PAIRED");

    let did = device.ask(id, 2, "pair", json!({ "program": "claude", "code": 1234 }));
    assert_eq!(did, [Did::Ask("claude".into(), Some(1234))]);
    // Asking is not enough, and neither is asking twice.
    device.ask(id, 3, "signal.send", send_signal());
    device.ask(id, 4, "pair", json!({ "program": "claude" }));
    let replies = device.replies(id);
    assert_eq!((&replies[0].1["code"], &replies[1].1["code"]), (&json!("NOT_PAIRED"), &json!("BUSY")));

    device.link.decide(Decision::Yes(TOKEN));
    device.settle();
    assert_eq!(device.replies(id)[0].0, 2);
    assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(1)]);

    // It comes back with what it was given, and nobody is asked again.
    device.link.close(id);
    for (token, is_paired) in [("BwcHBwcHBwcHBwcHBwcHBw==", true), ("BwcHBwcHBwcHBwcHBwcHCA==", false), ("", false)] {
        let id = device.connect();
        device.ask(id, 1, "hello", json!({ "program": "claude", "token": token }));
        assert_eq!(device.replies(id)[0].1["is_paired"], is_paired, "{token}");
        device.link.close(id);
    }
}

#[test]
fn a_no_is_final_until_the_person_opens_the_door_again() {
    let mut device = Device::new();
    let id = device.connect();
    device.ask(id, 1, "pair", json!({ "program": "claude" }));
    device.link.decide(Decision::No);
    assert_eq!(device.settle(), []);
    device.link.close(id);

    let id = device.connect();
    assert_eq!(device.ask(id, 2, "pair", json!({ "program": "another" })), []);
    assert_eq!(device.replies(id)[0].1["code"], "REFUSED");
    device.link.ask_again(ActorWay::Usb);
    assert_eq!(device.ask(id, 3, "pair", json!({ "program": "claude" })), [Did::Ask("claude".into(), Some(0))]);
}

#[test]
fn a_yes_that_comes_too_late_pairs_nobody() {
    let mut device = Device::new();
    let id = device.connect();
    device.ask(id, 1, "pair", json!({ "program": "claude" }));
    assert_eq!(device.wait(), [Did::AskNoMore]);
    device.link.decide(Decision::Yes(TOKEN));
    assert_eq!(device.replies(id)[0].1["code"], "NOT_ANSWERED");

    // The one that asked is gone, and another is in its place.
    device.ask(id, 2, "pair", json!({ "program": "claude" }));
    device.link.close(id);
    let id = device.connect();
    assert_eq!(device.settle(), [Did::AskNoMore]);
    device.link.decide(Decision::Yes(TOKEN));
    device.settle();
    assert_eq!(device.replies(id), []);
    assert!(device.link.pairings().iter().all(Option::is_none));
}

#[test]
fn an_old_program_waits_for_the_person_and_then_goes_on() {
    let mut device = Device::new();
    let id = device.connect();
    // What it needs to know which device this is comes before any question.
    let did = device.send(id, old(1, Content::SystemDeviceInfoRequest(system::DeviceInfoRequest {})));
    device.done(&did);
    let info = device.received(id);
    let Some(Content::SystemDeviceInfoResponse(first)) = &info[0].content else { panic!("{info:?}") };
    assert_eq!(first.key, "oxiflipper_protocol");

    assert_eq!(device.send(id, delete(2, "/ext/a")), [Did::Ask(String::new(), None)]);
    assert_eq!(device.received(id), []);
    device.link.decide(Decision::Yes(TOKEN));
    let did = device.settle();
    device.done(&did);
    assert_eq!(device.statuses(id), [(2, Status::Ok)]);
    // A yes to whoever is on the cable is no pairing.
    device.ask(id, 3, "signal.send", send_signal());
    assert_eq!(device.replies(id)[0].1["code"], "NOT_PAIRED");

    device.link.ask_again(ActorWay::Usb);
    device.send(id, delete(4, "/ext/a"));
    device.link.decide(Decision::No);
    assert_eq!(device.settle(), []);
    device.send(id, delete(5, "/ext/a"));
    assert_eq!(device.statuses(id), [(4, Status::ErrorStorageDenied), (5, Status::ErrorStorageDenied)]);
}

#[test]
fn back_stops_a_job_and_its_program_until_the_person_lets_it_go_on() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    assert_eq!(device.link.acting().map(|who| who.program.as_str().to_owned()), Some("claude".into()));
    assert!(device.link.stop());
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, JobFound::Unknown);
    device.ask(id, 3, "job.get", json!({ "job": 1 }));
    let job = &device.replies(id)[1].1;
    assert_eq!((&job["state"], &job["problem"]["code"]), (&json!("STOPPED"), &json!("STOPPED_BY_PERSON")));

    // An agent in a loop does not get around it, and neither does a new connection.
    device.link.close(id);
    let id = device.connect();
    device.ask(id, 1, "hello", json!({ "program": "claude", "token": "BwcHBwcHBwcHBwcHBwcHBw==" }));
    assert_eq!(device.ask(id, 2, "signal.send", send_signal()), []);
    device.send(id, delete(3, "/ext/a"));
    let said = device.received(id);
    assert_eq!(said[2].command_status(), Status::ErrorStorageDenied);
    // It can still look at what happened.
    assert!(matches!(device.ask(id, 4, "screen.look", json!({}))[..], [Did::Do(_)]));

    device.link.let_go_on();
    assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(2)]);
}

#[test]
fn back_is_a_key_like_any_other_when_nobody_acts() {
    let mut device = Device::new();
    let id = device.paired();
    assert!(!device.link.stop());
    let did = device.send(id, delete(2, "/ext/a"));
    device.done(&did);
    // What was over at once is still seen for a moment.
    device.now += 1_000;
    device.settle();
    assert!(device.link.acting().is_some());
    assert_eq!(device.wait(), []);
    assert!(device.link.acting().is_none() && !device.link.stop());
}

#[test]
fn back_stops_a_file_that_is_being_written() {
    let mut device = Device::new();
    let id = device.paired();
    let did = device.send(id, write(2, true));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    device.link.go_on(ticket);
    // The program is slow, and its file is still open.
    device.now += 60_000;
    device.settle();
    assert!(device.link.stop());
    assert_eq!(device.send(id, write(2, true)), [Did::Abandon(ticket)]);
    assert_eq!(device.send(id, write(2, false)), []);
    assert_eq!(device.statuses(id), [(2, Status::ErrorStorageDenied)]);
}

#[test]
fn a_stop_does_not_wait_for_what_runs() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "tag.read", json!({}));
    let read = old(3, Content::StorageReadRequest(storage::ReadRequest { path: "/ext/a".into() }));
    let did = device.send(id, read);
    assert!(matches!(did[..], [Did::Do(_)]));
    let look = device.ask(id, 4, "screen.look", json!({}));
    assert_eq!(device.ask(id, 5, "job.stop", json!({ "job": 1 })), [Did::Stop(1)]);
    let replies = device.replies(id);
    assert_eq!((replies[1].0, &replies[1].1["state"]), (5, &json!("STOPPING")));

    // Its end came by itself before the stop was heard.
    let found = TagReadResult { kind: "ntag213", read: 45, total: 45, ..Default::default() };
    device.link.end(1, End::Done, JobFound::TagRead(found));
    device.ask(id, 6, "job.get", json!({ "job": 1 }));
    let job = &device.replies(id)[0].1;
    assert_eq!((&job["state"], &job["found"]["tag_read"]["kind"]), (&json!("DONE"), &json!("ntag213")));

    // The two that ran are still good, in any order.
    let [Did::Do(look)] = look[..] else { panic!("{look:?}") };
    assert_eq!(device.link.reply(look, Reply::ScreenLook(Default::default())), Ok(()));
    assert_eq!(device.link.reply(look, Reply::ScreenLook(Default::default())), Err(NotSaid::Gone));
    device.done(&did);
}

#[test]
fn a_link_that_drops_stops_what_it_sends_and_not_what_it_reads() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    device.link.close(id);
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, JobFound::Unknown);

    let hello = json!({ "program": "claude", "token": "BwcHBwcHBwcHBwcHBwcHBw==" });
    let id = device.connect();
    device.ask(id, 1, "hello", hello.clone());
    device.ask(id, 2, "tag.read", json!({}));
    device.link.close(id);
    assert_eq!(device.settle(), []);
    device.link.end(2, End::Done, JobFound::TagRead(TagReadResult { id: "04A1B2C3", ..Default::default() }));

    let id = device.connect();
    device.ask(id, 1, "hello", hello);
    device.ask(id, 2, "job.get", json!({ "job": 1 }));
    device.ask(id, 3, "job.get", json!({ "job": 2 }));
    let replies = device.replies(id);
    assert_eq!(replies[1].1["problem"]["code"], "LINK_LOST");
    assert_eq!(replies[2].1["found"]["tag_read"]["id"], "04A1B2C3");
}

#[test]
fn a_device_that_locks_stops_the_job_and_hears_no_more() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "tag.read", json!({}));
    device.link.set_locked(true);
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, JobFound::Unknown);
    device.ask(id, 3, "screen.look", json!({}));
    device.ask(id, 4, "hello", json!({ "program": "claude", "token": "BwcHBwcHBwcHBwcHBwcHBw==" }));
    let replies = device.replies(id);
    assert_eq!(replies[1].1["code"], "LOCKED");
    assert_eq!(replies[2].1, json!({ "version": 1, "is_paired": true, "is_locked": true }));
    assert_eq!(device.link.open(ActorWay::Bluetooth, ASKS), None);

    device.link.set_locked(false);
    assert!(matches!(device.ask(id, 5, "screen.look", json!({}))[..], [Did::Do(_)]));
}

#[test]
fn one_job_at_a_time_and_none_forever() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "tag.read", json!({}));
    assert_eq!(device.ask(id, 3, "signal.send", send_signal()), []);
    let busy = &device.replies(id)[1].1;
    assert_eq!((&busy["code"], &busy["job"]), (&json!("BUSY"), &json!(1)));

    assert_eq!(device.wait(), [Did::Stop(1)]);
    // It gets to a clean end first, so the next one still waits.
    assert_eq!(device.ask(id, 4, "signal.send", send_signal()), []);
    device.link.end(1, End::Stopped, JobFound::Unknown);
    assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(2)]);
    device.ask(id, 6, "job.get", json!({ "job": 1 }));
    assert_eq!(device.replies(id)[2].1["problem"]["code"], "TOO_LONG");
}

#[test]
fn a_slow_program_gets_the_last_event_of_each_thing() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "events.follow", json!({}));
    device.received(id);
    for revision in 1..=9 {
        device.link.screen_changed(revision);
    }
    device.ask(id, 3, "tag.read", json!({}));
    for done in 1..=16 {
        device.link.progress(1, done, 16);
    }
    device.link.card_changed(true);
    let events = device.events(id);
    let numbers: Vec<_> = events.iter().map(|event| event.number).collect();
    assert!(numbers.is_sorted() && events.iter().all(|event| !event.is_after_loss), "{events:?}");
    let last = |of: fn(&event::What) -> bool| events.iter().filter_map(|event| event.what.clone()).rfind(of);
    let screen = last(|what| matches!(what, event::What::Screen(_)));
    assert_eq!(screen, Some(event::What::Screen(event::ScreenChanged { revision: 9 })));
    let Some(event::What::Job(job)) = last(|what| matches!(what, event::What::Job(_))) else { panic!("no job") };
    assert_eq!((job.done, job.total), (16, 16));
    assert_eq!(device.events(id), []);

    // So many jobs came and went that some are forgotten, and it hears that it missed them.
    device.ask(id, 4, "events.leave", json!({}));
    device.link.end(1, End::Done, JobFound::Unknown);
    for job in 2..=6 {
        assert_eq!(device.ask(id, 10 + job, "tag.read", json!({})), [Did::Start(job)]);
        device.link.end(job, End::Done, JobFound::Unknown);
        device.received(id);
    }
    device.ask(id, 20, "events.follow", json!({ "after": numbers.last() }));
    let events = device.events(id);
    let losses: Vec<_> = events.iter().map(|event| event.is_after_loss).collect();
    assert_eq!(losses, [true, false, false, false]);
}

#[test]
fn a_file_in_parts_is_answered_once() {
    let mut device = Device::new();
    let id = device.paired();
    let first = device.send(id, write(2, true));
    let [Did::Do(ticket)] = first[..] else { panic!("{first:?}") };
    // The next part waits until this one is on the card.
    let part = write(2, true).encode_length_delimited_to_vec();
    assert_eq!(device.link.feed(id, &part), part.len());
    assert_eq!(device.settle(), []);
    device.link.go_on(ticket);
    assert_eq!(device.settle(), [Did::Do(ticket)]);
    device.link.go_on(ticket);
    // What is not about files does not disturb it.
    device.send(id, old(3, Content::SystemPingRequest(system::PingRequest { data: vec![1] })));
    let last = device.send(id, write(2, false));
    assert_eq!(last, [Did::Do(ticket)]);
    device.done(&last);
    assert_eq!(device.statuses(id), [(3, Status::Ok), (2, Status::Ok)]);

    // It fails halfway, and the parts that still come are of no use.
    let did = device.send(id, write(4, true));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    let full = CommandStatus::ErrorStorageInternal;
    assert_eq!(device.link.say(ticket, full, SaidMainContent::Empty, false), Ok(()));
    assert_eq!([device.send(id, write(4, true)), device.send(id, write(4, false))], [vec![], vec![]]);
    assert_eq!(device.statuses(id), [(4, Status::ErrorStorageInternal)]);
    // The same number is free again.
    assert!(matches!(device.send(id, write(4, false))[..], [Did::Do(_)]));
}

#[test]
fn a_file_that_is_left_halfway_is_closed_before_the_next_thing() {
    let mut device = Device::new();
    let id = device.paired();
    let did = device.send(id, write(2, true));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    device.link.go_on(ticket);
    let did = device.send(id, delete(3, "/ext/b"));
    assert_eq!(did[0], Did::Abandon(ticket));
    device.done(&did[1..]);
    assert_eq!(device.statuses(id), [(2, Status::ErrorContinuousCommandInterrupted), (3, Status::Ok)]);

    let did = device.send(id, write(4, true));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    device.link.close(id);
    assert_eq!(device.settle(), [Did::Abandon(ticket)]);
    assert_eq!(device.link.say(ticket, CommandStatus::Ok, SaidMainContent::Empty, false), Err(NotSaid::Gone));
}

#[test]
fn a_key_that_a_program_held_is_let_go() {
    let mut device = Device::new();
    let id = device.paired();
    for (command_id, key, kind) in [(2, 0, 0), (3, 4, 0), (4, 0, 1)] {
        let event = pb_gui::SendInputEventRequest { key, r#type: kind };
        let did = device.send(id, old(command_id, Content::GuiSendInputEventRequest(event)));
        device.done(&did);
    }
    device.link.close(id);
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
}

#[test]
fn an_answer_that_does_not_fit_comes_after_what_waits() {
    let mut device = Device::new();
    let id = device.paired();
    let read = old(2, Content::StorageReadRequest(storage::ReadRequest { path: "/ext/a".into() }));
    let did = device.send(id, read);
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    let data = [b'x'; 512];
    let mut said = 0;
    let mut received = Vec::new();
    while said < 5 {
        let file = oxiflipper_protocol::storage::File { data: &data, ..Default::default() };
        let part = oxiflipper_protocol::storage::ReadResponse { file: Some(file) };
        match device.link.say(ticket, CommandStatus::Ok, SaidMainContent::StorageReadResponse(part), said < 4) {
            Ok(()) => said += 1,
            Err(NotSaid::Full) => received.extend(device.received(id)),
            Err(NotSaid::Gone) => panic!("it was not answered yet"),
        }
    }
    received.extend(device.received(id));
    assert_eq!(received.iter().map(|main| main.has_next).collect::<Vec<_>>(), [true, true, true, true, false]);
}

#[test]
fn old_requests_are_done_in_their_order() {
    let mut device = Device::new();
    let id = device.paired();
    let first = device.send(id, delete(2, "/ext/a"));
    assert_eq!(device.send(id, delete(3, "/ext/b")), []);
    device.done(&first);
    let second = device.settle();
    device.done(&second);
    assert_eq!(device.statuses(id), [(2, Status::Ok), (3, Status::Ok)]);
}

#[test]
fn a_message_that_is_not_understood_ends_nothing_and_one_that_is_none_ends_the_session() {
    let mut device = Device::new();
    let id = device.paired();
    let long = old(2, Content::SystemPingRequest(system::PingRequest { data: vec![0; 5000] }));
    device.send(id, long);
    // A content that nobody has, a message that only a device says, an area that is not there, and a key that is none.
    device.send_bytes(id, &[5, 0x08, 3, 0xA2, 0x1F, 0]);
    device.send(id, old(4, Content::SystemPingResponse(system::PingResponse { data: vec![] })));
    device.send(id, old(5, Content::SystemFactoryResetRequest(system::FactoryResetRequest {})));
    let event = pb_gui::SendInputEventRequest { key: 6, r#type: 0 };
    device.send(id, old(6, Content::GuiSendInputEventRequest(event)));
    let unknown = Status::ErrorNotImplemented;
    let expected = [
        (2, Status::ErrorInvalidParameters),
        (3, unknown),
        (4, unknown),
        (5, unknown),
        (6, Status::ErrorInvalidParameters),
    ];
    assert_eq!(device.statuses(id), expected);
    // The same for ours: an operation of a newer program.
    device.send_bytes(id, &[10, 0x08, 7, 0xE2, 0x12, 5, 0x0A, 3, 0x9A, 0x06, 0]);
    assert_eq!(device.replies(id), [(7, json!({ "code": "UNSUPPORTED", "retry": "NEVER", "job": 0 }))]);

    // Its answer goes out first, and nothing more is heard.
    assert_eq!(device.send_bytes(id, &[3, 0x2A, 9, 0]), []);
    assert_eq!(device.send(id, delete(8, "/ext/a")), []);
    let mut room = [0; 64];
    let length = device.link.take(id, &mut room);
    let said = Main::decode_length_delimited(&room[..length]).expect("a message");
    assert_eq!((said.command_id, said.command_status()), (0, Status::ErrorDecode));
    assert_eq!(device.settle(), [Did::Close(id)]);
}

#[test]
fn the_record_has_what_was_done_and_not_what_was_read() {
    let mut device = Device::new();
    let id = device.paired();
    for command_id in 2..=4 {
        let did = device.send(id, delete(command_id, "/ext/a"));
        device.done(&did);
        device.now += 10;
    }
    let did = device.send(id, old(5, Content::StorageReadRequest(storage::ReadRequest { path: "/ext/b".into() })));
    device.done(&did);
    device.ask(id, 6, "signal.send", json!({ "path": format!("/ext/subghz/{}gate.sub", "deep/".repeat(20)) }));
    device.link.end(1, End::Failed(ProblemCode::NotFound), JobFound::Unknown);
    device.received(id);
    device.ask(id, 7, "history.read", json!({}));
    let page = &device.replies(id)[0].1;
    let entries = page["entries"].as_array().expect("a list");
    assert_eq!(entries.len(), 2);
    assert_eq!((&entries[0]["operation"], &entries[0]["problem"]), (&json!("signal.send"), &json!("NOT_FOUND")));
    let target = entries[0]["target"].as_str().expect("a text");
    assert!(target.len() == 48 && target.ends_with("deep/gate.sub"), "{target}");
    assert_eq!(entries[0]["by"], json!({ "way": "USB", "program": "claude" }));
    assert_eq!((&entries[1]["target"], &entries[1]["times"]), (&json!("/ext/a"), &json!(3)));
    assert_eq!(entries[1]["ago_ms"], 10);

    // The oldest ones make room, and a page says whether there are more.
    for command_id in 10..30 {
        let did = device.send(id, delete(command_id, &format!("/ext/{command_id}")));
        device.done(&did);
        device.received(id);
    }
    device.ask(id, 30, "history.read", json!({}));
    let first = device.replies(id).remove(0).1;
    assert_eq!((first["entries"][0]["target"].as_str(), first["has_more"].as_bool()), (Some("/ext/29"), Some(true)));
    device.ask(id, 31, "history.read", json!({ "before": first["entries"][5]["number"] }));
    let second = device.replies(id).remove(0).1;
    assert_eq!((second["entries"][0]["target"].as_str(), second["has_more"].as_bool()), (Some("/ext/23"), Some(false)));
}

#[test]
fn a_picture_goes_out_only_when_nothing_else_waits() {
    let mut device = Device::new();
    let id = device.paired();
    device.send(id, old(2, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
    assert!(!device.link.wants_picture());
    device.received(id);
    // The one that is there now comes at once.
    assert!(device.link.wants_picture());
    let data = [0; 1024];
    device.link.show_picture(ScreenFrame { data: &data, ..Default::default() });
    device.link.drawn();
    device.link.drawn();
    assert!(!device.link.wants_picture());
    assert_eq!(device.received(id).len(), 1);
    assert!(device.link.wants_picture());
    device.link.show_picture(ScreenFrame { data: &data, ..Default::default() });
    device.received(id);
    assert!(!device.link.wants_picture());
}

#[test]
fn a_status_says_what_the_link_knows() {
    let mut device = Device::new();
    let id = device.connect();
    let did = device.ask(id, 1, "status", json!({}));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    device.link.set_locked(true);
    assert_eq!(
        device.link.reply(ticket, Reply::Status(StatusResult { battery_percent: 87, ..Default::default() })),
        Ok(())
    );
    let status = &device.replies(id)[0].1;
    assert_eq!((&status["battery_percent"], &status["is_locked"]), (&json!(87), &json!(true)));
    let did = device.ask(id, 2, "status", json!({}));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    let problem = Problem { code: ProblemCode::Failed, ..Default::default() };
    assert_eq!(device.link.reply(ticket, Reply::Problem(problem)), Ok(()));
}
