// SPDX-License-Identifier: GPL-3.0-only

//! Puts the ports of what is heard below 1 GHz on trial, as a part of the area has them: what remotes really sent goes
//! in, and what comes out is said again and heard once more. Weather sensors and pages are only heard.
//! scripts/codes-test/run.py runs it in the emulator, and says if it held.
//!
//! The pulses never leave the memory. It starts no radio and touches no pin of one.

#![no_std]
#![no_main]

use core::hint::black_box;

use cortex_m::asm;
use defmt_rtt as _;
use oxiflipper_ports::codes::{
    self, Code, Debounce, Extra, Key, Needs, New, Owner, Press, Protocol, Remote, SILENCE, Secret, Selection,
};
use oxiflipper_ports::ears::{self, Said, Wanted};
use oxiflipper_signal::{Level, Pulse};
use panic_probe as _;

#[path = "../src/clock.rs"]
#[allow(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/ports/ears.rs"]
mod listener;
#[path = "../src/ports/codes.rs"]
mod port;
#[path = "trial/report.rs"]
#[expect(dead_code, reason = "it draws nothing")]
mod report;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody only looks at one here")]
mod semaphore;

use report::Findings;

/// What Momentum heard in its own captures. `tools/oracle/README.md` says what the fields are.
const CAPTURES: &str = include_str!("../../crates/golden/recorded/subghz/captures.golden");
/// What the apps of Momentum heard in weather sensors, and what a script had pagers sent.
const SENSORS: &str = include_str!("../../crates/golden/recorded/apps/weather.golden");
const PAGES: &str = include_str!("../../crates/golden/recorded/apps/pocsag.golden");

#[cortex_m_rt::entry]
fn main() -> ! {
    _ = clock::start();
    let mut engine = port::Codes::default();
    // The compiler must not find out who answers, because a part on the card cannot know it either.
    let codes = black_box::<&mut dyn codes::Codes>(&mut engine);
    let mut findings = Findings;
    try_the_captures(&mut findings, codes);
    try_a_press(&mut findings, codes);
    let mut listener = listener::Ears::default();
    let ears = black_box::<&mut dyn ears::Ears>(&mut listener);
    try_the_sensors(&mut findings, ears);
    try_the_pages(&mut findings, ears);
    findings.end();
    loop {
        asm::wfi();
    }
}

/// The lines of one capture: its pulses, and what its file says.
fn captures() -> impl Iterator<Item = (&'static str, &'static str, u64)> {
    CAPTURES.split("\n\n").filter_map(|case| {
        let line = |key| case.lines().find_map(|line| line.strip_prefix(key));
        let pulses = line("pulses: ")?;
        let (protocol, rest) = line("file: \"Protocol: ")?.split_once("\\n")?;
        let (_, digits) = rest.split_once("Key: ")?;
        let bytes = digits.get(..23)?.split(' ');
        let key =
            bytes.filter_map(|byte| u8::from_str_radix(byte, 16).ok()).fold(0, |key, byte| key << 8 | u64::from(byte));
        // Where the same pulses come over and over they are written in a shorter way, which only the tests on a computer
        // read.
        (!pulses.contains('/')).then_some((pulses, protocol, key))
    })
}

fn pulse(signed: i32) -> Pulse {
    Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())
}

fn numbers(pulses: &str) -> impl Iterator<Item = Pulse> {
    pulses.split(' ').filter_map(|length| length.parse().ok()).map(pulse)
}

/// The first code in these, by whoever hears all protocols at once.
fn hear(codes: &mut dyn codes::Codes, pulses: impl Iterator<Item = Pulse>) -> Option<Code> {
    codes.listen(Selection::ALL);
    for pulse in pulses {
        let before = if pulse.length() > SILENCE { codes.silence() } else { None };
        if let Some(code) = before.or_else(|| codes.hear(pulse)) {
            return Some(code);
        }
    }
    codes.silence()
}

/// The first code in what it is ready to say. It says it as for a button that is held, because a few remotes are only
/// known once the same came twice.
fn hear_what_is_said(codes: &mut dyn codes::Codes) -> Option<Code> {
    codes.listen(Selection::ALL);
    let mut debounce = Debounce::default();
    for _ in 0..4 {
        while let Some(pulse) = codes.pulse() {
            if let Some(code) = debounce.feed(pulse).and_then(|pulse| codes.hear(pulse)) {
                return Some(code);
            }
        }
        codes.again();
    }
    debounce.silence().and_then(|pulse| codes.hear(pulse)).or_else(|| codes.silence())
}

