// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_cc1101::Region;
use oxiflipper_operations::Settings;
use oxiflipper_ports::Untuned;
use oxiflipper_pretend::Play;
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::{Cipher, Code, Codes, Engine, Extra, Pace, Protocol, SILENCE, Saying, Secret};

use crate::bench::Bench;

/// Leaves each block as it is, because the key of the chip is only in the chip.
pub struct NoKeys;

impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

pub const KEYS: &str =
    "Filetype: Flipper SubGhz Keystore File\nVersion: 0\nEncryption: 0\n0102030405060708:2:DoorHan\n";
const HELLO: &[u8] = b"\x1b[0;33mBorsuk\x1b[0m: hello\r\n";

/// One press of the remote of the recordings, which says its code four times.
pub fn remote() -> Vec<Pulse> {
    let code = Code::new(Protocol::Princeton, 24, 0x74_BADE).expect("it fits");
    let code = code.with(Extra::Pace(Pace { pulse: 403, guard: Some(30) }));
    let mut codes = Engine::default();
    codes.say(&code, &Secret::None).expect("it can be sent");
    let once: Vec<_> = Saying(&mut codes).collect();
    once.repeat(4)
}

/// What there is around the device for this line.
pub fn is_near(bench: &mut Bench, line: &str) {
    let radio = &bench.room.device.radio;
    radio.set_module(line.ends_with(" 1\r"));
    radio.set_region(Some(if line.contains("868350000") { Region::AMERICA } else { Region::UNMARKED }));
    radio.set_strength(-635);
    radio.fail((line == "subghz chat 434420000 0\r").then_some(Untuned::NoRadio));
    if line == "sysctl debug 1\r" {
        bench.room.calls.turns.know(Settings { is_debug: true, ..Settings::default() });
    }
    if line.starts_with("subghz encrypt_keeloq /ext/a /ext/b ") {
        bench.put("a", KEYS.as_bytes());
        bench.put("bad", b"nothing of the kind");
    }
}

/// What others do once the line is there.
pub fn others_do(bench: &mut Bench, line: &str) {
    let radio = bench.room.device.radio.clone();
    if line.ends_with("hello\r") {
        // After the text of this device.
        bench.wait(200);
        radio.give_packet(HELLO);
    }
    if !radio.ear.is_listening() {
        return;
    }
    if line == "subghz rx 434420000 0\r" {
        radio.ear.give([Pulse::high(50), Pulse::low(50)].into_iter().cycle().take(1_100));
        bench.wait(100);
    }
    if line.starts_with("subghz rx_raw") {
        radio.ear.give([Pulse::high(400), Pulse::low(800), Pulse::high(1_234)]);
        // A pulse ends with the next one, or with a silence.
        radio.ear.give_silence();
    } else {
        radio.ear.give(remote());
        radio.ear.give([Pulse::low(SILENCE + 1)]);
    }
    bench.wait(1);
}

fn what(play: &Play, is_outside: bool) -> String {
    let (frequency, pulses) = (play.carrier.frequency, &play.pulses);
    if pulses.iter().all(|pulse| pulse.level() == Level::High) {
        return format!("send a wave {frequency}");
    }
    let radio = if is_outside { "Outside" } else { "Inside" };
    if pulses.len() < 50 {
        assert_eq!(pulses[..], [Pulse::high(400), Pulse::low(800), Pulse::high(1_234)]);
        return format!("send {radio} {frequency} RAW");
    }
    let once = pulses[..48].chunks(2);
    let key = once.fold(0, |key, bit| key << 1 | u32::from(bit[0].length() > bit[1].length()));
    let pace = pulses.iter().map(|pulse| pulse.length()).min().expect("some");
    format!("send {radio} {frequency} {key:x} {pace} {}", pulses.len() / 50)
}

/// What the radio did for this line, as the recordings say it.
pub fn what_happened(bench: &Bench, line: &str, did: &mut (usize, usize)) -> Vec<String> {
    let radio = &bench.room.device.radio;
    let is_outside = line.ends_with(" 1\r");
    let plays = radio.emitter.plays();
    let mut all: Vec<_> = plays[did.0..].iter().map(|play| what(play, is_outside)).collect();
    // A packet has no more than 60 bytes, and a text ends its line.
    let packets = radio.packets();
    let said = String::from_utf8(packets[did.1..].concat()).expect("text");
    all.extend(said.split_inclusive("\r\n").map(|text| format!("say {}", text.trim_end())));
    *did = (plays.len(), packets.len());
    all
}

