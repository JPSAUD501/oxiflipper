// SPDX-License-Identifier: GPL-3.0-only

//! The codes, against what Momentum answered to its own captures and to made-up ones.

use oxiflipper_golden::Case;
use oxiflipper_infrared::{Decoder, Encoder, Found, Message, Protocol, Raw, SILENCE, Signal};
use oxiflipper_signal::{Carrier, Decoder as _, Encoder as _, Level, Pulse, Repeat};
use proptest::prelude::*;

/// Listens as the device does.
fn hear(decoder: &mut Decoder, pulses: impl IntoIterator<Item = Pulse>) -> Vec<Found> {
    let mut found = Vec::new();
    for pulse in pulses {
        if pulse.length() > SILENCE {
            found.extend(decoder.silence());
        }
        found.extend(decoder.feed(pulse));
    }
    found.extend(decoder.silence());
    found
}

fn pulses(case: &Case, key: &str) -> Vec<Pulse> {
    case.pulses(key).into_iter().map(pulse).collect()
}

fn pulse(signed: i32) -> Pulse {
    Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())
}

fn message(text: &str) -> Message {
    let mut words = text.split(' ');
    let protocol = Protocol::named(words.next().unwrap_or_default()).expect("the protocol is known");
    let mut number = || {
        let digits = words.next().and_then(|word| word.strip_prefix("0x")).expect("there is a number");
        u32::from_str_radix(digits, 16).expect("the number is in hex")
    };
    Message::new(protocol, number(), number()).expect("the numbers fit")
}

fn found(text: &str) -> Found {
    Found { message: with_highest_bit(message(text)), is_repeat: text.ends_with(" repeat") }
}

fn expected(case: &Case) -> Vec<Found> {
    let found: Vec<Found> = case.all("message").map(found).collect();
    match case.name() {
        // Only 6.6 ms are between these codes, and upstream wants 9 to hear one end.
        "SIRC20 0x1FFF 0x7F, held" => vec![found[0]; 3],
        // Two remotes whose key was held, with 25.4 ms between the codes. Upstream wants 26.
        "audio 421 Play" => vec![found[0]; 2],
        "audio 578 Vol_up" => vec![found[0]; 3],
        _ => found,
    }
}

/// Every command of RC5X has its highest bit. Upstream does not say so.
fn with_highest_bit(message: Message) -> Message {
    match message.protocol() {
        Protocol::Rc5X => Message::new(Protocol::Rc5X, message.address(), message.command() | 0x40).expect("it fits"),
        _ => message,
    }
}

#[test]
fn every_signal_is_heard_as_upstream_hears_it() {
    for case in oxiflipper_golden::open("infrared/decode").cases() {
        assert_eq!(hear(&mut Decoder::default(), pulses(case, "pulses")), expected(case), "{}", case.name());
    }
}

/// On the device one decoder hears one remote after the other, and the same one twice.
#[test]
fn every_signal_is_heard_after_any_other() {
    let golden = oxiflipper_golden::open("infrared/decode");
    let mut decoder = Decoder::default();
    for case in golden.cases().iter().flat_map(|case| [case, case]) {
        // Not whether the first one is a repeat: with RC5 and RC6 it is, when the same button was heard before.
        let expected: Vec<Message> = expected(case).into_iter().map(|found| found.message).collect();
        let heard: Vec<Message> =
            hear(&mut decoder, pulses(case, "pulses")).iter().map(|found| found.message).collect();
        assert_eq!(heard, expected, "{}", case.name());
    }
}

#[test]
fn every_message_is_sent_as_upstream_sends_it() {
    for case in oxiflipper_golden::open("infrared/encode").cases() {
        let message = message(case.name());
        let mut encoder = Encoder::new(&message, false);
        let first: Vec<Pulse> = encoder.by_ref().collect();
        assert_eq!(first, sent(pulses(case, "frame"), 0), "{}", case.name());

        let mut before = pulses(case, "frame");
        let held: Vec<Vec<Pulse>> = case
            .all("held")
            .map(|text| oxiflipper_golden::unpack_pulses(text).into_iter().map(pulse).collect())
            .collect();
        for at in 0..3 {
            let next = held.get(at).or(held.last()).unwrap_or(&before).clone();
            encoder.again();
            let again: Vec<Pulse> = encoder.by_ref().collect();
            assert_eq!(again, sent(next.clone(), space(&before)), "{} held", case.name());
            before = next;
        }

        let next_press = case.find("next_press").map_or(pulses(case, "frame"), |_| pulses(case, "next_press"));
        assert_eq!(Encoder::new(&message, true).collect::<Vec<_>>(), sent(next_press, 0), "{} again", case.name());
    }
}

/// The space that upstream has at the end of a code. We send it as part of the silence that follows.
fn space(code: &[Pulse]) -> u32 {
    code.last().filter(|pulse| pulse.level() == Level::Low).map_or(0, |pulse| pulse.length())
}