fn try_the_captures(findings: &mut Findings, codes: &mut dyn codes::Codes) {
    let (mut all, mut right, mut said, mut heard_again) = (0, 0, 0, 0);
    for (pulses, protocol, key) in captures() {
        all += 1;
        let Some(code) = hear(codes, numbers(pulses)) else { continue };
        right += u32::from(code.protocol().name() == protocol && code.key() == key);
        if code.protocol().needs() != Needs::Nothing || codes.say(&code, &Secret::None).is_err() {
            continue;
        }
        said += 1;
        let again = hear_what_is_said(codes);
        // Some remotes number the codes of a press, so it is not always the same number.
        heard_again += u32::from(again.is_some_and(|again| codes.is_same(&code, &again)));
    }
    findings.check("captures that are there", all, 41);
    findings.check("of them heard as Momentum did", right, all);
    findings.is("many of them can be said without a key", said > 20);
    findings.check("of these heard again", heard_again, said);
}

/// A remote that did not exist before, whose counter moves with a press.
fn try_a_press(findings: &mut Findings, codes: &mut dyn codes::Codes) {
    let secret = Secret::Maker(Owner::HCS101);
    let remote = Remote { serial: 0x1A_3F01, button: 2, counter: Some(7) };
    let new = New { protocol: Protocol::KeeLoq, bits: 64, remote, seed: None };
    let Ok(code) = codes.create(&new, &secret) else { return findings.is("a new remote", false) };
    findings.is("a new remote", codes.remote(&code, &secret) == Some(remote));
    findings.is(
        "its maker is known",
        matches!(code.extra(), Extra::Maker(maker) if maker.name == Some(*Owner::HCS101.name())),
    );
    let Ok(sending) = codes.press(&code, &Press::of(Key::Ok), &secret) else { return findings.is("a press", false) };
    let counter = codes.remote(&sending.kept, &secret).and_then(|remote| remote.counter);
    findings.check("a press moves its counter", counter.unwrap_or_default(), 8);
}

/// Those of real sensors, which are the ones that are written out.
fn try_the_sensors(findings: &mut Findings, ears: &mut dyn ears::Ears) {
    let (mut all, mut right) = (0, 0);
    for case in SENSORS.split("\n\n") {
        let pulses = case.lines().find_map(|line| line.strip_prefix("pulses: "));
        let Some(pulses) = pulses.filter(|pulses| !pulses.contains('/')) else { continue };
        let Some(data) = case.split_once("\\nData: ").and_then(|(_, rest)| rest.get(..23)) else { continue };
        let bytes = data.split(' ').filter_map(|byte| u8::from_str_radix(byte, 16).ok());
        let data = bytes.fold(0, |data, byte| data << 8 | u64::from(byte));
        all += 1;
        ears.listen_for(Wanted::Amplitude { weather: true, tires: true });
        let heard = numbers(pulses).find_map(|pulse| ears.hear(pulse)).or_else(|| ears.silence());
        right += u32::from(matches!(heard, Some(Said::Weather(reading)) if reading.data == data));
    }
    findings.check("sensors that are there", all, 3);
    findings.check("of them heard as the app did", right, all);
}

fn try_the_pages(findings: &mut Findings, ears: &mut dyn ears::Ears) {
    let (mut all, mut right, mut others) = (0, 0, 0);
    for case in PAGES.split("\n\n") {
        let Some(pulses) = case.lines().find_map(|line| line.strip_prefix("pulses: ")) else { continue };
        let mut sent = case.lines().filter_map(|line| line.strip_prefix("sent: "));
        all += sent.clone().count() as u32;
        ears.listen_for(Wanted::Frequency);
        let mut said = |said: Option<Said>| {
            let Some(said) = said else { return };
            let mut fields = sent.next().unwrap_or_default().split(' ').map(|field| field.parse().unwrap_or(u32::MAX));
            let fields = [(); 3].map(|()| fields.next());
            let is_it = matches!(said, Said::Page(page) if {
                let call = page.page().call;
                fields == [call.speed.bits_per_second(), call.address, call.function as u32].map(Some)
            });
            if is_it { right += 1 } else { others += 1 }
        };
        for pulse in numbers(pulses) {
            said(ears.hear(pulse));
        }
        said(ears.silence());
    }
    findings.is("there are many pages", all > 40);
    findings.check("of them heard as they were sent", right, all);
    findings.check("pages that nobody sent", others, 0);
}
