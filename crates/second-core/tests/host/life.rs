// SPDX-License-Identifier: GPL-3.0-only

//! What depends on the order in which things happen, and on time.

use oxiflipper_bluetooth::{Address, AddressKind, Beacon, Pace, Power, RootKeys};
use oxiflipper_second_core::{
    Channel, Code, Found, Host, Kind, Layout, LocalVersion, News, Pattern, Role, Speed, Stack, Test, Unfit,
    Unsupported, Version, Why,
};

use crate::{
    momentum::{host, phone},
    radio::{Radio, answer, bare_of_st, connected, disconnected, next, of_st, pace_changed, paired, written},
};

const LETS_GO: &str = "FC93 010813";

fn code() -> Code {
    Code::from_random(48_213).expect("it is far from the end")
}

/// With a phone that is connected, and that has not proven anything yet.
fn met(interval: u16) -> (Radio, Host) {
    let (mut radio, mut host) = (Radio::default(), phone(1024));
    assert_eq!(radio.talk(&mut host, 0), ["Ready"]);
    radio.tell(&mut host, &connected(interval), 0);
    assert_eq!(radio.asked.pop().as_deref(), Some("FC8D 0108"), "it asks the phone to pair");
    radio.asked.clear();
    (radio, host)
}

fn with_session() -> (Radio, Host) {
    let (mut radio, mut host) = met(6);
    assert_eq!(radio.tell(&mut host, &paired(0), 0), Some(News::Paired));
    radio.asked.clear();
    (radio, host)
}

#[test]
fn the_phone_gets_the_code_that_the_person_reads() {
    let (mut radio, mut host) = met(6);
    assert_eq!(radio.tell(&mut host, &of_st(0x0402, &[]), 0), Some(News::CodeWanted));
    assert!(radio.asked.is_empty(), "nothing is said before there is a code");
    host.show(code());
    radio.talk(&mut host, 0);
    assert_eq!(radio.asked, [format!("FC88 0108{}", crate::radio::hex(&48_213u32.to_le_bytes()))]);
    assert_eq!(code().digits(), [0, 4, 8, 2, 1, 3]);
}

/// The answer of the phone can be on its way when the person says no.
#[test]
fn a_no_ends_the_pairing_even_when_the_phone_was_right() {
    let (mut radio, mut host) = met(6);
    radio.tell(&mut host, &of_st(0x0402, &[]), 0);
    host.show(code());
    radio.talk(&mut host, 0);
    radio.asked.clear();
    host.disconnect();
    radio.talk(&mut host, 0);
    assert_eq!(radio.asked, [LETS_GO]);
    assert_eq!(radio.tell(&mut host, &paired(0), 0), None);
    assert_eq!(host.longest(), None);
    assert_eq!(radio.tell(&mut host, &disconnected(), 0), Some(News::Closed(Why::Asked)));
}

#[test]
fn a_wrong_code_ends_the_link_and_the_device_can_be_found_again() {
    let (mut radio, mut host) = met(6);
    radio.tell(&mut host, &paired(1), 0);
    assert_eq!(radio.asked, ["FC93 010805"]);
    assert_eq!(radio.tell(&mut host, &disconnected(), 100), Some(News::Closed(Why::NotPaired)));
    assert_eq!(host.deadline(), Some(102));
    radio.asked.clear();
    radio.talk(&mut host, 102);
    assert_eq!(radio.asked, ["seen every 128 to 160, services 028230, name Oracle"]);
}

/// The phone forgot this device, and the radio stack did not forget the phone.
#[test]
fn a_phone_that_forgot_the_device_can_pair_again() {
    let (mut radio, mut host) = met(6);
    radio.tell(&mut host, &bare_of_st(0x0405), 0);
    assert_eq!(radio.asked, ["FC95 0108"]);
    assert_eq!(radio.tell(&mut host, &paired(0), 0), Some(News::Paired));
}

/// What ST's core gives as the least and the most, when it is asked for a pace.
fn paces(radio: &mut Radio) -> Vec<String> {
    let asked = std::mem::take(&mut radio.asked);
    asked.iter().filter_map(|line| line.strip_prefix("FD81 0108")).map(|rest| rest[..8].to_owned()).collect()
}