fn sent(mut code: Vec<Pulse>, space_before: u32) -> Vec<Pulse> {
    code.pop_if(|pulse| pulse.level() == Level::Low);
    if let Some(silence) = code.first_mut() {
        *silence = Pulse::low(silence.length() + space_before);
    }
    code
}

#[test]
fn the_facts_of_a_protocol_are_those_of_upstream() {
    let golden = oxiflipper_golden::open("infrared/protocols");
    assert_eq!(golden.cases().len(), Protocol::ALL.len());
    for case in golden.cases() {
        let protocol = Protocol::named(case.name()).expect("the protocol is known");
        let duty = protocol.carrier().duty as f32 / 1e6;
        assert_eq!(protocol.address_bits().to_string(), case.get("address_bits"));
        assert_eq!(protocol.command_bits().to_string(), case.get("command_bits"));
        assert_eq!(protocol.carrier().frequency.to_string(), case.get("frequency"));
        assert_eq!(duty.to_string(), case.get("duty_cycle"));
        assert_eq!(protocol.least_sends().to_string(), case.get("frames"));
    }
}

#[test]
fn a_recording_is_sent_as_it_was_heard_and_again_after_a_silence() {
    let carrier = Carrier { frequency: 38_000, duty: 330_000 };
    let raw = Raw::new(carrier, &[100, 200, 0, 300, 400, 50_000]).expect("it has lengths");
    let mut playback = Signal::Raw(raw).play(false);
    let once: Vec<Pulse> = playback.by_ref().collect();
    playback.again();
    let again: Vec<Pulse> = playback.collect();
    let code = [Pulse::high(100), Pulse::low(200), Pulse::low(300), Pulse::high(400)];
    assert_eq!(once.split_first(), Some((&Pulse::low(180_000), &code[..])));
    assert_eq!(again.split_first(), Some((&Pulse::low(230_000), &code[..])));
}

/// What a code cannot tell apart: a message of the longer variant that looks like one of the shorter, and a command of
/// RC5X without its highest bit.
fn as_heard(message: Message) -> Message {
    let (address, command) = (message.address(), message.command());
    let short = match message.protocol() {
        Protocol::NecExt if is_checked(address, 8) && is_checked(command, 8) => {
            Message::new(Protocol::Nec, address & 0xFF, command & 0xFF)
        }
        Protocol::Nec42Ext if is_checked(address, 13) && is_checked(command, 8) => {
            Message::new(Protocol::Nec42, address & 0x1FFF, command & 0xFF)
        }
        _ => None,
    };
    short.unwrap_or(with_highest_bit(message))
}

fn is_checked(number: u32, bits: u32) -> bool {
    number >> bits == !number & ((1 << bits) - 1)
}

fn any_message() -> impl Strategy<Value = Message> {
    (prop::sample::select(Protocol::ALL.as_slice()), any::<u32>(), any::<u32>()).prop_map(
        |(protocol, address, command)| {
            let address = address >> (32 - protocol.address_bits());
            let command = command >> (32 - protocol.command_bits());
            Message::new(protocol, address, command).expect("the numbers fit")
        },
    )
}

proptest! {
    #[test]
    fn what_is_sent_is_heard_even_if_no_length_is_right(
        message in any_message(),
        is_toggled in any::<bool>(),
        noise in prop::collection::vec(1_u32..20_000, 0..100),
        wrong in prop::collection::vec(-119_i32..=119, 64),
    ) {
        let mut decoder = Decoder::default();
        let noise = noise.into_iter().enumerate().map(|(at, length)| {
            Pulse::new(if at.is_multiple_of(2) { Level::Low } else { Level::High }, length)
        });
        for pulse in noise {
            decoder.feed(pulse);
        }

        let mut sends = 3;
        let is_wanted = || {
            sends -= 1;
            sends > 0
        };
        let sent = Repeat::new(Encoder::new(&message, is_toggled), 1, is_wanted);
        let sent = sent.zip(wrong.iter().cycle()).map(|(pulse, wrong)| {
            Pulse::new(pulse.level(), pulse.length().saturating_add_signed(*wrong))
        });
        let sent: Vec<Pulse> = [Pulse::low(SILENCE + 1)].into_iter().chain(sent.skip(1)).collect();
        let heard: Vec<Message> = hear(&mut decoder, sent).iter().map(|found| found.message).collect();
        prop_assert_eq!(heard, [as_heard(message); 3]);
    }

    #[test]
    fn no_signal_is_too_strange(lengths in prop::collection::vec((any::<bool>(), prop_oneof![
        any::<u32>(), 0_u32..10_000, prop::sample::select(&[444_u32, 560, 600, 888, 1690, 2400, 4500, 9000, 26_001][..]),
    ]), 0..300)) {
        let pulses = lengths.into_iter().map(|(is_high, length)| {
            Pulse::new(if is_high { Level::High } else { Level::Low }, length)
        });
        hear(&mut Decoder::default(), pulses);
    }
}
