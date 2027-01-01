// SPDX-License-Identifier: GPL-3.0-only

//! What happens when things come in an order that nobody planned. The other end is the crate that a computer uses, so
//! both sides of the protocol are tried against each other.

use oxiflipper_client::{
    oxi::{Event, Message as Ours, event, message::Body},
    pb::{CommandStatus as Status, Empty, Main, main::Content},
    pb_app, pb_desktop, pb_gui, pb_storage as storage, pb_system as system, result,
};
use oxiflipper_link::{
    Area, Areas, Decision, End, MOST_PAIRINGS, Manners, NotSaid, PICTURE, SessionId, Ticket,
    typed::{Link, Order},
};
use oxiflipper_protocol::{
    Everyone, Written,
    app::AppState,
    gui::{InputKey, InputType, ScreenFrame},
    oxi::{ActorWay, Effect, JobFound, Problem, ProblemCode, Reply, StatusResult, TagReadResult},
    pb::{CommandStatus, SaidMainContent},
};
use prost::Message as _;
use serde_json::{Value, json};

const TOKEN: [u8; 16] = [7; 16];
/// How long a program that Back stopped can only read.
const REFUSED_FOR: u64 = 10_000;
const ASKS: Manners = Manners { asks: true, works_locked: false };
/// The person set that nobody is asked.
const LETS_IN: Manners = Manners { asks: false, works_locked: false };
const AREAS: Areas = Areas::NONE
    .with(Area::Device)
    .with(Area::Storage)
    .with(Area::Keys)
    .with(Area::Mirror)
    .with(Area::Display)
    .with(Area::Apps)
    .with(Area::Screen)
    .with(Area::Tags)
    .with(Area::Signals)
    .with(Area::Diagnostics)
    .with(Area::Format)
    .with(Area::Lock);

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
    LeaveApp,
    Draw,
    EndDisplay,
    Close(SessionId),
}

struct Device {
    link: Link<'static, 2>,
    now: u64,
    /// The number of the last question.
    question: u32,
}

impl Device {
    fn new() -> Self {
        let room = Box::leak(Box::default());
        Self { link: Link::new(room, AREAS, [None; MOST_PAIRINGS], 7), now: 1_000, question: 0 }
    }

    fn connect(&mut self) -> SessionId {
        self.link.open(ActorWay::Usb, ASKS).expect("a free place")
    }

    /// One with a program that was paired, with nothing left to say or to do.
    fn paired(&mut self) -> SessionId {
        self.paired_as("claude", TOKEN, ASKS)
    }

    fn paired_as(&mut self, program: &str, token: [u8; 16], manners: Manners) -> SessionId {
        let id = self.link.open(ActorWay::Usb, manners).expect("a free place");
        self.ask(id, 1, "pair", json!({ "program": program }));
        self.decide(Decision::Yes(token));
        self.settle();
        assert!(self.replies(id)[0].1["token"].is_string());
        id
    }

    /// Does what the program asks for, without a problem.
    fn does(&mut self, id: SessionId, main: Main) {
        let did = self.send(id, main);
        self.done(&did);
    }

    /// The first part of a file is on the card, and the next one can come.
    fn starts_file(&mut self, id: SessionId, command_id: u32) -> Ticket {
        let did = self.send(id, write(command_id, true));
        let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
        self.link.go_on(ticket);
        ticket
    }

    fn decide(&mut self, decision: Decision) {
        self.link.decide(self.question, decision);
    }

    /// The person presses Back. False when it is a key like any other.
    fn back(&mut self) -> bool {
        self.link.stop(self.now)
    }

    /// Back was long ago, and the program was told so when it tried once more.
    fn forgets_back(&mut self, id: SessionId) {
        self.now += REFUSED_FOR;
        assert_eq!(self.send(id, delete(90, "/ext/a")), []);
        assert_eq!(why(&self.received(id)), [(90, "STOPPED_BY_PERSON".into(), 0)]);
    }

    fn acting(&self) -> Option<String> {
        self.link.acting().map(|who| who.program.as_str().into())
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
                Order::Stop { job, .. } => Did::Stop(job),
                Order::Abandon(ticket) => Did::Abandon(ticket),
                Order::Ask(question) => {
                    self.question = question.number;
                    Did::Ask(question.who.program.as_str().into(), question.code)
                }
                Order::AskNoMore => Did::AskNoMore,
                Order::Release(key) => Did::Release(key),
                Order::Close(id) => Did::Close(id),
                Order::LeaveApp => Did::LeaveApp,
                Order::Draw(_) => Did::Draw,
                Order::EndDisplay => Did::EndDisplay,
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

/// The problems in what a program got, to its old messages too: the `command_id`, the code and how long it is refused.
fn why(received: &[Main]) -> Vec<(u32, String, u64)> {
    let problem = |main: &Main| {
        let Some(Content::Oxi(Ours { body: Some(Body::Reply(reply)) })) = &main.content else { return None };
        let said = result(reply);
        let code = said["code"].as_str()?.to_owned();
        Some((main.command_id, code, said["again_after_ms"].as_u64()?))
    };
    received.iter().filter_map(problem).collect()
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

fn key(command_id: u32, key: i32, kind: i32) -> Main {
    let event = pb_gui::SendInputEventRequest { key, r#type: kind };
    old(command_id, Content::GuiSendInputEventRequest(event))
}

fn display(command_id: u32) -> Main {
    let asked = pb_gui::StartVirtualDisplayRequest { send_input: true, ..Default::default() };
    old(command_id, Content::GuiStartVirtualDisplayRequest(asked))
}

fn picture(command_id: u32) -> Main {
    picture_of(command_id, PICTURE)
}

fn picture_of(command_id: u32, size: usize) -> Main {
    old(command_id, Content::GuiScreenFrame(pb_gui::ScreenFrame { data: vec![0; size], ..Default::default() }))
}

fn start_app(command_id: u32) -> Main {
    let asked = pb_app::StartRequest { name: "Sub-GHz".into(), args: "RPC".into() };
    old(command_id, Content::AppStartRequest(asked))
}

/// With the secret that it got when it was paired.
fn claude() -> Value {
    json!({ "program": "claude", "token": "BwcHBwcHBwcHBwcHBwcHBw==" })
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

    device.decide(Decision::Yes(TOKEN));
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
    device.decide(Decision::No);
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
    device.decide(Decision::Yes(TOKEN));
    assert_eq!(device.replies(id)[0].1["code"], "NOT_ANSWERED");

    // The yes was to the question before this one.
    let first = device.question;
    device.ask(id, 2, "pair", json!({ "program": "claude" }));
    device.link.decide(first, Decision::Yes(TOKEN));
    assert_eq!(device.settle(), []);
    assert_eq!(device.replies(id), []);

    // The one that asked is gone, and another is in its place.
    device.link.close(id);
    let id = device.connect();
    assert_eq!(device.settle(), [Did::AskNoMore]);
    device.decide(Decision::Yes(TOKEN));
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
    device.decide(Decision::Yes(TOKEN));
    let did = device.settle();
    device.done(&did);
    assert_eq!(device.statuses(id), [(2, Status::Ok)]);
    // A yes to whoever is on the cable is no pairing.
    device.ask(id, 3, "signal.send", send_signal());
    assert_eq!(device.replies(id)[0].1["code"], "NOT_PAIRED");

    device.send(id, old(9, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
    device.received(id);
    assert!(device.link.wants_picture());
    device.link.ask_again(ActorWay::Usb);
    device.send(id, delete(4, "/ext/a"));
    device.decide(Decision::No);
    assert_eq!(device.settle(), []);
    device.send(id, delete(5, "/ext/a"));
    assert_eq!(device.statuses(id), [(4, Status::ErrorStorageDenied), (5, Status::ErrorStorageDenied)]);
    // A no also ends what the yes before it gave.
    assert!(!device.link.wants_picture());

    // Nobody answered, so it is refused until the person opens the door again.
    device.link.ask_again(ActorWay::Usb);
    device.send(id, delete(6, "/ext/a"));
    assert_eq!(device.wait(), [Did::AskNoMore]);
    assert_eq!(device.send(id, delete(7, "/ext/a")), []);
    device.link.ask_again(ActorWay::Usb);
    assert_eq!(device.send(id, delete(8, "/ext/a")), [Did::Ask(String::new(), None)]);
}

#[test]
fn back_stops_a_job_and_its_program_for_a_while() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    assert_eq!(device.acting(), Some("claude".into()));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, Written::default());
    device.now += 1_000;
    device.ask(id, 3, "job.get", json!({ "job": 1 }));
    let job = &device.replies(id)[1].1;
    let problem = json!({ "code": "STOPPED_BY_PERSON", "retry": "AFTER_CHANGE", "job": 0, "again_after_ms": 9_000, "missing_kb": 0, "about": "NOTHING", "subject": "" });
    assert_eq!((&job["state"], &job["problem"]), (&json!("STOPPED"), &problem));

    // It is refused for the rest of the time, by either kind of message, and can still look at what happened.
    device.ask(id, 4, "signal.send", send_signal());
    device.now += 8_999;
    device.send(id, delete(5, "/ext/a"));
    assert!(matches!(device.ask(id, 6, "screen.look", json!({}))[..], [Did::Do(_)]));
    let received = device.received(id);
    assert_eq!(received[1].command_status(), Status::ErrorStorageDenied);
    let stopped = |command_id, left| (command_id, "STOPPED_BY_PERSON".to_owned(), left);
    assert_eq!(why(&received), [stopped(4, 9_000), stopped(5, 1)]);

    // It knows by now, so it is free as soon as the time is over.
    device.now += 1;
    assert_eq!(device.ask(id, 7, "signal.send", send_signal()), [Did::Start(2)]);
}

#[test]
fn a_program_hears_of_back_however_late_it_comes() {
    for (drops, reads) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut device = Device::new();
        let mut id = device.paired();
        device.does(id, delete(2, "/ext/a"));
        // It is between two requests.
        device.now += 1_000;
        assert!(device.back());
        assert_eq!(device.settle(), []);
        if drops {
            device.link.close(id);
            id = device.connect();
            device.ask(id, 3, "hello", claude());
        }
        device.now += 3_600_000;
        if reads {
            assert!(matches!(device.ask(id, 4, "screen.look", json!({}))[..], [Did::Do(_)]));
        }
        device.received(id);
        assert_eq!(device.ask(id, 5, "signal.send", send_signal()), []);
        assert_eq!(why(&device.received(id)), [(5, "STOPPED_BY_PERSON".into(), 0)]);
        assert_eq!(device.ask(id, 6, "signal.send", send_signal()), [Did::Start(1)]);
    }
}

#[test]
fn back_once_more_starts_the_time_again() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "tag.read", json!({}));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Stop(1)]);
    // Its job takes long to end. There is nothing more to stop, so the key is the person's.
    device.now += 9_000;
    device.settle();
    assert!(!device.back());
    device.link.end(1, End::Stopped, Written::default());
    device.now += 9_000;
    device.ask(id, 3, "signal.send", send_signal());
    // It tried a moment ago.
    device.now += 500;
    assert!(!device.back());
    device.now += 9_999;
    device.ask(id, 4, "signal.send", send_signal());
    let left: Vec<_> = why(&device.received(id)).into_iter().map(|(_, _, left)| left).collect();
    assert_eq!(left, [1_000, 1]);

    // One that rests is left alone, whatever the person does with the key.
    device.now += 5_000;
    assert!(!device.back());
    assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(2)]);
}

