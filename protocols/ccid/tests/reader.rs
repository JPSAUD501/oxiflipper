// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's reader does not have, or does wrong. The numbers are those of USB CCID 1.1 (section 6) and of ISO
//! 7816-3 and 7816-4.

mod support;

use oxiflipper_ccid::{Atr, AtrFault, Command, Commands, Protocol, Protocols, Reader, Reply, Status, Step};
use proptest::prelude::*;
use support::{packets, say, test_card};

const SET_PARAMETERS: u8 = 0x61;
const TURN_ON: u8 = 0x62;
const TURN_OFF: u8 = 0x63;
const GET_STATE: u8 = 0x65;
const ESCAPE: u8 = 0x6B;
const GET_PARAMETERS: u8 = 0x6C;
const RESET_PARAMETERS: u8 = 0x6D;
const TRANSFER: u8 = 0x6F;
const ABORT: u8 = 0x72;

const LONGEST_BLOCK: usize = 3072 - 10;

/// A message of the computer. `own` are the last three bytes of its head.
fn message(kind: u8, number: u8, own: [u8; 3], data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).expect("it is short").to_le_bytes();
    [&[kind], &length[..], &[0, number], &own, data].concat()
}

/// A computer that has the reader, with the card of the test app in it.
struct Computer<'b> {
    reader: Reader<'b>,
    atr: Atr,
}

/// What the computer reads in a message.
#[derive(PartialEq, Eq, Debug)]
struct Heard {
    kind: u8,
    state: u8,
    why: u8,
    own: u8,
    data: Vec<u8>,
}

impl<'b> Computer<'b> {
    fn new(commands: Commands, offers: Protocols, rooms: &'b mut [Vec<u8>; 2]) -> Self {
        let [command, answer] = rooms;
        let mut reader = Reader::new(commands, command, answer);
        reader.insert();
        let mut computer = Self { reader, atr: Atr::new(offers, b"test").expect("it is short") };
        computer.say(TURN_ON, [0; 3], &[]);
        computer
    }

    fn say(&mut self, kind: u8, own: [u8; 3], data: &[u8]) -> Heard {
        read(&say(&mut self.reader, self.atr, test_card, &message(kind, 7, own, data)))
    }

    /// One command that fits in a block, and what the card says, with its status.
    fn ask(&mut self, command: &[u8]) -> Vec<u8> {
        let heard = self.say(TRANSFER, [0; 3], command);
        assert_eq!((heard.kind, heard.state, heard.why, heard.own), (0x80, 0, 0, 0));
        heard.data
    }

    /// Any command, block by block both ways.
    fn ask_in_blocks(&mut self, command: &[u8]) -> Vec<u8> {
        let mut blocks = command.chunks(LONGEST_BLOCK).enumerate().peekable();
        let mut heard = loop {
            let (place, block) = blocks.next().expect("a command is not empty");
            let level = match (place, blocks.peek()) {
                (0, None) => 0,
                (0, Some(_)) => 1,
                (_, None) => 2,
                (_, Some(_)) => 3,
            };
            let heard = self.say(TRANSFER, [0, level, 0], block);
            if blocks.peek().is_none() {
                break heard;
            }
            assert_eq!(heard, data(0x10, &[]), "it wants the next one");
        };
        let mut answer = Vec::new();
        loop {
            assert_eq!((heard.kind, heard.state, heard.why), (0x80, 0, 0));
            assert!(heard.data.len() <= LONGEST_BLOCK);
            assert_eq!(answer.is_empty(), [0, 1].contains(&heard.own), "only the first one begins");
            answer.append(&mut heard.data);
            if [0, 2].contains(&heard.own) {
                return answer;
            }
            heard = self.say(TRANSFER, [0, 0x10, 0], &[]);
        }
    }
}

fn read(packets: &[Vec<u8>]) -> Heard {
    let (last, full) = packets.split_last().expect("there is an answer");
    assert!(full.iter().all(|packet| packet.len() == 64) && last.len() < 64);
    let message = packets.concat();
    let [kind, a, b, c, d, slot, number, state, why, own, ref data @ ..] = message[..] else {
        panic!("{message:?} has no head")
    };
    assert_eq!((u32::from_le_bytes([a, b, c, d]) as usize, slot, number), (data.len(), 0, 7));
    Heard { kind, state, why, own, data: data.to_vec() }
}