#[test]
fn it_asks_for_the_fastest_first_and_then_for_what_serves() {
    const NO: [u8; 2] = [1, 0];
    // 60 ms, which is too slow to leave.
    let (mut radio, mut host) = met(48);
    assert!(paces(&mut radio).is_empty(), "not before the phone starts to pair");
    radio.tell(&mut host, &bare_of_st(0x0404), 0);
    assert_eq!(paces(&mut radio), ["06000600"]);
    radio.tell(&mut host, &of_st(0x0800, &NO), 0);
    assert_eq!(paces(&mut radio), ["06002400"]);
    radio.tell(&mut host, &pace_changed(24), 0);
    radio.tell(&mut host, &paired(0), 0);
    assert!(paces(&mut radio).is_empty(), "30 ms serve");

    // One that never gives in is left alone.
    let (mut radio, mut host) = met(48);
    radio.tell(&mut host, &bare_of_st(0x0404), 0);
    let asked = (0..20).filter(|_| {
        radio.tell(&mut host, &of_st(0x0800, &NO), 0);
        !paces(&mut radio).is_empty()
    });
    assert!(asked.count() < 5);
}

#[test]
fn nothing_is_lost_when_the_second_core_is_full() {
    let (mut radio, mut host) = with_session();
    radio.tell(&mut host, &of_st(0x0C03, &414u16.to_le_bytes()), 0);
    assert!(host.send(&[7; 300]));
    // The second piece does not get in at first.
    radio.refuses.insert(0xFD2C, vec![0x64, 0]);
    radio.talk(&mut host, 0);
    let deadline = host.deadline().expect("it tries again");
    assert!(deadline <= 20 && next(&mut host, deadline - 1).is_none());
    radio.talk(&mut host, deadline);
    let name = "value 19ed82ae-ed21-4c9d-4145-228e61fe0000";
    let second = format!("{name}, 57 bytes at 243 of 300, then an indication");
    assert_eq!(radio.asked, [format!("{name}, 243 bytes at 0 of 300"), second.clone(), second]);
}

#[test]
fn a_phone_that_does_not_say_that_it_got_a_message_is_let_go() {
    let (mut radio, mut host) = with_session();
    assert!(host.send(b"hello"));
    radio.talk(&mut host, 0);
    radio.asked.clear();
    assert!(!host.send(b"again"));
    assert_eq!(host.deadline(), Some(30_000));
    radio.talk(&mut host, 30_000);
    assert_eq!(radio.asked, [LETS_GO]);
    assert_eq!(radio.tell(&mut host, &disconnected(), 30_010), Some(News::Closed(Why::Silent)));
    assert!(host.is_free());
}

#[test]
fn a_phone_can_leave_while_something_is_said_about_it() {
    let (mut radio, mut host) = with_session();
    assert!(host.send(b"hello"));
    let packet = next(&mut host, 0).expect("the message");
    assert_eq!(host.heard(&disconnected(), 5), Some(News::Closed(Why::Gone)));
    assert!(next(&mut host, 5).is_none(), "one command at a time");
    // There is no such link any more.
    assert_eq!(host.heard(&answer(packet, 0x02, &[]), 5), None);
    radio.talk(&mut host, 7);
    assert_eq!(
        radio.asked,
        [
            "value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000000",
            "value 19ed82ae-ed21-4c9d-4145-228e64fe0000, 00000000",
            "seen every 128 to 160, services 028230, name Oracle",
        ]
    );
}

#[test]
fn it_stops_in_order_at_any_point() {
    let (mut radio, mut host) = with_session();
    host.stop(0);
    radio.talk(&mut host, 0);
    assert_eq!(radio.asked, [LETS_GO]);
    radio.asked.clear();
    radio.tell(&mut host, &disconnected(), 20);
    assert_eq!(radio.asked.last().map(String::as_str), Some("0C03 "));
    assert!(host.is_stopped());

    // The other side does not answer any more.
    let (mut radio, mut host) = with_session();
    host.stop(0);
    radio.talk(&mut host, 0);
    assert!(!host.is_stopped());
    let end = host.deadline().expect("it does not wait for ever");
    radio.talk(&mut host, end);
    assert!(host.is_stopped());

    // Between a command of the start and its answer.
    let mut host = phone(1024);
    let packet = next(&mut host, 0).expect("the first command");
    host.stop(0);
    assert_eq!(host.heard(&answer(packet, 0, &[]), 0), None);
    Radio::default().talk(&mut host, 0);
    assert!(host.is_stopped());
}