#[test]
fn a_program_that_listens_hears_of_back_at_once_and_no_other_one_does() {
    let mut device = Device::new();
    let claude = device.paired();
    let codex = device.paired_as("codex", [8; 16], ASKS);
    for id in [claude, codex] {
        device.ask(id, 2, "events.follow", json!({}));
        device.received(id);
    }
    device.does(claude, key(3, 4, 0));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
    let stopped = event::What::Stopped(event::Stopped { again_after_ms: 10_000 });
    let whats = |events: Vec<Event>| events.into_iter().filter_map(|event| event.what).collect::<Vec<_>>();
    assert_eq!(whats(device.events(claude)), [stopped]);
    assert_eq!(whats(device.events(codex)), []);
    assert_eq!(device.ask(codex, 4, "tag.read", json!({})), [Did::Start(1)]);
}

#[test]
fn why_a_job_ended_is_not_told_to_another_program_as_its_own() {
    type Ends = fn(&mut Device);
    let ways: [(Ends, &str, &str); 2] = [
        (|device| assert!(device.back()), "STOPPED_BY_PERSON", "OTHER_STOPPED"),
        (
            |device| {
                let first = device.link.pairings()[0].expect("a pairing").program;
                device.link.forget(&first);
            },
            "NOT_PAIRED",
            "OTHER_NOT_PAIRED",
        ),
    ];
    for (end, own, other) in ways {
        let mut device = Device::new();
        // It may go on reading as one that nobody paired.
        let claude = device.paired_as("claude", TOKEN, LETS_IN);
        let codex = device.paired_as("codex", [8; 16], ASKS);
        device.ask(codex, 2, "events.follow", json!({}));
        assert_eq!(device.ask(claude, 2, "tag.read", json!({})), [Did::Start(1)]);
        end(&mut device);
        assert_eq!(device.settle(), [Did::Stop(1)]);
        device.link.end(1, End::Stopped, Written::default());
        let events = device.events(codex).into_iter().map(|event| event.what);
        let codes: Vec<_> = events
            .map(|what| match what {
                Some(event::What::Job(job)) => job.problem.unwrap_or_default().code().as_str_name(),
                what => panic!("{what:?}"),
            })
            .collect();
        assert_eq!(codes.last(), Some(&other));
        device.received(claude);
        let refused_for = if own == "STOPPED_BY_PERSON" { REFUSED_FOR } else { 0 };
        for (id, code, left) in [(claude, own, refused_for), (codex, other, 0)] {
            device.ask(id, 3, "job.get", json!({ "job": 1 }));
            let said = &device.replies(id)[0].1;
            assert_eq!(said["by"]["program"], "claude");
            assert_eq!((&said["problem"]["code"], &said["problem"]["again_after_ms"]), (&json!(code), &json!(left)));
        }
    }
}

#[test]
fn a_job_from_before_the_name_is_of_the_program_that_said_it() {
    let mut device = Device::new();
    let id = device.paired_as("claude", TOKEN, LETS_IN);
    device.link.close(id);
    let id = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
    device.ask(id, 1, "tag.read", json!({}));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, Written::default());
    device.ask(id, 2, "hello", claude());
    device.received(id);
    device.ask(id, 3, "job.get", json!({ "job": 1 }));
    assert_eq!(device.replies(id)[0].1["problem"]["code"], "STOPPED_BY_PERSON");
}

#[test]
fn back_is_a_key_like_any_other_when_nobody_acts() {
    let mut device = Device::new();
    let id = device.paired();
    assert!(!device.back());
    let did = device.send(id, delete(2, "/ext/a"));
    device.done(&did);
    // What was over at once is still seen for a moment.
    device.now += 1_000;
    device.settle();
    assert!(device.link.acting().is_some());
    assert_eq!(device.wait(), []);
    assert!(device.link.acting().is_none() && !device.back());
}

#[test]
fn back_stops_a_file_that_is_being_written() {
    let mut device = Device::new();
    let id = device.paired();
    let ticket = device.starts_file(id, 2);
    // The program is slow, and its file is still open.
    device.now += 60_000;
    device.settle();
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Abandon(ticket)]);
    assert_eq!(device.statuses(id), [(2, Status::ErrorStorageDenied)]);
    // What still comes is of the file that was closed, also when the time is over, and it is no new try.
    device.now += REFUSED_FOR;
    assert_eq!([device.send(id, write(2, true)), device.send(id, write(2, false))], [vec![], vec![]]);
    assert_eq!(device.statuses(id), []);
    device.forgets_back(id);
    assert!(matches!(device.send(id, write(2, false))[..], [Did::Do(_)]));
}

#[test]
fn back_takes_what_a_program_holds() {
    let mut device = Device::new();
    let id = device.paired();
    device.does(id, key(2, 4, 0));
    device.does(id, display(3));
    assert_eq!(device.send(id, picture(4)), [Did::Draw]);
    device.received(id);
    // Both were answered long ago, and still go on.
    device.now += 60_000;
    device.settle();
    assert_eq!(device.acting(), Some("claude".into()));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok), Did::EndDisplay]);
    assert_eq!(device.link.key(InputKey::Back, InputType::Short), Ok(false));
    assert_eq!([device.send(id, picture(5)), device.send(id, key(6, 4, 0))], [vec![], vec![]]);
    assert_eq!(device.statuses(id), [(6, Status::ErrorBusy)]);
    assert!(device.link.acting().is_none() && !device.back());

    // A key that could not be pressed is not held, and goes up if another program had it.
    device.forgets_back(id);
    let did = device.send(id, key(7, 4, 0));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    assert_eq!(device.link.say(ticket, CommandStatus::Error, SaidMainContent::Empty, false), Ok(()));
    device.now += 60_000;
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
    assert!(device.link.acting().is_none());
}

#[test]
fn a_pairing_that_is_taken_back_ends_what_the_program_does() {
    let mut device = Device::new();
    let id = device.paired();
    let program = device.link.pairings()[0].expect("a pairing").program;
    device.does(id, key(2, 4, 0));
    let ticket = device.starts_file(id, 3);
    device.link.forget(&program);
    assert_eq!(device.settle(), [Did::Abandon(ticket), Did::Release(InputKey::Ok)]);
    assert_eq!(device.statuses(id), [(2, Status::Ok), (3, Status::ErrorStorageDenied)]);
}

#[test]
fn a_program_that_leaves_is_a_stranger_and_the_others_stay() {
    let mut device = Device::new();
    let claude = device.paired();
    let codex = device.paired_as("codex", [8; 16], ASKS);
    device.does(claude, key(2, 4, 0));
    let ticket = device.starts_file(claude, 3);
    let did = device.ask(claude, 4, "connection.leave", json!({}));
    assert_eq!(did, [Did::Abandon(ticket), Did::Release(InputKey::Ok)]);
    device.received(claude);
    device.ask(claude, 5, "tag.read", json!({}));
    device.ask(claude, 6, "connection.leave", json!({}));
    let codes: Vec<_> = device.replies(claude).into_iter().map(|(_, said)| said["code"].clone()).collect();
    assert_eq!(codes, ["NOT_PAIRED", "NOT_PAIRED"]);
    let names: Vec<_> = device.link.pairings().iter().flatten().map(|pairing| pairing.program).collect();
    assert_eq!(names.iter().map(|name| name.as_str()).collect::<Vec<_>>(), ["codex"]);
    assert_eq!(device.ask(codex, 2, "tag.read", json!({})), [Did::Start(1)]);
    let left =
        device.link.history(0).find(|entry| entry.operation() == "connection.leave").expect("it is written down");
    assert_eq!(left.who.program.as_str(), "claude");
}

