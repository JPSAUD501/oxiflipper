// SPDX-License-Identifier: GPL-3.0-only

use std::{string::String, vec, vec::Vec};

use oxiflipper_design::Fact;
use oxiflipper_kit::{
    Came, CardId, Family, Layer, MOST_FACTS, News, NfcCard, Part, Role, Technology,
    nfc::{self, Cycles, Frame, Front, Receive, Trouble, a},
};

use super::{as_bytes, news_as_bytes};
use crate::{Families, NfcRequest, Reader, Request, Rest, Wave, read_facts, read_ntag};

/// With a parity of its own and a few bits after the last whole byte, and without either.
fn frames() -> [Frame; 2] {
    let (mut own, mut plain) = (Frame::new(), Frame::new());
    own.push_with_parity(0x01, true);
    own.push_with_parity(0x01, false);
    own.push_bits(0x05, 3);
    plain.extend(&[0x30, 0x04]);
    [own, plain]
}

fn wave(frame: &Frame) -> Wave<'_> {
    Wave::new(frame).expect("it is whole")
}

fn badge() -> NfcCard {
    NfcCard { family: Family::Type4, id: CardId::new(&[1, 2, 3, 4]).expect("four"), kind: Some(([0, 4], 0x20)) }
}

pub fn each_request() -> Vec<Vec<u8>> {
    let [own, plain] = &frames();
    let card = a::Identity { uid: a::Uid::Seven([4, 1, 2, 3, 4, 5, 6]), atqa: [0, 0x44], sak: 0 };
    let fronts = [Front::A(card), Front::F { system: [0x88, 0xB4], number: [1; 8], abilities: [2; 8] }, Front::V];
    let roles = [
        Role::File("/ext/nfc/Casa.nfc"),
        Role::Ntag { id: badge().id, memory: &[3, 0, 0xFE] },
        Role::Id(NfcCard { kind: None, ..badge() }),
        Role::Program { card: badge(), history: b"badge" },
    ];
    let send = |technology, frame, receive| {
        let (gap, within) = (Cycles(1_000), Cycles(70_000));
        NfcRequest::Send { technology, frame: wave(frame), gap, within, receive }
    };
    let mut all = vec![
        NfcRequest::Read(Families::of(&[Family::Slix, Family::Emv])),
        NfcRequest::Save("Casa.nfc"),
        NfcRequest::Answer(&[0x90, 0]),
        NfcRequest::Write("Casa.nfc"),
        NfcRequest::WatchField,
        NfcRequest::HoldField,
        NfcRequest::BeReader,
        send(nfc::Technology::A, own, Receive::Kept),
        send(nfc::Technology::B, plain, Receive::Checked),
        send(nfc::Technology::F, plain, Receive::Checked),
        send(nfc::Technology::V, plain, Receive::Collisions),
        NfcRequest::Reset(Cycles::millis(5)),
        NfcRequest::Prepare { start: &[0x30], answer: Some(wave(own)) },
        NfcRequest::Prepare { start: &[], answer: None },
    ];
    all.extend(roles.into_iter().chain(fronts.map(Role::Frames)).map(NfcRequest::Be));
    let ways = [Technology::A, Technology::B, Technology::F, Technology::V, Technology::PicoPass];
    all.extend(ways.map(NfcRequest::Talk));
    let layers = [Layer::Bare, Layer::Checked, Layer::Command];
    all.extend(layers.map(|layer| NfcRequest::Exchange { layer, say: &[0, 0xA4], most: 264 }));
    let crossed = all.into_iter().map(|request| {
        let bytes = as_bytes(request);
        assert_eq!(Reader::new(&bytes).take(), Ok(request));
        let whole = [as_bytes(Request::Nfc(Rest::FOLLOWS)), bytes].concat();
        // Whoever reads nothing else finds this one, and only this one.
        let Ok(Request::Nfc(rest)) = Reader::new(&whole).take() else { panic!("it is about NFC") };
        let ntag = match request {
            NfcRequest::Be(role @ Role::Ntag { .. }) => Some(role),
            _ => None,
        };
        assert_eq!(read_ntag(rest), ntag);
        whole
    });
    crossed.collect()
}

pub fn each_news() -> Vec<Vec<u8>> {
    let [own, plain] = &frames();
    let news = [
        News::Progress(Part::Nfc, 40),
        News::Gone(Part::Nfc),
        News::Field(Part::Nfc, Some(13_560_000)),
        News::Field(Part::Nfc, None),
        News::Card(badge()),
        News::ReadInPart(badge(), None),
        News::ReadInPart(badge(), Some(Trouble::Gone)),
        News::Asked(&[0, 0xA4]),
        News::Chosen,
        News::Frame(own),
        News::Frame(plain),
    ];
    news.iter().map(news_as_bytes).collect()
}

/// What comes after a step.
pub fn each_answer() -> Vec<Vec<u8>> {
    [Came::Frame, Came::Collision { at: 9 }, Came::Broken, Came::Silence].map(as_bytes).into()
}

#[test]
fn a_frame_crosses_as_it_is_and_never_longer_than_one() {
    let mut longest = Frame::new();
    longest.extend(&[0xA5; 255]);
    longest.push_with_parity(0x01, true);
    for frame in frames().into_iter().chain([Frame::new(), longest]) {
        let bytes = as_bytes(wave(&frame));
        let mut crossed = Frame::short(1, 1);
        Reader::new(&bytes).take::<Wave<'_>>().expect("a frame").put_in(&mut crossed);
        assert_eq!(crossed, frame);
    }
    let mut cut = Frame::new();
    cut.extend(&[0; 257]);
    assert_eq!(Wave::new(&cut), None);
    let too_long = [&[1, 8][..], &[0; 300]].concat();
    assert!(Reader::new(&too_long).take::<Wave<'_>>().is_err());
}

#[test]
fn facts_are_heard_whole_or_not_at_all() {
    let fact = as_bytes(Fact::new("Saldo", "R$ 4,30"));
    let mut heard = Vec::new();
    let mut read = |bytes: &[u8]| read_facts(bytes, &mut |fact| heard.push(String::from(fact.value))).is_ok();
    assert!(read(&fact.repeat(2)));
    assert!(!read(&[&fact[..], &[1]].concat()));
    assert!(!read(&fact.repeat(MOST_FACTS + 1)));
    assert_eq!(heard, ["R$ 4,30"; 2]);
}
