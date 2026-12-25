// SPDX-License-Identifier: GPL-3.0-only

//! The same modules on our host and on Momentum's own worker, moment by moment.

use std::collections::VecDeque;
use std::mem;

use oxiflipper_expansion::{End, Port, Power, Reader};
use oxiflipper_golden::{Case, open};

use crate::flipper::{Did, Flipper, Sessions};

/// Momentum opens the port as fast as it can, and the times are counted from there. Ours waits until the call is over.
const CALL: u64 = 3;

/// One that takes what it has room for, and says what the case tells it to.
struct Scripted {
    is_refused: bool,
    room: usize,
    is_open: bool,
    says: VecDeque<u8>,
}

impl Sessions for Scripted {
    fn open(&mut self) -> bool {
        self.is_open = !self.is_refused;
        self.is_open
    }

    fn close(&mut self) {
        self.is_open = false;
        self.says.clear();
    }

    fn take(&mut self, bytes: &[u8]) -> usize {
        let taken = bytes.len().min(self.room);
        self.room -= taken;
        taken
    }

    fn give(&mut self, room: &mut [u8]) -> usize {
        let length = room.len().min(self.says.len());
        for (place, byte) in room.iter_mut().zip(self.says.drain(..length)) {
            *place = byte;
        }
        length
    }
}

/// What the module did, and what a driver did for it.
struct Played {
    did: Vec<(u64, Kind, String)>,
    /// None when the module did not get as far as being connected.
    end: Option<End>,
    /// The time of the end.
    at: u64,
    /// It stopped in what a frame carries, after the first byte of that.
    is_cut: bool,
}

/// Things of the same moment are compared in this order, and those of one kind in the order in which they happened. A
/// heartbeat, a status and a change of the speed are one kind: which one goes first is what a module sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Connected,
    Power,
    Session,
    Heard,
    Line,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|place| u8::from_str_radix(&hex[place..place + 2], 16).expect("it is hex")).collect()
}

fn at(value: &str) -> (u64, &str) {
    let (at, value) = value.split_once(' ').unwrap_or((value, ""));
    (at.parse().expect("it is a time"), value)
}

fn played_by_momentum(case: &Case) -> (Vec<(u64, Kind, String)>, u64) {
    let mut did = Vec::new();
    let mut speed = "";
    for (key, value) in case.fields() {
        let kind = match key {
            "connected" => Kind::Connected,
            "5 V on" | "5 V off" => Kind::Power,
            "open" | "close" => Kind::Session,
            "heard" => Kind::Heard,
            "speed" | "out" => Kind::Line,
            _ => continue,
        };
        let (at, value) = at(value);
        // Data with nothing in it is no news for a session, and the speed that the port has is none for the port.
        let is_no_news = match key {
            "heard" => value.is_empty(),
            "speed" => mem::replace(&mut speed, value) == value,
            _ => false,
        };
        if !is_no_news {
            did.push((at, kind, format!("{key} {value}").trim_end().to_owned()));
        }
    }
    did.sort_by_key(|(at, kind, _)| (*at, *kind));
    (did, at(case.get("end")).0)
}

fn play(case: &Case) -> Played {
    let session = case.find("session");
    let room = session.and_then(|session| session.parse().ok()).unwrap_or(usize::MAX);
    let is_refused = session == Some("refused");
    let mut flipper = Flipper::new(Scripted { is_refused, room, is_open: false, says: VecDeque::new() });
    flipper.called();
    let mut fed = Vec::new();
    for (key, value) in case.fields().filter(|(key, _)| ["in", "noise", "say"].contains(key)) {
        let (at, value) = at(value);
        flipper.wait(at + CALL);
        if flipper.did[1..].iter().any(|(_, did)| *did == Did::Listens) {
            break;
        }
        match key {
            "in" => {
                fed.extend(bytes(value));
                // At any speed that a module asks for, there is time to answer between two bytes.
                bytes(value).iter().for_each(|&byte| flipper.hears(&[byte]));
            }
            "noise" => flipper.hears_noise(),
            _ => {
                if flipper.sessions.is_open {
                    flipper.sessions.says.extend(bytes(value));
                }
                flipper.settle();
            }
        }
    }
    flipper.wait(u64::from(u32::MAX));

    let mut did = Vec::new();
    let mut end = None;
    let mut ended_at = 0;
    for (at, what) in flipper.did.into_iter().skip(1) {
        let at = at - CALL;
        did.push(match what {
            Did::Connected => (at, Kind::Connected, "connected".to_owned()),
            Did::Power(Power::On) => (at, Kind::Power, "5 V on".to_owned()),
            Did::Power(Power::Off) => (at, Kind::Power, "5 V off".to_owned()),
            Did::Opened => (at, Kind::Session, "open".to_owned()),
            Did::Closed => (at, Kind::Session, "close".to_owned()),
            Did::Heard(bytes) => (at, Kind::Heard, format!("heard {}", hex(&bytes))),
            Did::Speed(speed) => (at, Kind::Line, format!("speed {speed}")),
            Did::Sent(packet) => (at, Kind::Line, format!("out {}", hex(&packet))),
            // Momentum leaves them on, whatever they were before.
            Did::Power(Power::AsBefore) | Did::Frees => continue,
            Did::Gone(why) => {
                end = Some(why);
                continue;
            }
            Did::Listens => {
                ended_at = at;
                continue;
            }
        });
    }
    did.sort_by_key(|(at, kind, _)| (*at, *kind));
    Played { did, end, at: ended_at, is_cut: stops_in_content(&fed) }
}