fn data(own: u8, data: &[u8]) -> Heard {
    Heard { kind: 0x80, state: 0, why: 0, own, data: data.to_vec() }
}

fn refused(kind: u8, card: u8, why: u8) -> Heard {
    Heard { kind, state: 0x40 | card, why, own: 0, data: Vec::new() }
}

fn state(card: u8) -> Heard {
    Heard { kind: 0x81, state: card, why: 0, own: 0, data: Vec::new() }
}

fn rooms(size: usize) -> [Vec<u8>; 2] {
    [vec![0; size], vec![0; size]]
}

/// Instruction 04, which says its data again, as a long command that wants as much as there is.
fn long_echo(length: usize) -> Vec<u8> {
    let size = u16::try_from(length).expect("it fits in a command").to_be_bytes();
    let data = (0..length).map(|at| (at % 251) as u8);
    [1, 4, 0, 0, 0].into_iter().chain(size).chain(data).chain([0, 0]).collect()
}

#[test]
fn a_command_is_told_as_it_was_sent() {
    let short: [&[u8]; 6] = [
        &[1, 1, 0, 0],
        &[1, 2, 0, 0, 0],
        &[1, 2, 0, 0, 255],
        &[1, 3, 7, 8, 2, 5, 6],
        &[1, 4, 0, 0, 2, 5, 6, 0],
        &[1, 2, 0, 0, 0, 0, 0],
    ];
    let mut rooms = rooms(70_000);
    let mut computer = Computer::new(Commands::Long, Protocols::Both, &mut rooms);
    for command in short.into_iter().chain([&long_echo(300)[..]]) {
        let mut heard = Vec::new();
        let card = |command: Command<'_>, reply: &mut Reply<'_>| {
            heard = command.bytes().collect();
            test_card(command, reply)
        };
        say(&mut computer.reader, computer.atr, card, &message(TRANSFER, 7, [0; 3], command));
        assert_eq!(heard, command);
    }
}

#[test]
fn long_commands_and_answers_go_in_blocks() {
    let mut rooms = rooms(70_000);
    let mut computer = Computer::new(Commands::Long, Protocols::Both, &mut rooms);
    // The status is alone in a block, and then cut in two.
    for length in [1, 256, 3000, LONGEST_BLOCK, LONGEST_BLOCK - 1, 2 * LONGEST_BLOCK, 20_000, 65_535] {
        let command = long_echo(length);
        let answer = computer.ask_in_blocks(&command);
        assert_eq!(answer, [&command[7..7 + length], &[0x90, 0]].concat(), "{length} bytes");
    }
    // Without data, and as much as there can be.
    assert_eq!(computer.ask_in_blocks(&[1, 2, 0, 0, 0, 0, 0]), b"bc\x90\0");
}

#[test]
fn a_block_out_of_order_is_refused() {
    let mut rooms = rooms(1000);
    let mut computer = Computer::new(Commands::Long, Protocols::T1, &mut rooms);
    let wrong_level = || refused(0x80, 0, 8);
    let command = long_echo(100);
    let (start, end) = command.split_at(50);
    for level in [2, 3, 0x10, 4, 0xFF] {
        assert_eq!(computer.say(TRANSFER, [0, level, 0], end), wrong_level(), "nothing had begun");
    }

    // Another question between two blocks changes nothing.
    assert_eq!(computer.say(TRANSFER, [0, 1, 0], start), data(0x10, &[]));
    assert_eq!(computer.say(GET_STATE, [0; 3], &[]), state(0));
    let answer = [&command[7..107], &[0x90, 0]].concat();
    assert_eq!(computer.say(TRANSFER, [0, 2, 0], end), data(0, &answer));

    // Another beginning takes the place of the first one, and one that is refused leaves nothing to go on with.
    assert_eq!(computer.say(TRANSFER, [0, 1, 0], end), data(0x10, &[]));
    assert_eq!(computer.say(TRANSFER, [0, 1, 0], start), data(0x10, &[]));
    assert_eq!(computer.say(TRANSFER, [0, 0x10, 0], &[]), wrong_level());
    assert_eq!(computer.say(TRANSFER, [0, 2, 0], end), wrong_level());

    // More than there is room for.
    assert_eq!(computer.say(TRANSFER, [0, 1, 0], &[0; 600]), data(0x10, &[]));
    assert_eq!(computer.say(TRANSFER, [0, 3, 0], &[0; 600]), refused(0x80, 0, 0xFC));
    assert_eq!(computer.say(TRANSFER, [0, 0, 0], &[0; 1001]), data(0, &[0x67, 0]));
    assert_eq!(computer.say(TRANSFER, [0, 0, 0], &[1, 1, 0, 0]), data(0, &[0x90, 0]));
}

