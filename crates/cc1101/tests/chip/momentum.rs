// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's own driver told the chip, played to the same pretend chip as ours. It has to end the same.

use oxiflipper_cc1101::{
    Airtime, Direct, Frequency, LONGEST_PACKET, Packets, Payload, Place, Preset, Radio, Range, Refusal, Region, Rules,
};
use oxiflipper_golden::{Case, Golden, open};

use crate::pretend::{Bench, Seen, run};

const ANYWHERE: Rules<'static> = Rules { range: Range::Extended, place: Place::Ignored };

const IOCFG2: usize = 0x00;
const PKTLEN: usize = 0x06;
const PKTCTRL0: usize = 0x08;

fn bytes(hex: &str) -> Vec<u8> {
    let digits = hex.as_bytes().chunks(2);
    digits.map(|pair| u8::from_str_radix(str::from_utf8(pair).expect("hex"), 16).expect("hex")).collect()
}

/// Plays what was recorded.
pub fn momentum(case: &Case) -> Bench {
    let bench = Bench::new(None);
    let mut chip = bench.chip();
    for event in case.all("event") {
        match event.split_once('=') {
            Some(("switch", level)) => chip.switch = level == "1",
            Some(("c3", level)) => chip.amplifier = level == "1",
            // It keeps the other chip on the header quiet. Whoever owns the pins of the header does that.
            Some(("a4", "1")) => {}
            Some(_) => panic!("{}: what is {event}?", case.name()),
            None if event == "> hear" => {
                let (payload, strength, quality) = heard(case);
                chip.settle();
                chip.hear(&payload, strength, quality);
            }
            None if event.starts_with(['>', '<']) => {}
            None => {
                chip.select();
                for word in event.split_whitespace() {
                    chip.settle();
                    for byte in bytes(word) {
                        chip.exchange(byte);
                    }
                }
                chip.release();
            }
        }
    }
    chip.settle();
    drop(chip);
    bench
}

/// The packet that comes in this case, with its strength and its quality.
fn heard(case: &Case) -> (Vec<u8>, u8, u8) {
    let memory = bytes(after(case, "hear").expect("a packet comes"));
    let [length, ref payload @ .., strength, quality] = *memory else { panic!("{} hears no packet", case.name()) };
    assert_eq!(usize::from(length), payload.len());
    (payload.to_vec(), strength, quality)
}

/// How a recorded case ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Receiving,
    Sending,
    Idle,
    Asleep,
}

impl End {
    fn of(case: &Case) -> Self {
        match case.get("steps").split(' ').next_back() {
            Some("rx") => Self::Receiving,
            Some("tx") => Self::Sending,
            Some("idle") => Self::Idle,
            Some("sleep") => Self::Asleep,
            other => panic!("{} ends with {other:?}", case.name()),
        }
    }
}

fn after<'a>(case: &'a Case, step: &str) -> Option<&'a str> {
    case.get("steps").split(' ').skip_while(|word| *word != step).nth(1)
}

fn tuned_to(case: &Case) -> Frequency {
    let hertz = after(case, "frequency").and_then(|hertz| hertz.parse().ok()).expect("it says the frequency");
    Frequency::new(hertz).expect("the chip has it")
}

/// A chip that somebody used before for something else, of which nothing may stay.
fn used(place: &str) -> (Bench, Radio<Bench>) {
    let bench = Bench::new(None);
    let tuned = bench.radio(place).tune(&Preset::MSK, Frequency::new(315_000_000).expect("the chip has it"));
    let radio = tuned.expect("it tunes").off();
    (bench, radio)
}

/// Ours does the same job, up to the same point.
fn listen<M>(case: &Case, preset: &Preset<M>, end: End) -> Seen {
    let (bench, radio) = used(case.get("place"));
    let receiving = radio.tune(preset, tuned_to(case)).expect("it tunes").receive().expect("it listens");
    if end == End::Receiving {
        return bench.chip().seen();
    }
    let tuned = receiving.stop().expect("it stops");
    if end == End::Idle {
        return bench.chip().seen();
    }
    drop(tuned);
    bench.chip().seen()
}

fn send(case: &Case, preset: &Preset<Direct>, end: End) -> Seen {
    let (bench, radio) = used(case.get("place"));
    let airtime = Airtime::new(|| 0);
    let tuned = radio.tune(preset, tuned_to(case)).expect("it tunes");
    let sending = tuned.send(&ANYWHERE, &airtime).expect("it sends");
    if end == End::Sending {
        return bench.chip().seen();
    }
    let tuned = sending.stop().expect("it stops");
    if end == End::Idle {
        return bench.chip().seen();
    }
    drop(tuned);
    bench.chip().seen()
}

