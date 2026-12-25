// SPDX-License-Identifier: GPL-3.0-only

//! How programs share the cable. The rules are those that Google's own test of a key checks (`HIDTest.cc`), which
//! `tools/u2f-clients` runs whole.

mod support;

use oxiflipper_golden::{Golden, folder};
use oxiflipper_u2f::{Hid, LONGEST, Packet, REPORT_MAP, Received};
use proptest::prelude::*;

const EVERYONE: u32 = u32::MAX;

const PING: u8 = 0x81;
const MESSAGE: u8 = 0x83;
const LOCK: u8 = 0x84;
const INIT: u8 = 0x86;
const WINK: u8 = 0x88;
const ERROR: u8 = 0xBF;

const WRONG_PARAMETER: u8 = 2;
const WRONG_LENGTH: u8 = 3;
const WRONG_ORDER: u8 = 4;
const TOO_LATE: u8 = 5;
const BUSY: u8 = 6;

/// A packet that starts a message of this length.
fn first(channel: u32, command: u8, length: usize, data: &[u8]) -> Packet {
    let mut packet = [0; 64];
    packet[..4].copy_from_slice(&channel.to_be_bytes());
    packet[4] = command;
    packet[5..7].copy_from_slice(&(length as u16).to_be_bytes());
    packet[7..7 + data.len()].copy_from_slice(data);
    packet
}

fn next(channel: u32, place: u8, data: &[u8]) -> Packet {
    let mut packet = [0; 64];
    packet[..4].copy_from_slice(&channel.to_be_bytes());
    packet[4] = place;
    packet[5..5 + data.len()].copy_from_slice(data);
    packet
}

/// A whole message, in as many packets as it takes.
fn whole(channel: u32, command: u8, data: &[u8]) -> Vec<Packet> {
    let (start, rest) = data.split_at(data.len().min(57));
    let rest = rest.chunks(59).enumerate().map(|(place, data)| next(channel, place as u8, data));
    [first(channel, command, data.len(), start)].into_iter().chain(rest).collect()
}

fn error(channel: u32, why: u8) -> Vec<Packet> {
    whole(channel, ERROR, &[why])
}

/// The answers, where a message for the key is answered with itself.
fn send(hid: &mut Hid, packets: &[Packet], now: u64) -> Vec<Packet> {
    let mut answers = Vec::new();
    for packet in packets {
        match hid.receive(packet, now) {
            Received::Nothing => {}
            Received::Answer(packets) | Received::Wink(packets) => answers.extend(packets),
            Received::Message(message) => {
                let length = message.length;
                answers.extend(message.answer(length));
            }
        }
    }
    answers
}

#[test]
fn a_message_of_any_length_comes_back_whole() {
    let mut hid = Hid::new(1);
    let data: Vec<u8> = (0..LONGEST).map(|at| (at % 251) as u8).collect();
    for length in [0, 1, 56, 57, 58, 57 + 59, 57 + 59 + 1, LONGEST - 1, LONGEST] {
        for command in [PING, MESSAGE] {
            let message = whole(5, command, &data[..length]);
            assert_eq!(send(&mut hid, &message, 0), message, "{length}");
        }
    }
    assert_eq!(send(&mut hid, &[first(5, PING, LONGEST + 1, &[])], 0), error(5, WRONG_LENGTH));
}

#[test]
fn a_program_that_comes_in_between_waits_and_the_first_one_is_not_disturbed() {
    let mut hid = Hid::new(1);
    let [mine, theirs] = [1, 2].map(|channel| whole(channel, PING, &[7; 150]));
    assert!(send(&mut hid, &mine[..2], 0).is_empty());
    assert_eq!(send(&mut hid, &theirs, 0), error(2, BUSY));
    let channel = send(&mut hid, &whole(EVERYONE, INIT, &[9; 8]), 0);
    assert_eq!(channel[0][..15], first(EVERYONE, INIT, 17, &[9; 8])[..15]);
    assert_eq!(send(&mut hid, &mine[2..], 0), mine);
}

#[test]
fn a_program_can_start_over_in_the_middle() {
    let mut hid = Hid::new(1);
    let message = whole(3, PING, &[7; 150]);
    send(&mut hid, &message[..2], 0);
    let answer = send(&mut hid, &whole(3, INIT, &[9; 8]), 0);
    assert_eq!(answer[0][15..19], 3u32.to_be_bytes(), "it keeps its channel");
    assert!(send(&mut hid, &message[2..], 0).is_empty(), "what is left of the old one is dropped");
    assert_eq!(send(&mut hid, &message, 0), message);
}