#[test]
fn back_ends_what_is_being_done_and_not_what_is_read() {
    let mut device = Device::new();
    let id = device.paired();
    let did = device.send(id, delete(2, "/ext/a"));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Abandon(ticket)]);
    assert_eq!(device.link.say(ticket, CommandStatus::Ok, SaidMainContent::Empty, false), Err(NotSaid::Gone));
    assert_eq!(device.statuses(id), [(2, Status::ErrorStorageDenied)]);
    let entry = device.link.history(0).next().expect("an entry");
    assert_eq!((entry.operation(), entry.problem), ("storage.delete", ProblemCode::StoppedByPerson));

    device.forgets_back(id);
    device.does(id, delete(3, "/ext/a"));
    let did = device.send(id, old(4, Content::StorageReadRequest(storage::ReadRequest { path: "/ext/a".into() })));
    assert!(device.back());
    device.done(&did);
    assert_eq!(device.statuses(id), [(3, Status::Ok), (4, Status::Ok)]);
}

#[test]
fn each_back_stops_another_program() {
    let mut device = Device::new();
    let claude = device.paired();
    let codex = device.paired_as("codex", [8; 16], ASKS);
    device.ask(claude, 2, "tag.read", json!({}));
    let ticket = device.starts_file(codex, 2);
    assert_eq!(device.acting(), Some("claude".into()));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Stop(1)]);
    // The job takes its time to end, and that keeps nobody from the next one.
    assert_eq!(device.acting(), Some("codex".into()));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Abandon(ticket)]);
    assert_eq!(device.send(codex, write(2, false)), []);
    assert_eq!(device.statuses(codex), [(2, Status::ErrorStorageDenied)]);
    // It is seen until it is over, and there is nothing left to stop.
    device.now += 5_000;
    device.settle();
    assert_eq!(device.acting(), Some("claude".into()));
    assert!(!device.back());
    device.link.end(1, End::Stopped, Written::default());
    assert_eq!(device.acting(), None);
}

#[test]
fn one_program_writes_a_file_while_another_waits_for_a_long_answer() {
    let mut device = Device::new();
    let claude = device.paired();
    let codex = device.paired_as("codex", [8; 16], ASKS);
    assert_eq!(device.ask(claude, 2, "tag.read", json!({})), [Did::Start(1)]);
    let sum = storage::Md5sumRequest { path: "/ext/update.tar".into() };
    let sum = device.send(claude, old(3, Content::StorageMd5sumRequest(sum)));
    assert!(matches!(sum[..], [Did::Do(_)]));

    let ticket = device.starts_file(codex, 2);
    let last = device.send(codex, write(2, false));
    assert_eq!(last, [Did::Do(ticket)]);
    device.done(&last);
    assert_eq!(device.statuses(codex), [(2, Status::Ok)]);

    // Neither was in the way of the other.
    device.done(&sum);
    assert_eq!(device.statuses(claude), [(2, Status::Ok), (3, Status::Ok)]);
    device.ask(claude, 4, "job.get", json!({ "job": 1 }));
    assert_eq!(device.replies(claude)[0].1["state"], "RUNNING");
}

#[test]
fn an_app_tells_the_program_that_leads_it_how_it_is() {
    let mut device = Device::new();
    let id = device.paired();
    let did = device.send(id, start_app(2));
    device.done(&did);
    let [Did::Do(start)] = did[..] else { panic!("{did:?}") };
    assert_eq!(device.link.app_is(start, AppState::AppStarted), Ok(()));
    let long = [7; 1024];
    assert_eq!(device.link.app_says(start, &long), Ok(()));
    assert_eq!(device.link.app_says(start, &long), Err(NotSaid::Full));
    let mut received = device.received(id);
    assert_eq!(device.link.app_says(start, &long), Ok(()));
    assert_eq!(device.link.app_is(start, AppState::AppClosed), Ok(()));
    received.extend(device.received(id));
    let state = |state: pb_app::AppState| Content::AppStateResponse(pb_app::AppStateResponse { state: state.into() });
    let data = Content::AppDataExchangeRequest(pb_app::DataExchangeRequest { data: long.to_vec() });
    let expected = [
        old(2, Content::Empty(Default::default())),
        old(0, state(pb_app::AppState::AppStarted)),
        old(0, data.clone()),
        old(0, data),
        old(0, state(pb_app::AppState::AppClosed)),
    ];
    assert_eq!(received, expected);
}

#[test]
fn an_app_is_left_when_its_program_is_stopped_or_gone() {
    let mut device = Device::new();
    let id = device.paired();
    let did = device.send(id, start_app(2));
    device.done(&did);
    let [Did::Do(start)] = did[..] else { panic!("{did:?}") };
    // It is of its program from when that asked for it, and not only once it is ready.
    device.now += 60_000;
    device.settle();
    assert_eq!(device.acting(), Some("claude".into()));
    assert_eq!(device.link.app_is(start, AppState::AppStarted), Ok(()));
    // It acts for as long as the app is there, also when it asks for nothing.
    device.now += 60_000;
    device.settle();
    assert_eq!(device.acting(), Some("claude".into()));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::LeaveApp]);
    assert_eq!(device.link.app_says(start, &[1]), Err(NotSaid::Gone));
    assert_eq!(device.link.app_is(start, AppState::AppClosed), Ok(()));
    device.forgets_back(id);

    // One that is ready only after it was taken back has nobody to lead it, also when its program may act again.
    let did = device.send(id, start_app(3));
    device.done(&did);
    let [Did::Do(start)] = did[..] else { panic!("{did:?}") };
    device.link.set_locked(true);
    assert_eq!(device.settle(), [Did::LeaveApp]);
    device.link.set_locked(false);
    assert_eq!(device.link.app_is(start, AppState::AppStarted), Err(NotSaid::Gone));
    // Nor can the program use what another one, or the person, started.
    device.received(id);
    let press = old(4, Content::AppButtonPressRequest(pb_app::AppButtonPressRequest { args: "Up".into(), index: 0 }));
    assert_eq!(device.send(id, press), []);
    assert_eq!(device.statuses(id), [(4, Status::ErrorAppNotRunning)]);

    let did = device.send(id, start_app(5));
    device.done(&did);
    let [Did::Do(start)] = did[..] else { panic!("{did:?}") };
    assert_eq!(device.link.app_is(start, AppState::AppStarted), Ok(()));
    device.link.close(id);
    assert_eq!(device.settle(), [Did::LeaveApp]);
    assert_eq!(device.link.app_is(start, AppState::AppClosed), Err(NotSaid::Gone));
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
    device.link.end(1, End::Done, JobFound::TagRead(found).by::<Everyone>());
    device.ask(id, 6, "job.get", json!({ "job": 1 }));
    let job = &device.replies(id)[0].1;
    assert_eq!((&job["state"], &job["found"]["tag_read"]["kind"]), (&json!("DONE"), &json!("ntag213")));

    // The two that ran are still good, in any order.
    let [Did::Do(look)] = look[..] else { panic!("{look:?}") };
    assert_eq!(device.link.reply(look, Reply::ScreenLook(Default::default()).by::<Everyone>()), Ok(()));
    assert_eq!(device.link.reply(look, Reply::ScreenLook(Default::default()).by::<Everyone>()), Err(NotSaid::Gone));
    device.done(&did);
}

#[test]
fn a_link_that_drops_stops_what_it_sends_and_not_what_it_reads() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    device.link.close(id);
    assert_eq!(device.settle(), [Did::Stop(1)]);
    device.link.end(1, End::Stopped, Written::default());

    let hello = claude();
    let id = device.connect();
    device.ask(id, 1, "hello", hello.clone());
    device.ask(id, 2, "tag.read", json!({}));
    device.link.close(id);
    assert_eq!(device.settle(), []);
    device.link.end(
        2,
        End::Done,
        JobFound::TagRead(TagReadResult { id: "04A1B2C3", ..Default::default() }).by::<Everyone>(),
    );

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
    device.link.end(1, End::Stopped, Written::default());
    device.ask(id, 3, "screen.look", json!({}));
    device.ask(id, 4, "hello", claude());
    let replies = device.replies(id);
    assert_eq!(replies[1].1["code"], "LOCKED");
    assert_eq!(replies[2].1, json!({ "version": 1, "is_paired": true, "is_locked": true, "boot": 7 }));
    // One that comes now is told the same, and goes on once the device is open.
    let late = device.link.open(ActorWay::Usb, ASKS).expect("a free place");
    device.ask(late, 1, "screen.look", json!({}));
    device.link.set_locked(false);
    device.ask(late, 2, "screen.look", json!({}));
    let codes = device.replies(late).into_iter().map(|(_, reply)| reply["code"].clone()).collect::<Vec<_>>();
    assert_eq!(codes, [json!("LOCKED"), json!("NOT_PAIRED")]);
    assert!(matches!(device.ask(id, 5, "screen.look", json!({}))[..], [Did::Do(_)]));
}

