// SPDX-License-Identifier: GPL-3.0-only

//! What an app is by Bluetooth: something of its own, or the serial port of Momentum.

use oxiflipper_bluetooth::{Address, Characteristic, Name, Pairing, Profile, Properties, Security, Size, Uuid, serial};
use oxiflipper_second_core::{Head, Host, Joined, Joiner, Layout, News, Role, Why};

use crate::{
    momentum::{about, host, host_with},
    radio::{Radio, connected, disconnected, paired, written, written_at},
};

const SERVICE: u128 = 0x6e400001_b5a3_f393_e0a9_e50e24dcca9e;
const REFUSED: u8 = 0x46;
const NO_MEMORY: u8 = 0x64;

fn part(number: u16, properties: Properties) -> Characteristic {
    let (uuid, size) = (Uuid::Short(number), Size::UpTo(512));
    Characteristic { uuid, properties, security: Security::Authenticated, size, report: None }
}

/// Channel 0 is told, 1 is written, and 2 is asked for an answer.
fn sensor() -> Host {
    let first = [part(0xAA00, Properties::NOTIFY), part(0xAA01, Properties::WRITE)];
    let second = [part(0xAA02, Properties::INDICATE)];
    let layout = Layout::new([(Uuid::Long(SERVICE), &first[..]), (Uuid::Short(0xAAFF), &second[..])]);
    let profile = Profile {
        address: Address([0x80, 0xE1, 0x26, 4, 5, 6]),
        name: Name::new("Sensor Oracle"),
        service: Uuid::Long(SERVICE),
        appearance: 0x0540,
        pairing: Pairing::CompareCodes,
        keeps_devices: true,
    };
    host_with(Role::Own { profile }, &layout.expect("there is room"))
}

fn with_session(mut host: Host) -> (Radio, Host) {
    let mut radio = Radio::default();
    assert_eq!(radio.talk(&mut host, 0), ["Ready"]);
    radio.tell(&mut host, &connected(6), 0);
    assert_eq!(radio.tell(&mut host, &paired(0), 0), Some(News::Paired));
    radio.asked.clear();
    (radio, host)
}

#[test]
fn an_app_has_its_own_services_and_no_others() {
    let (mut radio, mut host) = (Radio::default(), sensor());
    // Before anybody is there, and before the second core knows the service.
    assert!(host.set(0, &[1, 2]) && !host.set(3, &[1]));
    radio.talk(&mut host, 0);
    let at = radio.asked.iter().position(|line| line.starts_with("service")).expect("it has some");
    assert_eq!(
        radio.asked[at..],
        [
            "service 6e400001-b5a3-f393-e0a9-e50e24dcca9e, places 6",
            "characteristic AA00, up to 512, properties 10, permissions 01, events 00, key 10",
            "characteristic AA01, up to 512, properties 08, permissions 09, events 01, key 10",
            "service AAFF, places 4",
            "characteristic AA02, up to 512, properties 20, permissions 01, events 00, key 10",
            "value AA00, 0102",
            "answers with the name Sensor Oracle",
            "seen every 128 to 160, services 079ECADC240EE5A9E093F3A3B50100406E, name ",
        ]
    );
}

#[test]
fn a_value_is_told_whole_and_stays_when_the_phone_leaves() {
    let (mut radio, mut host) = with_session(sensor());
    assert!(host.set(0, &[7; 300]));
    assert!(!host.set(0, &[8]), "one at a time");
    host.heard(&disconnected(), 5);
    radio.talk(&mut host, 7);
    let values = radio.asked.iter().filter(|line| line.starts_with("value"));
    let values: Vec<&String> = values.collect();
    assert_eq!(values, ["value AA00, 243 bytes at 0 of 300", "value AA00, 57 bytes at 243 of 300, then it is told"]);
    assert!(host.is_free());
}