#[test]
fn a_message_that_is_not_as_long_as_it_says_is_refused() {
    let mut rooms = rooms(261);
    let mut computer = Computer::new(Commands::Short, Protocols::T0, &mut rooms);
    let mut say = |bytes: &[u8]| say(&mut computer.reader, computer.atr, test_card, bytes);
    let whole = message(TRANSFER, 7, [0; 3], &[&[1, 4, 0, 0, 100], &[9; 100][..], &[100]].concat());
    let bad_length = || refused(0x80, 0, 1);
    assert_eq!(read(&say(&whole[..90])), bad_length(), "cut");
    assert_eq!(read(&say(&[&whole[..], &[1, 2]].concat())), bad_length(), "something follows in its last packet");
    assert_eq!(read(&say(&message(TRANSFER, 7, [0; 3], &[1; 262]))), bad_length(), "longer than any command");
    assert_eq!(read(&say(&message(TRANSFER, 7, [0; 3], &[1; 9000]))), bad_length(), "longer than any message");
    assert_eq!(read(&say(&message(GET_STATE, 7, [0; 3], &[1]))), refused(0x81, 0, 1));
    assert_eq!(read(&say(&message(SET_PARAMETERS, 7, [0; 3], &[1; 7]))), refused(0x82, 0, 1));
    // Not even a head, and the empty packet after a message that ended with a full one.
    assert_eq!(say(&whole[..9]), Vec::<Vec<u8>>::new());
    assert!(matches!(computer.reader.hear(&[]), Step::Nothing));

    // It says that it is as long as can be, and stops.
    let mut endless = message(TRANSFER, 7, [0; 3], &[0; 54]);
    endless[1..5].fill(0xFF);
    for _ in 0..100 {
        assert!(matches!(computer.reader.hear(&endless), Step::Nothing));
    }
    let Step::Answer(answer) = computer.reader.hear(&[]) else { panic!("it ended") };
    assert_eq!(read(&packets(&answer)), bad_length());
    assert_eq!(computer.ask(&[1, 1, 0, 0]), [0x90, 0]);
}

#[test]
fn a_chain_of_commands_is_one_for_the_card() {
    let mut rooms = rooms(400);
    let mut computer = Computer::new(Commands::Short, Protocols::T0, &mut rooms);
    let part = |class: u8, bytes: &[u8]| [&[class, 4, 0, 0, bytes.len() as u8], bytes].concat();
    assert_eq!(computer.ask(&part(0x11, b"one ")), [0x90, 0]);
    assert_eq!(computer.ask(&part(0x11, b"two ")), [0x90, 0]);
    assert_eq!(computer.ask(&[part(0x01, b"three"), vec![0]].concat()), b"one two three\x90\0");

    // Another command in the middle ends it.
    assert_eq!(computer.ask(&part(0x11, b"one ")), [0x90, 0]);
    assert_eq!(computer.ask(&[1, 2, 0, 0, 2]), [0x68, 0x83]);
    assert_eq!(computer.ask(&[1, 2, 0, 0, 2]), b"bc\x90\0");

    // More than there is room for.
    assert_eq!(computer.ask(&part(0x11, &[0; 250])), [0x90, 0]);
    assert_eq!(computer.ask(&part(0x11, &[0; 250])), [0x67, 0]);

    // This class is not one of ISO's, where the bit means something else.
    assert_eq!(computer.ask(&[0x90, 1, 0, 0]), [0x6E, 0]);
}