/// Upstream leaves the way to the antenna open after a signal. Ours closes it as soon as the signal ends, so a chip that
/// is only idle is as deaf and as silent as one that sleeps.
fn cut_off(mut seen: Seen, case: &Case, end: End) -> Seen {
    if case.get("place") == "inside" && matches!(end, End::Idle | End::Asleep) {
        seen.switch = false;
        seen.registers[IOCFG2] = 0x2F;
    }
    seen
}

/// Upstream writes a length of 0, which the data sheet forbids, and then takes packets that do not fit in the memory of the
/// chip.
fn with_a_length(mut seen: Seen) -> Seen {
    assert_eq!(seen.registers[PKTLEN], 0);
    seen.registers[PKTLEN] = 61;
    seen
}

fn preset(name: &str) -> Option<Preset<Direct>> {
    Some(match name {
        "AM270" => Preset::AM270,
        "AM650" => Preset::AM650,
        "FM238" => Preset::FM238,
        "FM476" => Preset::FM476,
        _ => return None,
    })
}

fn preset_of_packets(name: &str) -> Preset<Packets> {
    match name {
        "GFSK" => Preset::GFSK,
        "MSK" => Preset::MSK,
        _ => panic!("nobody has {name}"),
    }
}

fn transfers() -> Golden {
    open("cc1101/transfers")
}

#[test]
fn a_signal_leaves_the_chip_as_momentum_does() {
    let golden = transfers();
    let mut count = 0;
    for case in golden.cases() {
        let preset = match (after(case, "preset"), after(case, "custom")) {
            (Some(name), _) => preset(name),
            (_, Some(hex)) => Some(Preset::<Direct>::read(&bytes(hex)).expect("it can be used")),
            _ => None,
        };
        let Some(preset) = preset else { continue };
        let end = End::of(case);
        let sends = case.get("steps").contains(" tx");
        let ours = if sends { send(case, &preset, end) } else { listen(case, &preset, end) };
        assert_eq!(ours, cut_off(momentum(case).chip().seen(), case, end), "{}", case.name());
        count += 1;
    }
    // Four presets in five ways at four places, eight frequencies and five presets from files.
    assert_eq!(count, 4 * 5 * 4 + 8 + 5);
}

/// Only while it listens. Upstream can also send without having given the chip a packet, and ours cannot.
#[test]
fn a_chip_that_waits_for_packets_is_as_momentum_leaves_it() {
    let golden = transfers();
    let cases = golden.cases().iter().filter(|case| case.get("steps").contains("flush-rx"));
    for case in cases {
        let Some(name @ ("GFSK" | "MSK")) = after(case, "preset") else { continue };
        let end = End::of(case);
        let theirs = with_a_length(cut_off(momentum(case).chip().seen(), case, end));
        assert_eq!(listen(case, &preset_of_packets(name), end), theirs, "{}", case.name());
    }
}

#[test]
fn a_packet_goes_out_as_momentum_sends_it() {
    let golden = transfers();
    for case in golden.cases() {
        let Some(payload) = after(case, "send") else { continue };
        let payload = bytes(payload);
        let bench = Bench::new(None);
        let airtime = Airtime::new(|| 0);
        let tuned = bench.radio(case.get("place")).tune(&Preset::GFSK, tuned_to(case)).expect("it tunes");
        let payload = Payload::new(&payload).expect("it fits");
        let mut sending = tuned.send(&ANYWHERE, &airtime, payload).expect("it goes out");
        run(sending.gone()).expect("it is gone");
        let _tuned = sending.stop().expect("it stops");
        let ours = bench.chip().seen();
        let momentum = momentum(case);
        let theirs = momentum.chip();
        assert_eq!(bench.chip().sent, theirs.sent, "{}", case.name());
        assert_eq!(bench.chip().air, theirs.air, "{}", case.name());
        // The packet is gone, and upstream finds out when it asks.
        let mut seen = with_a_length(theirs.seen());
        seen.registers[IOCFG2] = if case.get("place") == "inside" { 0x2F } else { 0x2E };
        seen.amplifier = false;
        assert_eq!(ours, seen, "{}", case.name());
    }
}

#[test]
fn a_packet_comes_in_as_momentum_reads_it() {
    let golden = transfers();
    let mut count = 0;
    for case in golden.cases().iter().filter(|case| case.get("steps").contains(" hear ")) {
        let theirs = case.all("event").find_map(|event| event.strip_prefix("< ")).expect("it read a packet");
        let (payload, strength, quality) = heard(case);
        let bench = Bench::new(None);
        let tuned = bench.radio(case.get("place")).tune(&Preset::GFSK, tuned_to(case)).expect("it tunes");
        let mut receiving = tuned.receive().expect("it listens");
        bench.chip().hear(&payload, strength, quality);
        let mut buffer = [0; LONGEST_PACKET];
        let received = run(receiving.next(&mut buffer)).expect("it came");
        assert_eq!(buffer[..received.length], bytes(theirs), "{}", case.name());
        // And it listens again.
        bench.chip().settle();
        assert_eq!(bench.chip().seen(), with_a_length(momentum(case).chip().seen()), "{}", case.name());
        count += 1;
    }
    assert_eq!(count, 4 * 2);
}