#[test]
fn a_test_of_the_radio_leaves_the_power_as_it_was() {
    let channel = Channel::new(19).expect("it is one of the 40");
    let carrier = Test::Carrier { channel, power: Power::up_to_dbm(6) };
    let sending = Test::Send { channel, pattern: Pattern::FourAndFour, speed: Speed::TwoMegabits };
    assert_eq!(host(Role::Alone).test(Some(carrier)), Err(Unsupported), "the light stack has none");

    let keys = RootKeys { encryption: [0; 16], identity: [0; 16] };
    let (mut radio, mut host) = (Radio::default(), Host::new(Role::Alone, &Layout::EMPTY, keys, 0, Kind::Full));
    radio.talk(&mut host, 0);
    radio.asked.clear();
    assert_eq!(host.test(Some(carrier)), Ok(()));
    radio.talk(&mut host, 0);
    assert_eq!(host.test(Some(sending)), Ok(()));
    radio.talk(&mut host, 0);
    assert_eq!(host.test(None), Ok(()));
    let stop = next(&mut host, 0).expect("the end of the test");
    host.heard(&answer(stop, 0, &[0, 0]), 0);
    let count = next(&mut host, 0).expect("how many there were");
    assert_eq!(count, 0xFC14);
    assert_eq!(host.heard(&answer(count, 0, &[0x10, 0x27, 0, 0]), 0), Some(News::Counted(10_000)));
    assert_eq!(radio.asked, ["power 1F, high 1", "FC15 1300", "FC16 ", "power 19, high 1", "2034 13250102"]);
    assert!(next(&mut host, 0).is_none());
}

#[test]
fn it_reads_which_controller_answers() {
    let (mut radio, mut host) = with_session();
    host.ask_version();
    let asked = next(&mut host, 0).expect("the question");
    assert_eq!(asked, 0x1001);
    // The numbers of a real one, as Momentum prints them.
    host.heard(&answer(asked, 0, &[12, 0x35, 0x01, 12, 0x30, 0, 0x01, 0x21]), 0);
    let version = LocalVersion { status: 0, hci: 12, hci_revision: 309, link: 12, maker: 48, link_revision: 8_449 };
    assert_eq!(host.take_version(), Some(version));
    assert_eq!((host.take_version(), radio.talk(&mut host, 0).len()), (None, 0));
}

/// Upstream looks at the second number alone, and would refuse 2.0.
#[test]
fn what_the_second_core_says_about_itself() {
    const LIGHT: u32 = 3;
    let read = |said: &[u32]| {
        let mut words = [0; Found::WORDS];
        words[..said.len()].copy_from_slice(said);
        Found::read(&words)
    };
    let running = |version: u32, kind: u32| read(&[0, 0x0102_0000, 0, 0, version, 0x0000_0A00, kind]);
    let check = |version, kind| running(version, kind).stack.expect("there is one").check();
    assert_eq!(check(0x0114_0001, LIGHT), Ok(()));
    assert_eq!(check(0x0200_0001, LIGHT), Ok(()));
    assert_eq!(check(0x010B_0501, LIGHT), Err(Unfit::TooOld));
    assert_eq!(check(0x0114_0001, 2), Err(Unfit::OtherKind));
    assert_eq!(running(0, 0).stack, None);
    // The same, as the installer says it.
    let found = read(&[0xA946_56B9, 0, 0, 0x0102_0000, 0, 0x0114_0001, 0, LIGHT]);
    assert_eq!(found.installer, Version { major: 1, minor: 2, patch: 0 });
    assert!(matches!(found.stack, Some(Stack { version: Version { major: 1, minor: 20, patch: 0 }, .. })));
}

#[test]
fn what_comes_before_the_phone_proved_itself_is_nothing() {
    let (mut radio, mut host) = met(6);
    let receive = radio.place("19ed82ae-ed21-4c9d-4145-228e62fe0000");
    assert_eq!(radio.tell(&mut host, &written(receive, b"hello"), 0), None);
    assert!(!host.send(b"hello"));
}

#[test]
fn a_beacon_that_the_second_core_refuses_is_told_and_not_asked_for_again() {
    const UNKNOWN_COMMAND: u8 = 1;
    let (mut radio, mut host) = (Radio::default(), host(Role::Alone));
    radio.talk(&mut host, 0);
    let address = Address([0xC0, 1, 2, 3, 4, 5]);
    let (pace, power) = (Pace::between(200, 300), Power::up_to_dbm(0));
    let beacon = Beacon::new(address, AddressKind::RandomStatic, pace, power, &[2, 0xFF, 1]);
    radio.refuses.insert(0xFCB0, vec![UNKNOWN_COMMAND]);
    host.beacon(beacon);
    assert_eq!(radio.talk(&mut host, 0), ["BeaconRefused"]);
    assert!(host.beacon_on().is_none() && next(&mut host, 0).is_none());
    host.beacon(beacon);
    assert!(radio.talk(&mut host, 0).is_empty());
    assert_eq!(host.beacon_on(), beacon.as_ref());
}