#[test]
fn what_is_too_much_for_one_answer_waits_to_be_fetched() {
    let mut rooms = rooms(400);
    let mut computer = Computer::new(Commands::Short, Protocols::T0, &mut rooms);
    let long: Vec<u8> = (0..300).map(|at| at as u8).collect();
    let mut give = |command: &[u8]| {
        let whole = message(TRANSFER, 7, [0; 3], command);
        let card = |command: Command<'_>, reply: &mut oxiflipper_ccid::Reply<'_>| {
            if command.instruction != 0xB0 {
                return Status::NO_SUCH_COMMAND;
            }
            reply.push(&long).expect("it fits");
            Status(0x6282)
        };
        read(&say(&mut computer.reader, computer.atr, card, &whole)).data
    };
    // By T=0 a computer that sends data does not say that it wants some back.
    assert_eq!(give(&[0, 0xB0, 0, 0, 1, 1]), [0x61, 0]);
    assert_eq!(give(&[0, 0xC0, 0, 0, 0]), [&long[..256], &[0x61, 44]].concat());
    assert_eq!(give(&[0, 0xC0, 1, 0, 0]), [0x6A, 0x86]);
    assert_eq!(give(&[0, 0xC0, 0, 0, 40]), [&long[256..296], &[0x61, 4]].concat());
    // The status of the card comes at the end.
    assert_eq!(give(&[0, 0xC0, 0, 0, 0]), [&long[296..], &[0x62, 0x82]].concat());
    // Nothing waits any more, so the card hears the command itself.
    assert_eq!(give(&[0, 0xC0, 0, 0, 0]), [0x6D, 0]);

    // Any other command lets go of it.
    assert_eq!(give(&[0, 0xB0, 0, 0]), [0x61, 0]);
    assert_eq!(give(&[0, 0x01, 0, 0]), [0x6D, 0]);
    assert_eq!(give(&[0, 0xC0, 0, 0, 0]), [0x6D, 0]);
}

#[test]
fn a_card_that_takes_its_time_can_be_stopped() {
    let mut rooms = rooms(261);
    let mut computer = Computer::new(Commands::Short, Protocols::T0, &mut rooms);
    let reader = &mut computer.reader;
    let ask = message(TRANSFER, 7, [0; 3], &[1, 2, 0, 0, 2]);
    let abort = |number: u8| message(ABORT, number, [0; 3], &[]);
    let heard = |step: Step<'_>| match step {
        Step::Answer(message) => read(&packets(&message)),
        _ => panic!("the computer waits for an answer"),
    };

    // It goes on, and nothing else can be asked meanwhile, but its command stays as it was.
    assert!(matches!(reader.hear(&ask), Step::Command));
    let more_time = Heard { kind: 0x80, state: 0x80, why: 1, own: 0, data: Vec::new() };
    assert_eq!(read(&packets(&reader.still_working().expect("it works"))), more_time);
    assert_eq!(heard(reader.hear(&message(TRANSFER, 7, [0; 3], &[9; 9]))), refused(0x80, 0, 0xE0));
    assert_eq!(reader.command().map(|command| command.instruction), Some(2));
    assert_eq!(read(&packets(&reader.answer(test_card).expect("it is asked"))), data(0, b"bc\x90\0"));
    assert!(reader.answer(test_card).is_none() && reader.still_working().is_none());

    // The request first. Until the message comes, everything is refused.
    assert!(matches!(reader.hear(&ask), Step::Command));
    assert!(matches!(reader.abort(0x0700), Some(Step::Nothing)));
    assert!(reader.command().is_none() && reader.answer(test_card).is_none());
    assert_eq!(heard(reader.hear(&ask)), refused(0x80, 0, 0xFF));
    assert_eq!(heard(reader.hear(&abort(7))), state(0));

    // The message first.
    assert!(matches!(reader.hear(&ask), Step::Command));
    assert!(matches!(reader.hear(&abort(7)), Step::Nothing));
    assert_eq!(heard(reader.abort(0x0700).expect("it is taken")), state(0));
    assert!(reader.command().is_none());

    assert!(reader.abort(0x0701).is_none(), "there is no such slot");
    assert_eq!(computer.ask(&[1, 1, 0, 0]), [0x90, 0]);
}