/// The switches of the settings, for one that was connected before the person turned them.
#[test]
fn a_program_works_behind_the_lock_where_the_person_lets_it() {
    let mut device = Device::new();
    let id = device.paired();
    device.link.set_locked(true);
    assert_eq!(device.ask(id, 2, "tag.read", json!({})), []);
    device.link.lets_work_locked(ActorWay::Bluetooth, true);
    assert_eq!(device.ask(id, 3, "tag.read", json!({})), [], "it is for the other way");
    device.link.lets_work_locked(ActorWay::Usb, true);
    assert_eq!(device.ask(id, 4, "tag.read", json!({})), [Did::Start(1)]);
    // The person has to see what they say yes to, and nobody else opens the lock.
    assert_eq!(device.ask(id, 5, "card.format", json!({})), []);
    assert_eq!(device.ask(id, 6, "lock.open", json!({})), []);
    let codes = device.replies(id).into_iter().map(|(_, reply)| reply["code"].clone()).collect::<Vec<_>>();
    assert_eq!(codes, [json!("LOCKED"), json!("LOCKED"), json!(null), json!("LOCKED"), json!("LOCKED")]);
    assert_eq!(device.send(id, old(7, Content::DesktopUnlockRequest(pb_desktop::UnlockRequest {}))), []);
    assert_eq!(device.statuses(id), [(7, Status::ErrorBusy)]);

    device.link.lets_work_locked(ActorWay::Usb, false);
    assert_eq!(device.settle(), [Did::Stop(1)]);
}

#[test]
fn a_device_that_locks_takes_back_what_a_program_has() {
    for works_locked in [false, true] {
        let mut device = Device::new();
        let id = device.paired_as("claude", TOKEN, Manners { asks: true, works_locked });
        device.send(id, old(2, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
        device.does(id, key(3, 4, 0));
        device.does(id, display(4));
        let ticket = device.starts_file(id, 5);
        device.received(id);
        assert!(device.link.wants_picture());

        device.link.set_locked(true);
        let taken = [Did::Abandon(ticket), Did::Release(InputKey::Ok), Did::EndDisplay];
        assert_eq!(device.settle(), if works_locked { &[][..] } else { &taken });
        // The person types the passcode, and that is for no program.
        assert_eq!(device.link.key(InputKey::Up, InputType::Short), Ok(false));
        let refused = [(5, Status::ErrorStorageDenied)];
        assert_eq!(device.statuses(id), if works_locked { &[][..] } else { &refused });
        assert_eq!(device.link.wants_picture(), works_locked);
        device.link.set_locked(false);
        assert!(device.link.wants_picture());
        assert_eq!(device.link.key(InputKey::Up, InputType::Short), Ok(works_locked));
    }
}

#[test]
fn one_job_that_does_something_at_a_time_and_none_forever() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    assert_eq!(device.ask(id, 3, "signal.send", send_signal()), []);
    let busy = &device.replies(id)[1].1;
    assert_eq!((&busy["code"], &busy["job"]), (&json!("BUSY"), &json!(1)));

    assert_eq!(device.wait(), [Did::Stop(1)]);
    // It gets to a clean end first, so the next one still waits.
    assert_eq!(device.ask(id, 4, "signal.send", send_signal()), []);
    device.link.end(1, End::Stopped, Written::default());
    assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(2)]);
    device.ask(id, 6, "job.get", json!({ "job": 1 }));
    assert_eq!(device.replies(id)[2].1["problem"]["code"], "TOO_LONG");
}

/// What takes the cable or the Bluetooth radio would take the way that a program asks on.
#[test]
fn a_test_does_not_cut_off_who_asks_for_it_or_another_program() {
    let usb = ("usb.set", json!({ "role": "KEYBOARD", "lasts_ms": 1000 }));
    let radio = |operation, longest| (operation, json!({ "radio": "BLUETOOTH", "longest_ms": longest }));
    let card = || ("card.follow", json!({ "longest_ms": 1000 }));
    let subghz = ("radio.listen", json!({ "radio": "SUBGHZ", "kilohertz": 433_920 }));
    let (cable, phone) = (ActorWay::Usb, ActorWay::Bluetooth);
    let asked = [
        (cable, usb, Some("INVALID"), Some("BUSY")),
        (cable, card(), Some("INVALID"), Some("BUSY")),
        (phone, radio("radio.listen", 0), Some("INVALID"), Some("BUSY")),
        // It comes back and reads what was found.
        (phone, radio("radio.listen", 1000), None, Some("BUSY")),
        (phone, radio("radio.send", 1000), Some("INVALID"), Some("BUSY")),
        (phone, subghz, None, None),
    ];
    for (way, (operation, arguments), itself, while_another) in asked {
        for has_other in [false, true] {
            let mut device = Device::new();
            let paired = device.paired();
            device.link.close(paired);
            device.settle();
            let apart = if way == cable { phone } else { cable };
            let id = device.link.open(if has_other { apart } else { way }, ASKS).expect("a free place");
            device.ask(id, 1, "hello", claude());
            device.received(id);
            let other = has_other.then(|| device.link.open(way, ASKS).expect("a free place"));
            let did = device.ask(id, 2, operation, arguments.clone());
            let problem = if has_other { while_another } else { itself };
            match problem {
                Some(code) => assert_eq!((&did[..], &device.replies(id)[0].1["code"]), (&[][..], &json!(code))),
                None => assert_eq!(did, [Did::Start(1)], "{operation} {arguments} {has_other}"),
            }
            // Nobody is there any more.
            if let Some(other) = other.filter(|_| problem.is_some()) {
                device.link.close(other);
                assert_eq!(device.ask(id, 3, operation, arguments.clone()), [Did::Start(1)]);
            }
        }
    }
}

#[test]
fn what_waits_for_its_code_begins_when_that_came_and_not_after_back() {
    let mut device = Device::new();
    let id = device.paired();
    for is_stopped in [false, true] {
        let request = oxiflipper_client::request("signal.send", send_signal()).expect("a request");
        let main = old(2, Content::Oxi(Ours { body: Some(Body::Request(request)) }));
        let bytes = main.encode_length_delimited_to_vec();
        assert_eq!(device.link.feed(id, &bytes), bytes.len());
        let Some(Order::Start { job, .. }) = device.link.next(device.now) else { panic!("it does not start") };
        device.link.put_off();
        assert_eq!(device.settle(), [], "it is only given once");
        if is_stopped {
            assert!(device.back());
            assert_eq!(device.settle(), [Did::Stop(job)]);
        }
        let again = match device.link.again() {
            Some(Order::Start { job, asked, .. }) => {
                Some((job, asked.target().is_ok_and(|path| path == "/ext/subghz/gate.sub")))
            }
            None => None,
            order => panic!("{order:?}"),
        };
        assert_eq!(again, (!is_stopped).then_some((job, true)));
        device.link.end(job, End::Done, Written::default());
        assert!(device.settle().is_empty());
        device.received(id);
    }
}

#[test]
fn a_job_that_only_listens_leaves_room_for_another() {
    let mut device = Device::new();
    let id = device.paired();
    assert_eq!(device.ask(id, 2, "tag.read", json!({})), [Did::Start(1)]);
    // The results of these must not push out the one that goes on.
    for (job, command) in (2..=6).zip(3..) {
        assert_eq!(device.ask(id, command, "signal.send", send_signal()), [Did::Start(job)]);
        device.link.end(job, End::Done, Written::default());
    }
    device.replies(id);
    assert_eq!(device.ask(id, 10, "tag.read", json!({})), [Did::Start(7)]);
    assert_eq!(device.ask(id, 11, "tag.read", json!({})), []);
    assert_eq!(device.replies(id)[1].1["code"], "BUSY");
    // The person is not kept from what they do, and it is what a status says.
    let job = device.link.begin("infrared.send", Effect::Sends).expect("only the ones of programs are full");
    let [Did::Do(ticket)] = device.ask(id, 12, "status", json!({}))[..] else { panic!("it is asked") };
    assert_eq!(device.link.reply(ticket, Reply::Status(StatusResult::default()).by::<Everyone>()), Ok(()));
    assert_eq!(device.replies(id)[0].1["job"], json!(job));
    // Each is stopped by its own number, and Back stops all that a program has.
    assert_eq!(device.ask(id, 13, "job.stop", json!({ "job": 7 })), [Did::Stop(7)]);
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Stop(1)]);
}

#[test]
fn a_job_of_the_person_has_a_number_like_any_other() {
    let mut device = Device::new();
    let id = device.paired();
    assert_eq!(device.ask(id, 2, "events.follow", json!({})), []);
    let job = device.link.begin("infrared.send", Effect::Sends).expect("nothing else runs");
    device.received(id);

    // It is in the way of a program, which hears its number and can look at it.
    assert_eq!(device.ask(id, 3, "signal.send", send_signal()), []);
    let busy = &device.replies(id)[0].1;
    assert_eq!((&busy["code"], &busy["job"]), (&json!("BUSY"), &json!(job)));
    device.ask(id, 4, "job.get", json!({ "job": job }));
    let found = &device.replies(id)[0].1;
    assert_eq!((&found["operation"], &found["by"]), (&json!("infrared.send"), &json!(null)));

    // Nobody acts for a program, so Back is a key. The lock and the end of a link are not about it either.
    assert_eq!(device.acting(), None);
    device.link.set_locked(true);
    device.link.set_locked(false);
    device.link.close(id);
    assert!(!device.settle().contains(&Did::Stop(job)));

    device.link.end(job, End::Done, Written::default());
    let id = device.paired();
    let [Did::Start(next)] = device.ask(id, 2, "signal.send", send_signal())[..] else { panic!("it starts") };
    assert_eq!(next, job + 1);
    assert_eq!(device.link.begin("infrared.send", Effect::Sends), Err(next));
}

#[test]
fn a_program_can_stop_a_job_of_the_person() {
    let mut device = Device::new();
    let id = device.paired();
    let job = device.link.begin("infrared.learn", Effect::Listens).expect("nothing else runs");
    assert_eq!(device.ask(id, 2, "job.stop", json!({ "job": job })), [Did::Stop(job)]);
}