#[test]
fn a_check_leaves_the_chip_as_when_momentum_starts() {
    let golden = transfers();
    for case in golden.cases().iter().filter(|case| case.get("steps").is_empty()) {
        let bench = Bench::new(None);
        bench.radio(case.get("place")).check(&mut bench.clone()).expect("it is there");
        assert_eq!(bench.chip().seen(), momentum(case).chip().seen(), "{}", case.name());
    }
}

#[test]
fn the_analyzer_listens_as_momentum_does() {
    let golden = transfers();
    // The second look goes from 300 kHz below what it found to 300 kHz above.
    let found = Frequency::new(433_920_000).expect("the chip has it");
    for (width, preset, hertz) in
        [("wide", Preset::SCAN_WIDE, 433_920_000), ("narrow", Preset::SCAN_NARROW, found.real() - 300_000)]
    {
        let bench = Bench::new(None);
        let tuned = bench.radio("inside").tune(&preset, Frequency::new(hertz).expect("the chip has it"));
        let _receiving = tuned.expect("it tunes").isolate(true).receive().expect("it listens");
        let ours = bench.chip().seen();
        let name = format!("inside, analyzer, {width}");
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
        let mut theirs = momentum(case).chip().seen();
        // Upstream looks for packets, and one that the chip thinks it heard stops it. Ours lets the signal through.
        assert_eq!(theirs.registers[PKTCTRL0], 0x45);
        theirs.registers[PKTCTRL0] = 0x75;
        // Nothing is sent with it, so ours has no level of power.
        theirs.power = [0; 8];
        assert_eq!(ours, theirs, "{name}");
    }
}

#[test]
fn a_signal_may_be_sent_where_momentum_lets_it() {
    for case in open("cc1101/rules").cases() {
        let is_set = |key| case.get(key) == "1";
        // From 4 up they are sold everywhere, and have no region yet.
        let region = match case.get("region") {
            "0" => Some(Region::UNMARKED),
            "1" => Some(Region::EUROPE),
            "2" => Some(Region::AMERICA),
            "3" => Some(Region::JAPAN),
            _ => None,
        };
        let rules = Rules {
            range: if is_set("extended") { Range::Extended } else { Range::Usual },
            place: if is_set("bypass") { Place::Ignored } else { Place::of(region.as_ref()) },
        };
        let answers = case.get("hertz").split(' ').map(|hertz| {
            match Frequency::new(hertz.parse().expect("a number")).map(|frequency| rules.check(frequency)) {
                None => "unsupported",
                Some(Ok(())) => "allowed",
                Some(Err(Refusal::OutsideUsualRange)) => "outside-range",
                Some(Err(Refusal::UnknownPlace)) => "unknown-place",
                Some(Err(Refusal::OutsideBands)) => "outside-bands",
                Some(Err(Refusal::TimeUp { .. })) => panic!("nothing was sent"),
            }
        });
        for ((hertz, theirs), ours) in case.get("hertz").split(' ').zip(case.get("answers").split(' ')).zip(answers) {
            assert_eq!(ours, theirs, "{} at {hertz} Hz", case.name());
        }
    }
}

#[test]
fn the_numbers_are_momentums() {
    let numbers = |text: &str| text.split(' ').map(|number| number.parse().expect("a number")).collect::<Vec<u32>>();
    let golden = open("cc1101/numbers");
    let (strengths, frequencies): (Vec<_>, Vec<_>) = golden.cases().iter().partition(|case| case.name() == "strength");
    for case in frequencies {
        for (asked, real) in numbers(case.get("hertz")).into_iter().zip(numbers(case.get("real"))) {
            assert_eq!(Frequency::new(asked).expect("the chip has it").real(), real);
        }
    }

    let bench = Bench::new(None);
    let frequency = Frequency::new(433_920_000).expect("the chip has it");
    let tuned = bench.radio("inside").tune(&Preset::AM650, frequency).expect("it tunes");
    let mut receiving = tuned.receive().expect("it listens");
    for (byte, dbm) in (0..=255).zip(strengths[0].get("dbm").split(' ')) {
        bench.chip().strength = byte;
        let ours = f32::from(receiving.strength().expect("it answers").half_dbm()) / 2.0;
        assert_eq!(ours, dbm.parse::<f32>().expect("a number"), "{byte:#x}");
    }
}
