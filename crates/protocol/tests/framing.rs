// SPDX-License-Identifier: GPL-3.0-only

//! Where messages start and end, also when they are cut badly, too long, or not messages.

use oxiflipper_protocol::{
    Broken, Envelope, Frame, Full, Inbox, LARGEST, Outbox,
    bluetooth::{Credit, Overrun},
    pb::{HeardMain, HeardMainContent, SaidMain, SaidMainContent},
    read, system,
};

fn ping(length: usize) -> Vec<u8> {
    // command_id 7, and a ping of zeros.
    let varint =
        |number: usize| [(number & 0x7F | 0x80) as u8, (number >> 7 & 0x7F | 0x80) as u8, (number >> 14) as u8];
    let data = [&[0x0A][..], &varint(length), &vec![0; length]].concat();
    let main = [&[0x08, 7, 0x2A][..], &varint(data.len()), &data].concat();
    [&varint(main.len())[..], &main].concat()
}

#[test]
fn two_messages_in_one_piece_are_two() {
    let bytes = [ping(3), ping(5)].concat();
    let mut inbox = Inbox::new();
    let first = inbox.feed(&bytes);
    assert_eq!(first, ping(3).len());
    // The first one stays until it was acted on.
    assert_eq!(inbox.feed(&bytes[first..]), 0);
    inbox.clear();
    assert_eq!(inbox.feed(&bytes[first..]), ping(5).len());
    assert!(matches!(inbox.frame(), Frame::Whole(_)));
}

#[test]
fn a_message_that_is_too_long_does_not_hurt_the_next_one() {
    let mut inbox = Inbox::new();
    let long = ping(LARGEST);
    let mut taken = 0;
    for piece in long.chunks(64) {
        assert_eq!(inbox.frame(), Frame::Coming);
        taken += inbox.feed(piece);
    }
    assert_eq!(taken, long.len());
    let Frame::TooLong(start) = inbox.frame() else { panic!("{:?}", inbox.frame()) };
    assert_eq!(Envelope::read(start), Envelope { command_id: 7, has_next: false, content: Some(5) });
    inbox.clear();
    inbox.feed(&ping(1));
    assert!(matches!(inbox.frame(), Frame::Whole(_)));
}

#[test]
fn what_is_no_message_is_told_from_one_that_is_too_long() {
    // The length of 4 GB, and one that never ends.
    for bytes in [[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], [0x80; 5]] {
        let mut inbox = Inbox::new();
        assert_eq!(inbox.feed(&bytes), bytes.len());
        assert_eq!(inbox.frame(), Frame::Broken);
    }
}

#[test]
fn a_reader_takes_what_a_newer_program_adds() {
    let mut main = HeardMain::default();
    // Field 9 of a ping, and a content that nobody has.
    assert_eq!(read(&[0x08, 1, 0x2A, 5, 0x48, 9, 0x0A, 1, b'a'], &mut main), Ok(()));
    assert_eq!(main.content, HeardMainContent::SystemPingRequest(system::PingRequest { data: b"a" }));
    let unknown = [0x08, 1, 0xA2, 0x1F, 0];
    let mut main = HeardMain::default();
    assert_eq!(read(&unknown, &mut main), Ok(()));
    assert_eq!(main.content, HeardMainContent::Unknown);
    assert_eq!(Envelope::read(&unknown), Envelope { command_id: 1, has_next: false, content: Some(500) });
}

#[test]
fn a_reader_refuses_what_is_cut_or_has_another_type() {
    let cases: [(&[u8], Broken); 6] = [
        // It ends in the middle of the ping, and in the middle of a number.
        (&[0x2A, 9, 0x0A], Broken::Wire),
        (&[0x08, 0x80], Broken::Wire),
        // A command_id that is a text, a field with no number, and a group.
        (&[0x0A, 1, 1], Broken::Wire),
        (&[0x00, 1], Broken::Wire),
        (&[0x0B], Broken::Wire),
        // A key that no Flipper has.
        (&[0xBA, 1, 2, 0x08, 9], Broken::Value),
    ];
    for (bytes, broken) in cases {
        assert_eq!(read(bytes, &mut HeardMain::default()), Err(broken), "{bytes:02x?}");
    }
}

#[test]
fn a_message_that_does_not_fit_leaves_those_that_wait_as_they_are() {
    let data = [b'x'; 1024];
    let pong = |length| SaidMain {
        content: SaidMainContent::SystemPingResponse(system::PingResponse { data: &data[..length] }),
        ..SaidMain::default()
    };
    let mut outbox = Outbox::new();
    assert_eq!(outbox.put(&pong(100)), Ok(()));
    assert_eq!(outbox.put(&pong(1024)), Err(Full));
    let mut sent = Vec::new();
    let mut packet = [0; 64];
    while !outbox.is_empty() {
        let length = outbox.take(&mut packet);
        sent.extend_from_slice(&packet[..length]);
    }
    assert_eq!(sent, [&[104, 0x32, 102, 0x0A, 100][..], &data[..100]].concat());
    assert_eq!(outbox.put(&pong(1024)), Ok(()));
}

#[test]
fn a_phone_has_room_again_only_after_it_used_all_of_it() {
    let mut credit = Credit::new(1024);
    assert_eq!(credit.value(), [0, 0, 4, 0]);
    assert_eq!(credit.received(1000), Ok(()));
    assert!(!credit.emptied());
    assert_eq!(credit.received(24), Ok(()));
    assert!(credit.emptied());
    assert_eq!(credit.received(1025), Err(Overrun));
}