#[test]
fn a_program_cannot_stop_what_would_break_the_device() {
    let mut device = Device::new();
    let id = device.paired();
    let job = device.link.begin("backup.restore", Effect::Critical).expect("nothing else runs");
    assert_eq!(device.ask(id, 2, "job.stop", json!({ "job": job })), []);
    assert_eq!(device.replies(id)[0].1["state"], "RUNNING");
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
    device.link.end(1, End::Done, Written::default());
    for job in 2..=6 {
        assert_eq!(device.ask(id, 10 + job, "tag.read", json!({})), [Did::Start(job)]);
        device.link.end(job, End::Done, Written::default());
        device.received(id);
    }
    device.ask(id, 20, "events.follow", json!({ "after": numbers.last() }));
    let events = device.events(id);
    let losses: Vec<_> = events.iter().map(|event| event.is_after_loss).collect();
    assert_eq!(losses, [true, false, false, false]);
}

#[test]
fn a_program_hears_that_it_missed_the_change_of_a_setting() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "events.follow", json!({}));
    let mut said = |changes: &[(&str, &str)]| -> Vec<_> {
        changes.iter().for_each(|(key, value)| device.link.setting_changed(key, value));
        let said = |event: event::What| match event {
            event::What::Setting(setting) => format!("{} {}", setting.key, setting.value),
            other => panic!("nothing else changed: {other:?}"),
        };
        let events = device.events(id).into_iter();
        events.map(|event| (event.what.map(said).unwrap_or_default(), event.is_after_loss)).collect()
    };
    // The older value of the same one is worth nothing.
    assert_eq!(said(&[("sound.volume", "20"), ("sound.volume", "30")]), [("sound.volume 30".into(), false)]);
    let both = [("display.light", "40"), ("sound.volume", "10")];
    assert_eq!(said(&both), [("sound.volume 10".into(), true)]);
    assert_eq!(said(&[("display.light", "50")]), [("display.light 50".into(), false)]);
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
fn a_file_that_lost_a_part_is_closed_and_answered_once() {
    // Longer than any message, and of a kind that does not exist.
    for (length, kind) in [(2_000, 0), (1, 9)] {
        let lost = |command_id, has_next| {
            let file = storage::File { r#type: kind, data: vec![0; length], ..Default::default() };
            let content = storage::WriteRequest { path: "/ext/a".into(), file: Some(file) };
            Main { has_next, ..old(command_id, Content::StorageWriteRequest(content)) }
        };
        let mut device = Device::new();
        let id = device.paired();
        let ticket = device.starts_file(id, 2);
        assert_eq!(device.send(id, lost(2, true)), [Did::Abandon(ticket)]);
        for part in [lost(2, true), write(2, true), write(2, false)] {
            assert_eq!(device.send(id, part), []);
        }
        assert_eq!(device.statuses(id), [(2, Status::ErrorInvalidParameters)]);

        // The one before it is on its way to the card, and gets there first.
        let did = device.send(id, write(3, true));
        let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
        assert_eq!(device.send(id, lost(3, false)), []);
        device.link.go_on(ticket);
        assert_eq!(device.settle(), [Did::Abandon(ticket)]);
        assert_eq!(device.link.say(ticket, CommandStatus::Ok, SaidMainContent::Empty, false), Err(NotSaid::Gone));
        // The first one, so nothing of it was written.
        for part in [lost(4, true), write(4, true), write(4, false)] {
            assert_eq!(device.send(id, part), []);
        }
        let expected = [(3, Status::ErrorInvalidParameters), (4, Status::ErrorInvalidParameters)];
        assert_eq!(device.statuses(id), expected);
        assert!(matches!(device.send(id, write(4, false))[..], [Did::Do(_)]));
    }
}

#[test]
fn a_file_that_is_left_halfway_is_closed_before_the_next_thing() {
    // Another file is another thing too.
    for next in [delete(3, "/ext/b"), write(3, false)] {
        let mut device = Device::new();
        let id = device.paired();
        let did = device.send(id, write(2, true));
        let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
        device.link.go_on(ticket);
        let did = device.send(id, next);
        assert_eq!(did[0], Did::Abandon(ticket));
        device.done(&did[1..]);
        assert_eq!(device.statuses(id), [(2, Status::ErrorContinuousCommandInterrupted), (3, Status::Ok)]);
    }

    // A file is open and something else is being done when the link drops.
    let mut device = Device::new();
    let id = device.paired();
    let file = device.starts_file(id, 4);
    let did = device.send(id, key(5, 4, 1));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    device.link.close(id);
    let other = device.link.open(ActorWay::Usb, ASKS);
    assert!(other.is_some() && device.link.open(ActorWay::Usb, ASKS).is_none());
    assert_eq!(device.settle(), [Did::Abandon(file), Did::Abandon(ticket)]);
    assert_eq!(device.link.say(ticket, CommandStatus::Ok, SaidMainContent::Empty, false), Err(NotSaid::Gone));
    assert!(device.link.open(ActorWay::Usb, ASKS).is_some());
}

/// What `rpc_desktop.c`, `rpc_gui.c`, `rpc_system.c` and `rpc.c` of Momentum answer, in each state that they know.
#[test]
fn what_needs_nothing_of_the_device_is_answered_as_upstream_answers_it() {
    let follow = Content::DesktopStatusSubscribeRequest(pb_desktop::StatusSubscribeRequest {});
    let leave = Content::DesktopStatusUnsubscribeRequest(pb_desktop::StatusUnsubscribeRequest {});
    let is_locked = Content::DesktopIsLockedRequest(pb_desktop::IsLockedRequest {});
    let mirror = Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {});
    let mirror_no_more = Content::GuiStopScreenStreamRequest(pb_gui::StopScreenStreamRequest {});
    let end_display = Content::GuiStopVirtualDisplayRequest(pb_gui::StopVirtualDisplayRequest {});
    let mut device = Device::new();
    let id = device.paired_as("claude", TOKEN, Manners { asks: true, works_locked: true });

    let says = |device: &mut Device, content: &Content, status| {
        assert_eq!(device.send(id, old(2, content.clone())), []);
        assert_eq!(device.statuses(id), [(2, status)], "{content:?}");
    };
    let version = old(2, Content::SystemProtobufVersionRequest(system::ProtobufVersionRequest {}));
    assert_eq!(device.send(id, version), []);
    let version = system::ProtobufVersionResponse { major: 0, minor: 25 };
    assert_eq!(device.received(id), [old(2, Content::SystemProtobufVersionResponse(version))]);

    // A device that is not locked says so with an error.
    says(&mut device, &is_locked, Status::Error);
    says(&mut device, &leave, Status::Error);
    says(&mut device, &follow, Status::Ok);
    says(&mut device, &follow, Status::Error);
    for locked in [true, false] {
        device.link.set_locked(locked);
        let status = Content::DesktopStatus(pb_desktop::Status { locked });
        assert_eq!(device.received(id), [old(0, status)]);
        says(&mut device, &is_locked, if locked { Status::Ok } else { Status::Error });
    }
    says(&mut device, &leave, Status::Ok);
    device.link.set_locked(true);
    assert_eq!(device.received(id), []);
    device.link.set_locked(false);

    says(&mut device, &mirror_no_more, Status::Ok);
    says(&mut device, &mirror, Status::Ok);
    says(&mut device, &mirror, Status::ErrorVirtualDisplayAlreadyStarted);
    says(&mut device, &mirror_no_more, Status::Ok);

    says(&mut device, &end_display, Status::ErrorVirtualDisplayNotStarted);
    device.does(id, display(3));
    assert_eq!(device.statuses(id), [(3, Status::Ok)]);
    assert_eq!(device.send(id, display(4)), []);
    assert_eq!(device.statuses(id), [(4, Status::ErrorVirtualDisplayAlreadyStarted)]);
    assert_eq!(device.send(id, old(5, end_display)), [Did::EndDisplay]);
    assert_eq!(device.statuses(id), [(5, Status::Ok)]);

    // It hears that the session ends before that ends.
    assert_eq!(device.send(id, old(6, Content::StopSession(Default::default()))), []);
    let mut packet = [0; 64];
    let length = device.link.take(id, &mut packet);
    let said = Main::decode_length_delimited(&packet[..length]).expect("a message");
    assert_eq!((said.command_id, said.command_status()), (6, Status::Ok));
    assert_eq!(device.settle(), [Did::Close(id)]);
}