#[test]
fn the_computer_hears_of_a_card_that_comes_and_goes() {
    let mut rooms = rooms(261);
    let [command, answer] = &mut rooms;
    let mut reader = Reader::new(Commands::Short, command, answer);
    reader.reset();
    assert_eq!(reader.news(), None, "an empty slot is what it expects");
    reader.insert();
    assert_eq!((reader.news(), reader.news()), (Some([0x50, 3]), None));
    // It went and came before the computer looked.
    assert!(reader.remove().is_none());
    reader.insert();
    assert_eq!((reader.news(), reader.news()), (Some([0x50, 3]), None));

    // In the middle of a command.
    assert!(matches!(reader.hear(&message(TRANSFER, 7, [0; 3], &[1, 1, 0, 0])), Step::Command));
    assert_eq!(read(&packets(&reader.remove().expect("it was asked"))), refused(0x80, 2, 0xFE));
    assert!(reader.answer(test_card).is_none());
    assert_eq!(reader.news(), Some([0x50, 2]));

    // Another computer, or the same one again.
    reader.insert();
    assert_eq!(reader.news(), Some([0x50, 3]));
    assert!(matches!(reader.hear(&message(TURN_ON, 7, [0; 3], &[])), Step::Reset));
    reader.reset();
    assert!(reader.hello(Atr::SHORTEST).is_none(), "nobody waits for it");
    assert_eq!(reader.news(), Some([0x50, 3]));
}

#[test]
fn the_parameters_are_those_of_the_card_until_the_computer_sets_others() {
    let mut rooms = rooms(261);
    let mut computer = Computer::new(Commands::Long, Protocols::Both, &mut rooms);
    let parameters =
        |protocol: u8, bytes: &[u8]| Heard { kind: 0x82, state: 0, why: 0, own: protocol, data: bytes.into() };
    let usual = || parameters(0, &[0x11, 0, 0, 10, 0]);
    assert_eq!(computer.say(GET_PARAMETERS, [0; 3], &[]), usual());
    let block = [0x18, 0x10, 0xFF, 0x75, 0, 0xFE, 0];
    assert_eq!(computer.say(SET_PARAMETERS, [1, 0, 0], &block), parameters(1, &block));
    assert_eq!(computer.say(GET_PARAMETERS, [0; 3], &[]), parameters(1, &block));
    assert_eq!(computer.say(RESET_PARAMETERS, [0; 3], &[]), usual());
    assert_eq!(computer.say(SET_PARAMETERS, [2, 0, 0], &block), refused(0x82, 0, 7));

    // What the card of a security key asks for (a YubiKey 5).
    computer.atr = Atr::read(YUBIKEY).expect("it is a good one");
    assert_eq!(computer.say(TURN_ON, [0; 3], &[]), data(0, YUBIKEY));
    assert_eq!(computer.say(GET_PARAMETERS, [0; 3], &[]), parameters(1, &[0x13, 0x10, 0, 0x15, 0, 0xFE, 0]));
    assert_eq!(computer.say(SET_PARAMETERS, [0; 3], &[0; 5]), refused(0x82, 0, 0xF6), "it has no T=0");

    assert_eq!(computer.say(TURN_OFF, [0; 3], &[]), state(1));
    assert_eq!(computer.say(ESCAPE, [0; 3], &[]), refused(0x83, 1, 0));
}

const YUBIKEY: &[u8] = b"\x3B\xFD\x13\0\0\x81\x31\xFE\x15\x80\x73\xC0\x21\xC0\x57YubiKey\x40";

/// The hellos of cards that exist.
#[test]
fn the_hello_of_a_card_is_read_and_made() {
    let openpgp = b"\x3B\xDA\x18\xFF\x81\xB1\xFE\x75\x1F\x03\0\x31\xC5\x73\xC0\x01\x40\0\x90\0\x0C";
    let bank = b"\x3B\x65\0\0\x20\x63\xCB\x6A\0";
    // As the standard PC/SC makes it for a contactless card.
    let contactless = b"\x3B\x8F\x80\x01\x80\x4F\x0C\xA0\0\0\x03\x06\x03\0\x01\0\0\0\0\x6A";
    for (bytes, t0, t1) in [
        (&openpgp[..], false, true),
        (YUBIKEY, false, true),
        (bank, true, false),
        (contactless, true, true),
        (&[0x3B, 0], true, false),
    ] {
        let atr = Atr::read(bytes).unwrap_or_else(|fault| panic!("{bytes:02X?}: {fault:?}"));
        assert_eq!((atr.bytes(), atr.offers(Protocol::T0), atr.offers(Protocol::T1)), (bytes, t0, t1));
        let more = [bytes, &[0]].concat();
        for wrong in [&bytes[..bytes.len() - 1], &more] {
            assert_eq!(Atr::read(wrong), Err(AtrFault::Length));
        }
    }
    let made = Atr::new(Protocols::Both, &contactless[4..19]).expect("it is 15 bytes");
    assert_eq!(Atr::read(contactless), Ok(made));
    assert_eq!(Atr::new(Protocols::T1, &[]).map(|atr| atr.bytes().to_vec()), Some(vec![0x3B, 0x80, 0x01, 0x81]));
    assert_eq!(Atr::new(Protocols::T0, &[0; 16]), None);

    assert_eq!(Atr::read(&[]), Err(AtrFault::Length));
    assert_eq!(Atr::read(&[0x3C, 0]), Err(AtrFault::Start));
    assert_eq!(Atr::read(&[0x3B, 0x80, 0x01, 0x80]), Err(AtrFault::Check));
    assert_eq!(Atr::read(&[0x3B, 0x80, 0x0E, 0x8E]), Err(AtrFault::Protocol));
    assert_eq!(Atr::read(&[0x3B; 40]), Err(AtrFault::Length));
}

