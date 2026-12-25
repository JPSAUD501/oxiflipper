// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_nfc::{
    Ask, Bytes, Card, Checksum, Chosen, Cycles, Dialog, Frame, Protocol, Question, Reaction, Reader, Scan, Seen, Tag,
    Technology, Told, Trouble, a,
    air::{self, Habits, Harm},
    apdu, b,
    blocks::{self, Answering, Application, Asking, Ats, Introduced, Message, Next, Talk, Work},
    file::{self, Head, HeadReader, Load},
    frame::odd_parity,
};

type FromA = a::Reader<Family>;
type FromB = b::Reader<Family>;
type BlocksA = a::Reader<Asking<Family>>;
type BlocksB = b::Reader<Asking<Family>>;
type Other = Habits<b::Chip<Family>>;

pub fn call() {
    keep![FromA::new, FromA::identity, FromA::result, FromA::dialog, FromA::into_dialog, FromA::next, FromA::heard];
    keep![FromB::new, FromB::next, FromB::heard, FromA::is_crowded, then];
    keep![BlocksA::next, BlocksA::heard, BlocksB::next, BlocksB::heard];
    keep![Asking::<Family>::new, Asking::<Family>::ats, Asking::<Family>::talk, Asking::<Family>::into_talk, then_talk];
    keep![a::Uid::new, a::Uid::bytes, a::Uid::is_random, a::Identity::has_blocks, b::Identity::has_blocks];
    keep![a::answer_after, a::Chip::<Family>::new, a::Chip::<Family>::tag, a::Chip::<Family>::is_chosen];
    keep![<a::Chip<Family> as Card>::heard, <a::Chip<Family> as Card>::chosen, <a::Chip<Family> as Card>::field_lost];
    keep![<b::Chip<Family> as Card>::heard, <b::Chip<Family> as Card>::chosen, <b::Chip<Family> as Card>::field_lost];
    keep![b::Chip::<Family>::new, b::Chip::<Family>::tag];
    keep![Answering::<Family>::new, Answering::<Family>::application];
    keep![<a::Chip<Answering<Family>> as Card>::heard, <b::Chip<Answering<Family>> as Card>::heard];
    keep![Ats::new, Ats::t0, Ats::ta, Ats::tb, Ats::tc, Ats::historical];
    keep![apdu::Status::end, apdu::answer, apdu::Command::select, apdu::Command::write, apdu::Command::read];
    keep![HeadReader::new, HeadReader::read, HeadReader::missing, file::bytes::<10>, load];
    keep![a::Loading::identity, b::Loading::identity, blocks::Loading::card];
    keep![<a::Loading as Load>::open, <a::Loading as Load>::read, <a::Loading as Load>::finish];
    keep![<b::Loading as Load>::open, <b::Loading as Load>::read, <b::Loading as Load>::finish];
    keep![<blocks::Loading as Load>::open, <blocks::Loading as Load>::read, <blocks::Loading as Load>::finish];
    keep![HeadReader::default, Question::raw, Bytes::<10>::eq];
    // The air is for tests, also of the families in other crates. The device never needs it.
    keep![meet, Other::new, <Other as Card>::heard, <Other as Card>::chosen, <Other as Card>::field_lost];
    keep![<() as Tag>::chosen, <() as Tag>::told, <() as Talk>::chosen, <() as Talk>::ask, <() as Talk>::told];
    keep![<() as Dialog<u8>>::chosen, <() as Dialog<u8>>::ask, <() as Dialog<u8>>::told];
    keep![save_a, save_b, save_blocks_a, save_blocks_b, missing, found];
    keep![Protocol::name, Protocol::parent, Protocol::is_above, Protocol::named, Protocol::with_old_name];
    keep![
        Scan::new,
        Scan::next,
        Scan::tried,
        Seen::<64>::new,
        Seen::<64>::mark,
        Seen::<64>::has,
        Seen::<64>::total,
        Seen::<64>::count,
        Seen::<64>::is_whole
    ];
    keep![Frame::new, Frame::short, Frame::clear, Frame::push, Frame::extend, Frame::push_bit, Frame::push_bits];
    keep![Frame::push_with_parity, Frame::bytes, Frame::bits, Frame::bit, Frame::is_whole, Frame::has_own_parity];
    keep![Frame::parity, Frame::is_cut, receive, Frame::from_stream, Frame::to_stream, odd_parity];
    keep![Checksum::of, Frame::push_checksum, Frame::checked, Cycles::micros, Cycles::millis, Cycles::plus];
    keep![Bytes::<10>::new, Bytes::<10>::clear, Bytes::<10>::push, Bytes::<10>::extend, Bytes::<10>::is_cut];
}

fn meet(
    reader: &mut a::Reader<()>,
    cards: &mut [(Technology, &mut dyn Card)],
    harm: &mut dyn FnMut(&Frame) -> Harm,
    steps: usize,
) -> bool {
    air::meet(reader, cards, harm, steps)
}

fn then(session: a::Reader<()>) -> FromA {
    session.then(|(), card| Family(card.is_some()))
}

fn then_talk(asking: Asking<()>) -> Asking<Family> {
    asking.then(|(), ats| Family(ats.t0().is_some()))
}

fn load(text: &[u8], protocol: Protocol, card: &mut dyn Load) -> Result<Head, oxiflipper_files::Error> {
    file::load(text, protocol, card)
}

fn save_a(card: &a::Identity, out: &mut [u8]) -> usize {
    file::save(card).fill(out)
}

fn save_b(card: &b::Identity, out: &mut [u8]) -> usize {
    file::save(card).fill(out)
}

fn save_blocks_a(card: &blocks::CardA, out: &mut [u8]) -> usize {
    file::save(card).fill(out)
}

fn save_blocks_b(card: &blocks::CardB, out: &mut [u8]) -> usize {
    file::save(card).fill(out)
}

fn missing(seen: &Seen<64>) {
    crate::iterator(seen.missing());
}

fn found(scan: &Scan) {
    crate::iterator(scan.found());
}

fn receive(frame: &mut Frame, bits: usize) {
    frame.receive(bits, |bytes| {
        black_box(bytes);
    });
}

/// The least that a family can be. The real ones are crates of their own.
#[derive(Debug)]
struct Family(bool);

impl<I> Dialog<I> for Family {
    fn chosen(&mut self, _: &I) {}

    fn ask(&mut self, question: &mut Frame) -> Ask {
        question.push(black_box(1));
        if black_box(self.0) { Ask::Send(Question::new(Cycles::millis(1))) } else { Ask::Fail(Trouble::Silent) }
    }

    fn told(&mut self, told: Told<'_>) {
        black_box(&told);
    }
}

impl Tag for Family {
    fn chosen(&mut self, reader: Chosen) {
        black_box(reader);
    }

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        black_box(&told);
        answer.push(black_box(1));
        black_box(Reaction::ANSWER)
    }
}

impl Talk for Family {
    fn chosen(&mut self, card: Introduced<'_>) {
        black_box(&card);
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        command.push(black_box(1));
        black_box(Next::Send)
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        black_box(&answer);
    }
}

impl Application for Family {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        black_box(command);
        answer.push(black_box(1));
        black_box(Work::Done)
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        answer.push(black_box(1));
        black_box(Work::Done)
    }
}