#[test]
fn a_key_that_a_program_held_is_let_go() {
    let mut device = Device::new();
    let id = device.paired();
    for event in [key(2, 0, 0), key(3, 4, 0), key(4, 0, 1)] {
        device.does(id, event);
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
            Err(why) => panic!("{why:?}"),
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
    device.send(id, key(6, 6, 0));
    // Only a file comes in parts.
    device.send(id, Main { has_next: true, ..old(7, Content::SystemPingRequest(Default::default())) });
    let unknown = Status::ErrorNotImplemented;
    let expected = [
        (2, Status::ErrorInvalidParameters),
        (3, unknown),
        (4, unknown),
        (5, unknown),
        (6, Status::ErrorInvalidParameters),
        (7, Status::ErrorInvalidParameters),
    ];
    assert_eq!(device.statuses(id), expected);
    // The same for ours: an operation of a newer program.
    device.send_bytes(id, &[10, 0x08, 7, 0xE2, 0x12, 5, 0x0A, 3, 0x9A, 0x06, 0]);
    assert_eq!(
        device.replies(id),
        [(
            7,
            json!({ "code": "UNSUPPORTED", "retry": "NEVER", "job": 0, "again_after_ms": 0, "missing_kb": 0, "about": "NOTHING", "subject": "" })
        )]
    );

    // One that is cut, and one with nothing in it. Its answer goes out first, and nothing more is heard.
    for none in [&[3, 0x2A, 9, 0][..], &[2, 0x08, 9]] {
        let id = device.paired();
        assert_eq!(device.send_bytes(id, none), []);
        assert_eq!(device.send(id, delete(8, "/ext/a")), []);
        let mut room = [0; 64];
        let length = device.link.take(id, &mut room);
        let said = Main::decode_length_delimited(&room[..length]).expect("a message");
        assert_eq!((said.command_id, said.command_status()), (0, Status::ErrorDecode));
        assert_eq!(device.settle(), [Did::Close(id)]);
    }
}

/// What Momentum's own test sends to a session (`test_ping` and `test_rpc_feed_rubbish`), and what it expects of one.
#[test]
fn pings_and_rubbish_are_answered_as_upstream_answers_them() {
    let data = |command_id: u32| command_id.to_le_bytes().to_vec();
    let ping = |id| old(id, Content::SystemPingRequest(system::PingRequest { data: data(id) }));
    let pong = |id| old(id, Content::SystemPingResponse(system::PingResponse { data: data(id) }));
    let failed = |id, status: Status| Main { command_status: status.into(), ..old(id, Content::Empty(Empty {})) };
    let numbers = [0, 1, 0, 500, u32::MAX, 700, 1];
    let answered = (numbers.map(ping).to_vec(), numbers.map(pong).to_vec());
    let not_for_a_device = [8, 9].map(|id| failed(id, Status::ErrorNotImplemented)).to_vec();
    for (rubbish, length, (before, mut expected)) in [
        (&b"\x12\x30rubbi\x42sh\0"[..], 50, (vec![], vec![])),
        (b"\x02\x02\x02\x05\x99\x01\0", 30, (vec![ping(2)], vec![pong(2)])),
        (b"\x99\x02\x02\x05\x99\x01\0", 300, answered),
        (b"\x01\x99\x02\x05\x99\x01\0", 300, (vec![], vec![])),
        (b"\x12\x30rubbi\x42sh\0", 50, (vec![pong(8), pong(9)], not_for_a_device)),
    ] {
        let mut device = Device::new();
        // One that knows ours would hear in ours too what it did wrong.
        let id = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
        let other = device.paired_as("another", [8; 16], ASKS);
        for main in before {
            assert_eq!(device.send(id, main), []);
        }
        let rubbish: Vec<u8> = rubbish.iter().copied().cycle().take(length).collect();
        assert_eq!(device.send_bytes(id, &rubbish), []);
        assert_eq!(device.send(id, ping(3)), []);

        let (mut bytes, mut packet, mut did) = (Vec::new(), [0; 64], Vec::new());
        while did.is_empty() {
            let length = device.link.take(id, &mut packet);
            bytes.extend_from_slice(&packet[..length]);
            did = device.settle();
        }
        assert_eq!(did, [Did::Close(id)]);
        let mut bytes = bytes.as_slice();
        let said: Vec<Main> = std::iter::from_fn(|| {
            (!bytes.is_empty()).then(|| Main::decode_length_delimited(&mut bytes).expect("a message"))
        })
        .collect();
        expected.push(failed(0, Status::ErrorDecode));
        assert_eq!(said, expected);

        // Nobody else hears of it.
        device.send(other, ping(4));
        assert_eq!(device.received(other), [pong(4)]);
    }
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
    device.link.end(1, End::Failed(ProblemCode::NotFound), Written::default());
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
        device
            .link
            .reply(ticket, Reply::Status(StatusResult { battery_percent: 87, ..Default::default() }).by::<Everyone>()),
        Ok(())
    );
    let status = &device.replies(id)[0].1;
    assert_eq!((&status["battery_percent"], &status["is_locked"]), (&json!(87), &json!(true)));
    let did = device.ask(id, 2, "status", json!({}));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    let problem = Problem { code: ProblemCode::Failed, ..Default::default() };
    assert_eq!(device.link.reply(ticket, Reply::Problem(problem).by::<Everyone>()), Ok(()));
}

#[test]
fn a_locked_device_tells_nobody_what_goes_on() {
    for works_locked in [false, true] {
        let mut device = Device::new();
        let id = device.paired_as("claude", TOKEN, Manners { asks: true, works_locked });
        let codex = device.paired_as("codex", [8; 16], Manners { asks: true, works_locked: true });
        device.ask(id, 2, "events.follow", json!({}));
        device.received(id);
        device.link.set_locked(true);
        for revision in 10..=13 {
            device.link.screen_changed(revision);
        }
        device.link.card_changed(false);
        assert_eq!(device.ask(codex, 2, "tag.read", json!({})), [Did::Start(1)]);
        let whats = |events: Vec<Event>| events.into_iter().filter_map(|event| event.what).collect::<Vec<_>>();
        let screen = event::What::Screen(event::ScreenChanged { revision: 13 });
        let lock = |is_locked| event::What::Lock(event::LockChanged { is_locked });
        let told = whats(device.events(id));
        if works_locked {
            assert!(told.len() == 4 && told.contains(&screen), "{told:?}");
            continue;
        }
        assert_eq!(told, [lock(true)]);
        // It cannot ask for it either.
        let did = device.ask(id, 3, "status", json!({}));
        let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
        let status = StatusResult { has_card: true, ..Default::default() };
        assert_eq!(device.link.reply(ticket, Reply::Status(status).by::<Everyone>()), Ok(()));
        let status = &device.replies(id)[0].1;
        assert_eq!((&status["job"], &status["has_card"]), (&json!(0), &json!(false)));

        device.link.set_locked(false);
        let told = whats(device.events(id));
        assert_eq!(told[..2], [screen, event::What::Card(event::CardChanged { has_card: false })]);
        assert!(
            matches!(&told[2..], [event::What::Job(job), last] if job.job == 1 && *last == lock(false)),
            "{told:?}"
        );
    }
}

#[test]
fn a_question_goes_away_when_the_device_locks() {
    let pair = oxiflipper_client::request("pair", json!({ "program": "claude" })).expect("a request");
    let pair = old(1, Content::Oxi(Ours { body: Some(Body::Request(pair)) })).encode_length_delimited_to_vec();
    for is_shown in [true, false] {
        let mut device = Device::new();
        let id = device.connect();
        assert_eq!(device.link.feed(id, &pair), pair.len());
        if is_shown {
            assert_eq!(device.settle(), [Did::Ask("claude".into(), Some(0))]);
        }
        device.link.set_locked(true);
        assert_eq!(device.settle(), if is_shown { &[Did::AskNoMore][..] } else { &[] });
        // Whoever has the locked device says yes.
        device.decide(Decision::Yes(TOKEN));
        assert_eq!(device.settle(), []);
        assert_eq!(device.replies(id)[0].1["code"], "LOCKED");
        assert!(device.link.pairings().iter().all(Option::is_none));
    }
    for works_locked in [false, true] {
        let mut device = Device::new();
        let id = device.link.open(ActorWay::Usb, Manners { asks: true, works_locked }).expect("a free place");
        assert_eq!(device.send(id, delete(2, "/ext/a")), [Did::Ask(String::new(), None)]);
        device.link.set_locked(true);
        assert_eq!(device.settle(), [Did::AskNoMore]);
        device.decide(Decision::Yes(TOKEN));
        assert_eq!(device.settle(), []);
        // Nobody is asked on a locked device.
        assert_eq!(device.send(id, delete(3, "/ext/a")), []);
        assert_eq!(device.statuses(id), [(2, Status::ErrorStorageDenied), (3, Status::ErrorStorageDenied)]);
        device.link.set_locked(false);
        assert_eq!(device.send(id, delete(4, "/ext/a")), [Did::Ask(String::new(), None)]);
    }
}

#[test]
fn back_stops_no_old_program_and_does_not_shut_it_out() {
    let mut device = Device::new();
    let phone = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
    device.does(phone, key(1, 4, 0));
    assert!(!device.back());
    device.does(phone, key(2, 4, 1));

    // One that nobody paired and that has a name comes the same way, so Back is for both. The old one waits, and as it
    // would not understand why it is refused, that ends with the time.
    let named = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
    device.ask(named, 1, "hello", json!({ "program": "codex" }));
    device.does(named, key(2, 4, 0));
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
    device.received(phone);
    assert_eq!(device.send(phone, key(3, 4, 0)), []);
    let refused = old(3, Content::Empty(Empty {}));
    assert_eq!(device.received(phone), [Main { command_status: Status::ErrorBusy.into(), ..refused }]);
    device.now += REFUSED_FOR;
    device.does(phone, key(4, 4, 0));
    device.received(named);
    device.forgets_back(named);
    device.does(named, key(5, 4, 0));
}