#[test]
fn a_phone_that_does_not_answer_misses_a_value_and_nothing_else() {
    let (mut radio, mut host) = with_session(sensor());
    // The one before is still on its way, and then it is not.
    radio.refuses.insert(0xFD06, vec![REFUSED, NO_MEMORY]);
    assert!(host.set(2, &[1]));
    assert!(radio.talk(&mut host, 0).is_empty() && !host.is_free());
    let mut now = 0;
    while let Some(deadline) = host.deadline().filter(|_| !host.is_free()) {
        now = deadline;
        assert!(radio.talk(&mut host, now).is_empty());
    }
    assert!((1..100).contains(&now));

    radio.refuses.insert(0xFD06, vec![REFUSED; 1000]);
    assert!(host.set(2, &[2]));
    let missed = std::iter::repeat_with(|| {
        now += 10;
        radio.talk(&mut host, now)
    });
    assert_eq!(missed.take(200).flatten().collect::<Vec<_>>(), ["Missed(2)"]);
    // To nobody it is not tried again.
    host.heard(&disconnected(), now);
    assert!(host.set(2, &[3]));
    assert_eq!(radio.talk(&mut host, now), ["Missed(2)"]);
}

/// The bytes of the news as the firmware lets them wait, and what comes out for the app.
fn joined(joiner: &mut Joiner, news: Option<News<'_>>) -> Option<(u8, Vec<u8>)> {
    let Some(News::Written { channel, starts, goes_on, bytes }) = news else { panic!("{news:?}") };
    let head = Head { channel, length: bytes.len() as u16, starts, goes_on };
    assert_eq!(Head::read(head.bytes()), head);
    match joiner.add(head, bytes) {
        Joined::Whole(channel) => Some((channel, joiner.whole().to_vec())),
        Joined::Piece => None,
        Joined::Broken(channel) => Some((channel, b"broken".to_vec())),
    }
}

#[test]
fn what_was_written_at_once_comes_at_once() {
    let (mut radio, mut host) = with_session(sensor());
    let mut joiner = Joiner::new();
    let place = radio.place("AA01");
    let mut tell = |offset, goes_on, bytes: &[u8]| {
        joined(&mut joiner, radio.tell(&mut host, &written_at(place, offset, goes_on, bytes), 0))
    };
    assert_eq!(tell(0, true, &[1; 240]), None);
    assert_eq!(tell(240, true, &[1; 240]), None);
    assert_eq!(tell(480, false, &[1; 32]), Some((1, vec![1; 512])));
    assert_eq!(tell(0, false, b"next"), Some((1, b"next".to_vec())));
    // The end of one is missing, and then the start.
    assert_eq!(tell(0, true, b"half"), None);
    assert_eq!(tell(0, false, b"whole"), Some((1, b"whole".to_vec())));
    assert_eq!(tell(5, false, b"end"), Some((1, b"broken".to_vec())));
}

#[test]
fn services_that_do_not_fit_are_no_end_of_bluetooth() {
    let (mut radio, mut host) = (Radio::default(), sensor());
    radio.refuses.insert(0xFD04, vec![NO_MEMORY]);
    let news = radio.talk(&mut host, 0);
    assert!(matches!(&news[..], [impossible] if impossible.starts_with("Impossible")), "{news:?}");
    radio.talk(&mut host, 10);
    assert!(host.is_stopped());
}

/// PC Monitor of Momentum sends all it has, whatever the room is.
#[test]
fn a_program_that_does_not_look_at_the_room_keeps_its_session() {
    let profile = serial::profile(Address::of_chip(1), "Monitor", None);
    let (mut radio, mut host) = with_session(host(Role::Serial { profile, about: about(), room: 512 }));
    let receive = radio.place("19ed82ae-ed21-4c9d-4145-228e62fe0000");
    for _ in 0..3 {
        let event = written(receive, &[5; 200]);
        assert!(matches!(radio.tell(&mut host, &event, 0), Some(News::Written { channel: 0, starts: true, .. })));
    }
    assert!(radio.asked.is_empty() && host.longest().is_some());
    host.emptied();
    radio.talk(&mut host, 0);
    assert_eq!(radio.asked, ["value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000200"]);
    assert_eq!(radio.tell(&mut host, &disconnected(), 5), Some(News::Closed(Why::Gone)));
}