#[test]
fn a_message_out_of_order_ends_with_an_error() {
    let message = whole(3, PING, &[7; 150]);
    for (then, answers) in [(message[2], 1), (message[0], 1), (next(4, 0, &[]), 0)] {
        let mut hid = Hid::new(1);
        send(&mut hid, &message[..1], 0);
        let answer = send(&mut hid, &[then], 0);
        assert_eq!(answer, error(3, WRONG_ORDER)[..answers]);
        // Only then is there nothing left that could be late.
        assert_eq!(hid.tick(10_000).is_none(), answers == 1);
    }
}

#[test]
fn a_message_that_stops_is_given_up_and_the_next_one_works() {
    let mut hid = Hid::new(1);
    let message = whole(3, PING, &[7; 150]);
    assert_eq!(hid.wakes_at(), None);
    send(&mut hid, &message[..1], 1000);
    send(&mut hid, &message[1..2], 1400);
    let late = hid.wakes_at().expect("it waits for the rest");
    // Google's test wants to hear of it after 0.4 seconds at the least and 1 at the most.
    assert!((1800..=2400).contains(&late));
    assert_eq!(hid.tick(late - 1), None);
    assert_eq!(hid.tick(late).as_slice(), error(3, TOO_LATE));
    assert_eq!((hid.tick(late), hid.wakes_at()), (None, None));
    assert_eq!(send(&mut hid, &message, late), message);
}

#[test]
fn a_lock_keeps_the_others_out_until_its_time_is_over() {
    let mut hid = Hid::new(1);
    let [mine, theirs] = [1, 2].map(|channel| whole(channel, PING, &[7; 3]));
    let lock = |seconds| whole(1, LOCK, &[seconds]);
    let locked = whole(1, LOCK, &[]);

    assert_eq!(send(&mut hid, &lock(3), 0), locked);
    assert_eq!(send(&mut hid, &theirs, 2999), error(2, BUSY));
    // Each message of whoever has it starts the time again.
    assert_eq!(send(&mut hid, &mine, 2999), mine);
    assert_eq!(send(&mut hid, &theirs, 5998), error(2, BUSY));
    assert_eq!(send(&mut hid, &theirs, 5999), theirs);
    // Once it is over it stays over.
    assert_eq!(send(&mut hid, &mine, 6000), mine);
    assert_eq!(send(&mut hid, &theirs, 6001), theirs);

    send(&mut hid, &lock(10), 7000);
    assert_eq!(send(&mut hid, &lock(0), 7001), locked);
    assert_eq!(send(&mut hid, &theirs, 7002), theirs);
    assert_eq!(send(&mut hid, &lock(11), 7003), error(1, WRONG_PARAMETER));
}

#[test]
fn no_two_programs_get_the_same_channel() {
    // Neither of the two that mean something, when the numbers start again.
    let mut hid = Hid::new(u32::MAX - 1);
    let mut channel = || {
        let answer = send(&mut hid, &whole(EVERYONE, INIT, &[9; 8]), 0);
        u32::from_be_bytes(answer[0][15..19].try_into().expect("four bytes"))
    };
    assert_eq!([(); 3].map(|()| channel()), [u32::MAX - 1, 1, 2]);
}

/// Programs find a key by these bytes, so they are the same as upstream's.
#[test]
fn a_computer_sees_the_same_device() {
    let path = folder().join("u2f/describe.golden");
    let golden = Golden::parse(&std::fs::read_to_string(path).expect("it is recorded"));
    assert_eq!(golden.cases()[0].hex("report_map"), REPORT_MAP);
}

proptest! {
    /// Any program can put anything on the cable. The key goes on, and a program that starts over is served.
    #[test]
    fn whatever_comes_the_next_program_is_served(
        packets in prop::collection::vec(
            (0u32..3, prop_oneof![0x80u8..0x8A, 0u8..4], prop::collection::vec(any::<u8>(), 59)), 0..40,
        ),
    ) {
        let mut hid = Hid::new(1);
        let mut now = 0;
        for (channel, kind, data) in packets {
            now += u64::from(data[0]);
            if let Some(late) = hid.tick(now) {
                prop_assert_eq!(late[4], ERROR);
            }
            for answer in send(&mut hid, &[next(channel, kind, &data)], now) {
                prop_assert_eq!(&answer[..4], &channel.to_be_bytes());
            }
        }
        now += 60_000;
        hid.tick(now);
        let wink = whole(9, WINK, &[]);
        prop_assert_eq!(send(&mut hid, &wink, now), wink);
    }
}