fn recording(pulses: &[Pulse]) -> String {
    let numbers: Vec<_> = pulses
        .iter()
        .map(|pulse| format!("{}{}", if pulse.level() == Level::High { "" } else { "-" }, pulse.length()))
        .collect();
    format!(
        "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\nPreset: FuriHalSubGhzPresetOok650Async\n\
         Protocol: RAW\nRAW_Data: {}\n",
        numbers.join(" ")
    )
}

const PRINCETON: &str = "Princeton 24bit\r\nKey:0x0074BADE\r\nSn:74BAD\r\nBtn:E\r\nTe:403us\r\nGT:Te*30\r\n";

#[test]
fn a_recording_is_decoded_as_what_comes_now() {
    let mut bench = Bench::new();
    let mut pulses = remote();
    // It is let go for a second, and pressed again.
    pulses.push(Pulse::low(1_000_000));
    pulses.extend(remote());
    pulses.push(Pulse::low(1_000_000));
    bench.put("two.sub", recording(&pulses).as_bytes());
    let said = bench.ask("subghz decode_raw /ext/two.sub");
    let twice = format!("{PRINCETON}{PRINCETON}\r\nPackets received \x1b[0;32m2\x1b[0m\r\n");
    assert!(said.contains(&twice), "{said:?}");

    bench.send(b"subghz rx\r");
    bench.wait(200);
    bench.says();
    // Each press is there at once, and not at the end.
    for _ in 0..2 {
        for pulse in remote() {
            bench.room.device.radio.ear.give([pulse]);
            bench.wait(1);
        }
        bench.wait(40);
        assert_eq!(bench.says(), PRINCETON);
        bench.wait(1_000);
    }
    bench.send(b"\x03");
    assert!(bench.says().contains("Packets received 2\r\n"));
}

#[test]
fn a_recording_that_is_damaged_later_says_so() {
    let mut bench = Bench::new();
    bench.put("bad.sub", (recording(&remote()) + "RAW_Data: 400 -800 nothing\n").as_bytes());
    let said = bench.ask("subghz decode_raw /ext/bad.sub");
    assert!(said.contains(PRINCETON) && said.contains("It did not work: the file is damaged"), "{said:?}");
}

#[test]
fn nothing_is_sent_with_another_radio_than_the_one_that_was_asked_for() {
    let mut bench = Bench::new();
    for line in ["subghz tx 74BADE 433920000 403 10 1", "subghz chat 433920000 1"] {
        let said = bench.ask(line);
        assert!(said.starts_with("No radio answers on the pins"), "{line}: {said:?}");
        assert!(!bench.room.device.radio.hears_packets());
    }
    assert!(bench.room.device.radio.emitter.plays().is_empty());
    // To listen with the one inside harms nobody.
    assert!(bench.ask("subghz rx 433920000 1").contains("device: 0."));
}

#[test]
fn a_long_text_goes_out_whole_before_the_chat_ends() {
    let mut bench = Bench::new();
    bench.send(b"subghz chat 433920000 0\r");
    bench.wait(500);
    let text = "0123456789".repeat(15);
    bench.send(format!("{text}\r").as_bytes());
    bench.wait(20);
    bench.send(b"\x03");
    bench.wait(2_000);
    let packets = bench.room.device.radio.packets();
    assert!(packets.iter().all(|packet| packet.len() <= 60));
    let said = String::from_utf8(packets.concat()).expect("text");
    let name = "\x1b[0;33mLontra\x1b[0m: ";
    assert!(said.contains(&format!("{name}{text}\r\n\x1b[0;31mLontra left chat.\x1b[0m\r\n")), "{said:?}");
    assert!(bench.says().ends_with("Exit chat\r\n\r\n>: "));
    assert!(!bench.room.device.radio.hears_packets());
}

#[test]
fn a_message_after_a_silence_is_felt() {
    let mut bench = Bench::new();
    bench.send(b"subghz chat 433920000 0\r");
    bench.wait(1_000);
    let radio = bench.room.device.radio.clone();
    let felt = |bench: &mut Bench| {
        bench.wait(20);
        bench.room.shell.borrow_mut().started().is_some_and(|pattern| !pattern.vibration.is_empty())
    };
    felt(&mut bench);
    radio.give_packet(HELLO);
    assert!(felt(&mut bench));
    bench.wait(400);
    // The rest of the same one.
    radio.give_packet(HELLO);
    assert!(!felt(&mut bench));
    bench.wait(600);
    radio.give_packet(HELLO);
    assert!(felt(&mut bench));
}