fn compare(case: &Case) {
    let ours = play(case);
    let (momentum, end) = played_by_momentum(case);
    let name = case.name();
    if let Some((_, rest, why, at)) = DIFFERENT.iter().find(|(other, ..)| *other == name) {
        assert_ne!((&ours.did, ours.at), (&momentum, end), "{name} is not different any more");
        let same = ours.did.iter().zip(&momentum).take_while(|(ours, momentum)| ours == momentum).count();
        let parted: Vec<String> = ours.did[same..].iter().map(|(at, _, did)| format!("{at} {did}")).collect();
        assert_eq!(
            (parted.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), ours.end),
            (*rest, Some(*why)),
            "{name}"
        );
        assert_eq!(ours.at, *at, "{name}");
    } else if ours.is_cut && matches!(ours.end, None | Some(End::Silent | End::Line | End::Unconfirmed)) {
        // It hears no silence and no noise after the first byte of what a frame carries: it takes what came for all of it,
        // and waits for the checksum for another quarter of a second.
        let before =
            |did: &[(u64, Kind, String)]| -> Vec<_> { did.iter().filter(|(at, ..)| *at < ours.at).cloned().collect() };
        assert_eq!(before(&ours.did), before(&momentum), "{name}");
        assert!(ours.at <= end, "{name}");
    } else {
        assert_eq!((ours.did, ours.at), (momentum, end), "{name}");
    }
}

/// Whether these bytes stop after the first byte of what a frame carries, and before the last one.
fn stops_in_content(bytes: &[u8]) -> bool {
    let mut reader = Reader::new();
    let mut start = 0;
    for (place, &byte) in bytes.iter().enumerate() {
        match reader.read(byte) {
            Ok(None) => {}
            Ok(Some(_)) => start = place + 1,
            Err(_) => return false,
        }
    }
    match bytes[start..] {
        [3, ref speed @ ..] => (1..4).contains(&speed.len()),
        [5, length, ref data @ ..] => (1..usize::from(length)).contains(&data.len()),
        _ => false,
    }
}

/// Where we do something else on purpose: what we do from there on, why we end it, and when.
const DIFFERENT: &[(&str, &[&str], End, u64)] = &[
    // It just stops answering, and the module calls again for ever. A module that is told can do something else.
    ("a session that is refused", &["36 out 020103", "141 out 0101"], End::Silent, 391),
    // It loses what the session does not take in a quarter of a second, and hears nothing meanwhile. Here it waits.
    ("a session that takes no more", &["246 out 0101", "496 close"], End::Silent, 496),
    // The module confirms a message and closes the session, and both cross on the line. That is nobody's mistake.
    ("a status comes when its session is closed", &["52 out 0101"], End::Silent, 302),
];

#[test]
fn a_module_is_served_as_momentum_does_or_better() {
    let golden = open("expansion/talks");
    golden.cases().iter().for_each(compare);
    for (name, ..) in DIFFERENT {
        assert!(golden.cases().iter().any(|case| case.name() == *name), "there is no case {name}");
    }
}

#[test]
fn the_port_that_a_person_chose_there_is_the_one_here() {
    for case in open("expansion/settings").cases() {
        let momentum = match case.get("port") {
            "0" => Some(Port::Usart),
            "1" => Some(Port::Lpuart),
            _ => None,
        };
        assert_eq!(Port::from_momentum(&case.quoted("file")), momentum, "{}", case.name());
    }
}