#[test]
fn nobody_is_asked_about_a_program_that_they_just_stopped() {
    let mut device = Device::new();
    let id = device.connect();
    device.ask(id, 1, "hello", json!({ "program": "claude" }));
    device.send(id, key(2, 4, 0));
    device.decide(Decision::Yes(TOKEN));
    let did = device.settle();
    device.done(&did);
    // It also asks to be paired, and Back ends that too.
    assert_eq!(device.ask(id, 3, "pair", json!({ "program": "claude" })), [Did::Ask("claude".into(), Some(0))]);
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok), Did::AskNoMore]);
    assert_eq!(why(&device.received(id)), [(3, "STOPPED_BY_PERSON".into(), 10_000)]);
    device.link.ask_again(ActorWay::Usb);
    assert_eq!(device.send(id, key(4, 4, 0)), []);
    device.now += REFUSED_FOR;
    assert_eq!(device.send(id, key(5, 4, 0)), [Did::Ask("claude".into(), None)]);
    // A no stays a no.
    device.decide(Decision::No);
    device.settle();
    device.now += REFUSED_FOR;
    assert_eq!(device.send(id, key(6, 4, 0)), []);
    let codes: Vec<_> = why(&device.received(id)).into_iter().map(|(_, code, _)| code).collect();
    assert_eq!(codes, ["STOPPED_BY_PERSON", "REFUSED", "REFUSED"]);
}

#[test]
fn back_stops_a_program_on_every_connection_that_it_has() {
    let mut device = Device::new();
    let usb = device.paired_as("claude", TOKEN, LETS_IN);
    let phone = device.link.open(ActorWay::Bluetooth, LETS_IN).expect("a free place");
    device.ask(phone, 1, "hello", claude());
    device.does(usb, key(2, 4, 0));
    let ticket = device.starts_file(phone, 2);
    device.received(phone);
    assert!(device.back());
    assert_eq!(device.settle(), [Did::Abandon(ticket), Did::Release(InputKey::Ok)]);
    assert_eq!(why(&device.received(phone)), [(2, "STOPPED_BY_PERSON".into(), 10_000)]);
    // To say in the same connection that it is another one changes nothing.
    device.ask(phone, 3, "hello", json!({ "program": "another" }));
    assert_eq!(device.send(phone, key(4, 4, 0)), []);
    assert_eq!(device.send(usb, key(3, 4, 0)), []);
    device.ask(phone, 5, "hello", claude());
    device.now += REFUSED_FOR;
    device.does(phone, key(6, 4, 0));
}