#[derive(Clone, Debug)]
enum Event {
    Packet(Vec<u8>),
    Insert,
    Remove,
    Reset,
    Abort(u16),
    Hello,
    Answer(usize),
}

fn events() -> impl Strategy<Value = Vec<Event>> {
    let kind = prop::sample::select(vec![0x61, 0x62, 0x62, 0x63, 0x65, 0x6C, 0x6D, 0x6F, 0x6F, 0x6F, 0x6F, 0x72]);
    let level = prop::sample::select(vec![0, 0, 1, 2, 3, 0x10]);
    let command = prop_oneof![
        prop::collection::vec(any::<u8>(), 0..54),
        (0..2u8, 0..5u8, prop::collection::vec(any::<u8>(), 1..40)).prop_map(|(more, instruction, data)| {
            [&[more << 4, instruction, 0, 0, data.len() as u8], &data[..], &[0]].concat()
        }),
        any::<u8>().prop_map(|wanted| vec![0, 0xC0, 0, 0, wanted]),
    ];
    let good = (kind, 0..3u8, level, command)
        .prop_map(|(kind, number, level, data)| Event::Packet(message(kind, number, [0, level, 0], &data)));
    let event = prop_oneof![
        8 => good,
        2 => prop::collection::vec(any::<u8>(), 0..=64).prop_map(Event::Packet),
        2 => Just(Event::Insert),
        1 => Just(Event::Remove),
        1 => Just(Event::Reset),
        1 => (0..2u16, 0..3u16).prop_map(|(slot, number)| Event::Abort(number << 8 | slot)),
        3 => Just(Event::Hello),
        6 => (0..200usize).prop_map(Event::Answer),
    ];
    prop::collection::vec(event, 0..60)
}

proptest! {
    /// Whatever comes and in whatever order, each answer is a message that a computer can read.
    #[test]
    fn it_stands_whatever_a_computer_sends(events in events(), is_long in any::<bool>()) {
        let commands = if is_long { Commands::Long } else { Commands::Short };
        let (mut command, mut answer) = ([0; 100], [0; 150]);
        let mut reader = Reader::new(commands, &mut command, &mut answer);
        for event in events {
            let message = match event {
                Event::Packet(packet) => match reader.hear(&packet) {
                    Step::Answer(message) => Some(message),
                    Step::Nothing | Step::Reset | Step::Command => None,
                },
                Event::Insert => {
                    reader.insert();
                    None
                }
                Event::Remove => reader.remove(),
                Event::Reset => {
                    reader.reset();
                    None
                }
                Event::Abort(value) => match reader.abort(value) {
                    Some(Step::Answer(message)) => Some(message),
                    _ => None,
                },
                Event::Hello => reader.hello(Atr::SHORTEST),
                Event::Answer(length) => {
                    reader.answer(|command, reply| {
                        let _ = reply.push(command.data);
                        reply.push(&[7; 200][..length]).map_or(Status::BROKEN, |()| Status::DONE)
                    })
                }
            };
            if let Some(message) = message {
                let packets = packets(&message);
                let (last, full) = packets.split_last().expect("there is always one");
                prop_assert!(full.iter().all(|packet| packet.len() == 64) && last.len() < 64);
                let bytes = packets.concat();
                prop_assert!((0x80..=0x84).contains(&bytes[0]));
                let told = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as usize;
                prop_assert_eq!(told, bytes.len() - 10);
            }
        }
    }
}