#[test]
fn a_program_that_says_it_is_another_leaves_what_it_had() {
    let mut device = Device::new();
    let id = device.paired();
    device.send(id, old(2, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
    device.ask(id, 3, "events.follow", json!({}));
    device.does(id, key(4, 4, 0));
    device.ask(id, 8, "tag.read", json!({}));
    device.received(id);
    let taken = [Did::Stop(1), Did::Release(InputKey::Ok)];
    assert_eq!(device.ask(id, 5, "hello", json!({ "program": "nobody" })), taken);
    device.link.end(1, End::Stopped, Written::default());
    device.link.screen_changed(1);
    assert_eq!(device.events(id), []);
    assert!(!device.link.wants_picture());
    // Who acted is the one that the person accepted, and Back stops that one.
    assert!(device.back());
    device.ask(id, 6, "hello", claude());
    assert_eq!(device.send(id, key(7, 4, 0)), []);
}

#[test]
fn a_pairing_that_is_taken_back_ends_what_the_program_sees() {
    let mut device = Device::new();
    let id = device.paired();
    let program = device.link.pairings()[0].expect("a pairing").program;
    device.send(id, old(2, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
    device.ask(id, 3, "events.follow", json!({}));
    device.received(id);
    device.link.forget(&program);
    device.link.screen_changed(1);
    device.link.drawn();
    assert_eq!(device.received(id), []);
    assert!(!device.link.wants_picture());
}

#[test]
fn a_key_is_held_until_it_was_really_let_go() {
    let mut device = Device::new();
    let id = device.paired();
    device.does(id, key(2, 4, 0));
    let did = device.send(id, key(3, 4, 1));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    // The link drops before the device got to it.
    device.link.close(id);
    assert_eq!(device.settle(), [Did::Abandon(ticket), Did::Release(InputKey::Ok)]);
}

#[test]
fn back_takes_the_display_from_a_program_with_no_name_while_a_picture_comes() {
    let mut device = Device::new();
    let id = device.link.open(ActorWay::Usb, Manners { asks: false, works_locked: false }).expect("a free place");
    device.does(id, display(1));
    assert_eq!(device.link.key(InputKey::Back, InputType::Press), Ok(false));
    // It hears nothing any more, and does not keep the display for that.
    while device.link.key(InputKey::Up, InputType::Short) == Ok(true) {}
    let bytes = picture(0).encode_length_delimited_to_vec();
    assert_eq!(device.send_bytes(id, &bytes[..600]), []);
    assert!(device.back());
    assert_eq!(device.settle(), [Did::EndDisplay]);
    device.received(id);
    assert_eq!(device.send_bytes(id, &bytes[600..]), []);
    assert_eq!(device.link.key(InputKey::Up, InputType::Short), Ok(false));
    // It does not take it again at once.
    assert_eq!(device.send(id, display(3)), []);
    device.now += REFUSED_FOR;
    device.does(id, display(4));
}

#[test]
fn a_picture_of_another_size_is_not_drawn() {
    let mut device = Device::new();
    let id = device.paired();
    device.received(id);
    let first_frame = pb_gui::ScreenFrame { data: vec![0; PICTURE - 1], ..Default::default() };
    let asked = pb_gui::StartVirtualDisplayRequest { first_frame: Some(first_frame), send_input: true };
    assert_eq!(device.send(id, old(2, Content::GuiStartVirtualDisplayRequest(asked))), []);
    assert_eq!(device.statuses(id), [(2, Status::ErrorInvalidParameters)]);
    device.does(id, display(3));
    assert_eq!(device.send(id, picture_of(0, PICTURE / 2)), []);
    assert_eq!(device.send(id, picture(0)), [Did::Draw]);
}

#[test]
fn a_program_that_works_locked_hears_no_key_but_the_end_of_its_own() {
    let mut device = Device::new();
    let id = device.paired_as("claude", TOKEN, Manners { asks: true, works_locked: true });
    device.does(id, display(2));
    assert_eq!(device.link.key(InputKey::Ok, InputType::Press), Ok(true));
    device.link.set_locked(true);
    for (key, r#type, is_heard) in [
        (InputKey::Up, InputType::Press, false),
        (InputKey::Up, InputType::Release, false),
        (InputKey::Ok, InputType::Release, true),
        (InputKey::Ok, InputType::Release, false),
    ] {
        assert_eq!(device.link.key(key, r#type), Ok(is_heard), "{key:?} {type:?}");
    }
}

#[test]
fn a_program_that_gets_nothing_of_a_locked_device_does_not_watch_it() {
    let mut device = Device::new();
    let id = device.paired();
    device.send(id, old(2, Content::GuiStartScreenStreamRequest(pb_gui::StartScreenStreamRequest {})));
    assert!(device.link.is_watched());
    device.link.set_locked(true);
    assert!(!device.link.is_watched());
    device.link.set_locked(false);
    assert!(device.link.is_watched());
    device.link.close(id);
    assert!(!device.link.is_watched() && !device.link.is_connected(ActorWay::Usb));
}

#[test]
fn what_is_too_long_is_cut_or_refused_and_never_waits_forever() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "tag.read", json!({}));
    let missing = [Default::default(); 40];
    let kind = "é".repeat(200);
    device.link.end(
        1,
        End::Done,
        JobFound::TagRead(TagReadResult { kind: &kind, missing: &missing, ..Default::default() }).by::<Everyone>(),
    );
    device.ask(id, 3, "job.get", json!({ "job": 1 }));
    let found = device.replies(id)[1].1["found"]["tag_read"].clone();
    assert_eq!(found["kind"], "é".repeat(16));
    assert_eq!(found["missing"].as_array().map(Vec::len), Some(8));

    let did = device.send(id, old(4, Content::StorageReadRequest(storage::ReadRequest { path: "/ext/a".into() })));
    let [Did::Do(ticket)] = did[..] else { panic!("{did:?}") };
    let file = oxiflipper_protocol::storage::File { data: &[0; 2_000], ..Default::default() };
    let part = oxiflipper_protocol::storage::ReadResponse { file: Some(file) };
    let said = device.link.say(ticket, CommandStatus::Ok, SaidMainContent::StorageReadResponse(part), false);
    assert_eq!(said, Err(NotSaid::TooLong));
    device.done(&did);
}

#[test]
fn what_goes_wrong_later_comes_again_for_the_card() {
    let mut device = Device::new();
    let id = device.paired();
    device.ask(id, 2, "signal.send", send_signal());
    let first = *device.link.history(0).next().expect("an entry");
    assert_eq!(device.link.history(first.change).count(), 0);
    device.link.end(1, End::Failed(ProblemCode::NotFound), Written::default());
    let again = device.link.history(first.change).next().expect("the same entry");
    assert_eq!((again.number, again.problem), (first.number, ProblemCode::NotFound));

    // Whoever keeps them stops after any of them, and goes on from there.
    device.ask(id, 3, "signal.send", send_signal());
    device.does(id, delete(4, "/ext/a"));
    device.link.end(2, End::Failed(ProblemCode::NotFound), Written::default());
    let kept: Vec<_> = device.link.history(0).map(|entry| (entry.number, entry.change)).collect();
    assert_eq!(kept, [(1, 2), (3, 4), (2, 5)]);
}

#[test]
fn a_second_program_with_the_same_name_takes_the_place_of_the_first() {
    for is_stopped in [true, false] {
        let mut device = Device::new();
        let first = device.link.open(ActorWay::Bluetooth, ASKS).expect("a free place");
        device.ask(first, 1, "pair", json!({ "program": "claude" }));
        device.decide(Decision::Yes(TOKEN));
        device.ask(first, 2, "events.follow", json!({}));
        device.does(first, key(3, 4, 0));
        let file = device.starts_file(first, 4);
        assert_eq!(device.ask(first, 5, "tag.read", json!({})), [Did::Start(1)]);
        let taken = [Did::Stop(1), Did::Abandon(file), Did::Release(InputKey::Ok)];
        if is_stopped {
            assert!(device.back());
            assert_eq!(device.settle(), taken);
        }

        let second = device.link.open(ActorWay::Usb, ASKS).expect("a free place");
        device.ask(second, 1, "pair", json!({ "program": "claude" }));
        device.decide(Decision::Yes([8; 16]));
        assert_eq!(device.settle(), if is_stopped { &[][..] } else { &taken });
        // The job of the first takes its time to end, and that keeps the person from nothing.
        device.does(second, key(9, 4, 0));
        assert!(device.back());
        assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
        device.link.end(1, End::Stopped, Written::default());
        device.received(first);
        device.received(second);
        device.forgets_back(second);

        // The first is nobody now, also when it asks for the secret again.
        device.link.screen_changed(1);
        assert_eq!(device.received(first), []);
        assert_eq!(device.ask(first, 6, "signal.send", send_signal()), []);
        assert_eq!(device.replies(first)[0].1["code"], "NOT_PAIRED");
        assert_eq!(device.ask(first, 7, "pair", json!({ "program": "claude" })), [Did::Ask("claude".into(), Some(0))]);
        assert_eq!(device.replies(first), []);
        assert_eq!(device.ask(second, 2, "signal.send", send_signal()), [Did::Start(2)]);
    }
}

#[test]
fn back_stops_a_program_that_says_who_it_is_only_later() {
    for drops in [false, true] {
        let mut device = Device::new();
        let id = device.paired_as("claude", TOKEN, LETS_IN);
        device.link.close(id);
        let mut id = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
        assert_eq!(device.ask(id, 1, "tag.read", json!({})), [Did::Start(1)]);
        device.ask(id, 2, "hello", claude());
        if drops {
            device.link.close(id);
        }
        assert!(device.back());
        assert_eq!(device.settle(), [Did::Stop(1)]);
        device.link.end(1, End::Stopped, Written::default());
        if drops {
            // It said who it is, so it is stopped wherever it comes by.
            id = device.link.open(ActorWay::Bluetooth, LETS_IN).expect("a free place");
            device.ask(id, 1, "hello", claude());
        }
        assert_eq!([device.send(id, key(3, 4, 0)), device.ask(id, 4, "signal.send", send_signal())], [vec![], vec![]]);
        device.now += REFUSED_FOR;
        assert_eq!(device.ask(id, 5, "signal.send", send_signal()), [Did::Start(2)]);
    }
}

#[test]
fn back_stops_a_program_that_says_who_it_is_after_it() {
    for asks in [true, false] {
        let manners = Manners { asks, works_locked: false };
        let mut device = Device::new();
        let id = device.paired_as("claude", TOKEN, manners);
        device.link.close(id);
        let id = device.link.open(ActorWay::Usb, manners).expect("a free place");
        device.ask(id, 1, "hello", json!({ "program": "claude" }));
        let mut did = device.send(id, key(2, 4, 0));
        if asks {
            assert_eq!(did, [Did::Ask("claude".into(), None)]);
            device.decide(Decision::Yes(TOKEN));
            did = device.settle();
        }
        device.done(&did);
        assert!(device.back());
        assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);

        device.ask(id, 3, "hello", claude());
        assert_eq!([device.send(id, key(4, 4, 0)), device.ask(id, 5, "signal.send", send_signal())], [vec![], vec![]]);
        // Now that it said it, it is stopped wherever it comes by.
        let phone = device.link.open(ActorWay::Bluetooth, manners).expect("a free place");
        device.ask(phone, 1, "hello", claude());
        assert_eq!(device.send(phone, key(2, 4, 0)), []);
        device.now += REFUSED_FOR;
        device.does(id, key(6, 4, 0));
        assert_eq!(device.ask(id, 7, "signal.send", send_signal()), [Did::Start(1)]);
    }
}

#[test]
fn a_yes_that_comes_after_back_lets_the_program_go_on() {
    let manners = Manners { asks: false, works_locked: false };
    let mut device = Device::new();
    let id = device.link.open(ActorWay::Usb, manners).expect("a free place");
    device.ask(id, 1, "hello", json!({ "program": "claude" }));
    device.does(id, key(2, 4, 0));
    assert!(device.back());
    device.settle();
    device.ask(id, 3, "pair", json!({ "program": "claude" }));
    device.decide(Decision::Yes(TOKEN));
    device.settle();
    // What it did before is not the paired one's, so the Back that leaves the question stops nobody.
    assert!(!device.back());
    device.link.close(id);
    let id = device.link.open(ActorWay::Usb, manners).expect("a free place");
    device.ask(id, 1, "hello", claude());
    device.does(id, key(2, 4, 0));
}

#[test]
fn a_pairing_that_is_taken_back_ends_what_was_begun_before_the_name() {
    let manners = Manners { asks: false, works_locked: false };
    let mut device = Device::new();
    let id = device.paired_as("claude", TOKEN, manners);
    let program = device.link.pairings()[0].expect("a pairing").program;
    device.link.close(id);
    let id = device.link.open(ActorWay::Usb, manners).expect("a free place");
    device.ask(id, 1, "tag.read", json!({}));
    device.ask(id, 2, "hello", claude());
    device.link.forget(&program);
    assert_eq!(device.settle(), [Did::Stop(1)]);
}

#[test]
fn a_program_that_was_stopped_leaves_what_it_began_before_its_name() {
    let mut device = Device::new();
    let usb = device.paired_as("claude", TOKEN, LETS_IN);
    device.does(usb, key(2, 4, 0));
    assert!(device.back());
    device.settle();
    let phone = device.link.open(ActorWay::Bluetooth, LETS_IN).expect("a free place");
    device.does(phone, key(1, 4, 0));
    // Only now it says that it is the one that was stopped.
    assert_eq!(device.ask(phone, 2, "hello", claude()), [Did::Release(InputKey::Ok)]);
}

#[test]
fn back_stops_a_program_that_has_a_name_and_no_pairing() {
    for drops in [false, true] {
        let mut device = Device::new();
        let connect = |device: &mut Device| {
            let id = device.link.open(ActorWay::Usb, LETS_IN).expect("a free place");
            device.ask(id, 1, "hello", json!({ "program": "claude" }));
            id
        };
        let mut id = connect(&mut device);
        device.does(id, key(2, 4, 0));
        assert!(device.back());
        assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
        if drops {
            device.link.close(id);
            id = connect(&mut device);
        }
        assert_eq!(device.send(id, key(3, 4, 0)), []);
        device.received(id);
        device.now += REFUSED_FOR;
        device.does(id, key(4, 4, 0));
    }
}

#[test]
fn a_pairing_that_is_taken_back_after_back_frees_nobody() {
    let mut device = Device::new();
    let id = device.paired_as("claude", TOKEN, LETS_IN);
    let program = device.link.pairings()[0].expect("a pairing").program;
    device.does(id, key(2, 4, 0));
    assert!(device.back());
    device.link.forget(&program);
    device.settle();
    assert_eq!(device.send(id, key(3, 4, 0)), []);

    // The next one gets its place in the list, and not what it did.
    let codex = device.link.open(ActorWay::Bluetooth, LETS_IN).expect("a free place");
    device.does(codex, key(1, 4, 0));
    device.ask(codex, 2, "pair", json!({ "program": "codex" }));
    device.decide(Decision::Yes([8; 16]));
    assert_eq!(device.settle(), []);
    device.does(codex, key(3, 4, 1));
}

#[test]
fn a_yes_that_makes_a_program_another_one_takes_what_it_had() {
    let mut device = Device::new();
    let id = device.paired();
    device.link.close(id);
    let id = device.connect();
    device.ask(id, 1, "pair", json!({ "program": "other" }));
    device.ask(id, 2, "hello", claude());
    device.does(id, key(3, 4, 0));
    device.decide(Decision::Yes([8; 16]));
    assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
}

#[test]
fn a_key_is_of_the_program_that_pressed_it_last() {
    for lets_go in [true, false] {
        let mut device = Device::new();
        let first = device.paired();
        let second = device.paired_as("codex", [8; 16], ASKS);
        device.does(first, key(2, 4, 0));
        let up = if lets_go { device.send(first, key(3, 4, 1)) } else { vec![] };
        let down = device.send(second, key(2, 4, 0));
        if lets_go {
            device.done(&up);
        }
        device.link.close(first);
        assert_eq!(device.settle(), []);
        device.done(&down);
        device.link.close(second);
        assert_eq!(device.settle(), [Did::Release(InputKey::Ok)]);
    }
}

#[test]
fn a_program_that_comes_through_an_app_is_asked_about_each_time() {
    let mut device = Device::new();
    let cable = device.paired();
    for _ in 0..2 {
        let id = device.link.open(ActorWay::App, ASKS).expect("a free place");
        // What it learned from the app is worth nothing, though it is the secret of a program that is paired.
        device.ask(id, 1, "hello", claude());
        assert_eq!(device.replies(id)[0].1["is_paired"], json!(false));
        let did = device.send(id, delete(2, "/ext/a"));
        assert!(matches!(did[..], [Did::Ask(..)]), "{did:?}");
        device.decide(Decision::Yes([9; 16]));
        assert!(matches!(device.settle()[..], [Did::Do(_)]));
        device.link.close(id);
        device.settle();
    }
    device.link.close(cable);
}
