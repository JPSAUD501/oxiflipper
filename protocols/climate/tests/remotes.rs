// SPDX-License-Identifier: GPL-3.0-only

//! The remotes, against what Momentum's apps sent and saved when the same keys were pressed, and against what others heard
//! from real ones.

use oxiflipper_climate::{Code, Reader, hitachi, midea, mitsubishi};
use oxiflipper_files::{Error, Line, Writer, parts};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_infrared::{Raw, Signal};
use oxiflipper_signal::{Level, Pulse};

/// The app takes the end of a timer that was never set for that of one that is over, as it opens. So it shows that the
/// machine is on, only because the timer that turns it off still runs.
const OURS: &str = "hitachi opened with only the timer that turns off";

fn text<'a>(lines: impl IntoIterator<Item = Line<'a>>) -> String {
    let mut writer = Writer::new(lines);
    let (mut text, mut piece) = (Vec::new(), [0; 64]);
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("it is ASCII"),
            count => text.extend(&piece[..count]),
        }
    }
}

macro_rules! read {
    ($maker:ident, $text:expr) => {{
        let mut reader = Reader::<$maker::Remote>::new();
        parts($text, |part| reader.read(&part)).and_then(|()| reader.finish())
    }};
}

/// The cases of a maker, but for the one with a signal.
fn cases<'a>(golden: &'a Golden, maker: &str) -> Vec<&'a Case> {
    let is_of = |case: &&Case| case.name().starts_with(maker) && !case.name().ends_with(" signal");
    let cases: Vec<&Case> = golden.cases().iter().filter(is_of).collect();
    assert!(!cases.is_empty());
    cases
}

/// The remote that the app opens with. A file that is wrong is not read, and the app then begins from the start.
fn opened<R: Default>(case: &Case, read: impl Fn(&[u8]) -> Result<R, Error>, write: impl Fn(&R) -> String) -> R {
    let Some(before) = case.find("before").map(|_| case.quoted("before")) else { return R::default() };
    let remote = read(&before);
    assert_eq!(remote.is_err(), case.name().contains(" a file "), "{}", case.name());
    if let Ok(remote) = &remote {
        assert_eq!(write(remote).as_bytes(), before, "{}", case.name());
    }
    remote.unwrap_or_default()
}

/// Goes through what happened. Each time, what goes out has to be what the app sent.
fn play<R>(case: &Case, remote: &mut R, mut act: impl FnMut(&mut R, &str, &str) -> Option<Code>) {
    let mut sent = None;
    for (at, (what, value)) in case.fields().enumerate() {
        match what {
            "sent" => {
                let code: Code = sent.take().unwrap_or_else(|| panic!("{}, line {at}: nothing went out", case.name()));
                assert_eq!(hex(code), value, "{}, line {at}", case.name());
            }
            "before" => {}
            _ => {
                assert_eq!(sent, None, "{}, line {at}", case.name());
                sent = act(remote, what, value);
            }
        }
    }
}

/// How it goes through the air, and that a recording of it is the same.
fn check_signal(case: &Case, code: Code) {
    assert_eq!(case.get("carrier"), "38000 0.33");
    let mut heard = case.pulses("pulses");
    // The space at the end is a part of the silence after it.
    heard.pop_if(|last| *last < 0);
    let mut pulses = code.play();
    assert_eq!(pulses.next(), Some(Pulse::low(180_000)));
    let signed = |pulse: Pulse| {
        let length = pulse.length() as i32;
        if pulse.level() == Level::High { length } else { -length }
    };
    assert_eq!(pulses.map(signed).collect::<Vec<_>>(), heard);

    let mut room = [0; Code::LENGTHS];
    let raw = Raw::new(Code::CARRIER, code.lengths(&mut room)).expect("it is not too long");
    assert_eq!(raw.carrier(), Code::CARRIER);
    assert!(Signal::Raw(raw).play(false).eq(code.play()));
}

fn hex(code: Code) -> String {
    code.bytes().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn hitachi_does_what_the_app_does() {
    use hitachi::{Remote, Side, Step};
    for case in cases(&open("apps/climate"), "hitachi") {
        let mut remote = opened(case, |text| read!(hitachi, text), |remote| text(remote.lines()));
        let mut now = 0;
        play(case, &mut remote, |remote: &mut Remote, what, value| {
            let step = remote.step.minutes();
            let mut change = |by: &dyn Fn(&mut hitachi::Timers)| {
                if let Some(timers) = remote.timers_mut() {
                    by(timers);
                }
                None
            };
            match (what, value) {
                ("opened" | "time", time) => {
                    now = time.parse().expect("it is a number");
                    remote.tick(now);
                    None
                }
                ("press", "power") => Some(remote.set_power(!remote.is_on())),
                ("press", "mode") => remote.set_mode(remote.next_mode()),
                ("press", "fan") => remote.set_fan(remote.fan().next()),
                ("press", "vane") => remote.set_vane(remote.vane().next()),
                ("press", "temp_up") => remote.warmer(),
                ("press", "temp_down") => remote.cooler(),
                ("press", "reset_filter") => Some(remote.reset_filter()),
                ("press", "timer_set") => Some(remote.press_timer(now)),
                ("press", "timer_reset") => Some(remote.reset_timer()),
                ("hold", "timer_set") => remote.test(now),
                ("press", "timer_on_h_inc") => change(&|timers| timers.on = timers.on.plus(60)),
                ("press", "timer_on_h_dec") => change(&|timers| timers.on = timers.on.minus(60)),
                ("press", "timer_on_m_inc") => change(&|timers| timers.on = timers.on.plus(step)),
                ("press", "timer_on_m_dec") => change(&|timers| timers.on = timers.on.minus(step)),
                ("press", "timer_off_h_inc") => change(&|timers| timers.off = timers.off.plus(60)),
                ("press", "timer_off_h_dec") => change(&|timers| timers.off = timers.off.minus(60)),
                ("press", "timer_off_m_inc") => change(&|timers| timers.off = timers.off.plus(step)),
                ("press", "timer_off_m_dec") => change(&|timers| timers.off = timers.off.minus(step)),
                ("reset", _) => {
                    *remote = Remote::default();
                    None
                }
                ("set", setting) => {
                    let (name, number) = setting.split_once(' ').expect("it has a number");
                    let number: usize = number.parse().expect("it is one");
                    match name {
                        "side" => remote.side = Side::ALL[number],
                        "step" => remote.step = Step::ALL[number],
                        _ => remote.allow_auto(number == 1),
                    }
                    None
                }
                ("after", _) => None,
                other => panic!("{other:?} is not known"),
            }
        });
        if case.name() == OURS {
            assert!(!remote.is_on());
            continue;
        }
        assert_eq!(Ok(remote), read!(hitachi, &case.quoted("after")), "{}", case.name());
        assert_eq!(Ok(remote), read!(hitachi, text(remote.lines()).as_bytes()), "{}", case.name());
    }
}

#[test]
fn midea_does_what_the_app_does() {
    use midea::{Command, Remote};
    for case in cases(&open("apps/climate"), "midea") {
        let mut remote = opened(case, |text| read!(midea, text), |remote| text(remote.lines()));
        play(case, &mut remote, |remote: &mut Remote, what, value| match (what, value) {
            ("press", "power") => Some(remote.set_power(!remote.is_on())),
            ("press", "mode") => remote.set_mode(remote.mode().next()),
            ("press", "fan") => remote.set_fan(remote.fan().next()),
            ("press", "temp_up") => remote.temperature().and_then(|now| remote.set_temperature(now.warmer())),
            ("press", "temp_down") => remote.temperature().and_then(|now| remote.set_temperature(now.cooler())),
            ("press", "swing") => remote.send(Command::Swing),
            ("press", "turbo") => remote.send(Command::Turbo),
            ("press", "led") => remote.send(Command::Display),
            ("press", "clean") => remote.send(Command::Clean),
            ("hold", "swing") => remote.send(Command::VerticalSwing),
            ("hold", "led") => remote.send(Command::DisplayOther),
            ("hold", "fan") => remote.set_silent(!remote.is_silent()),
            ("opened" | "after", _) => None,
            other => panic!("{other:?} is not known"),
        });
        assert_eq!(text(remote.lines()).as_bytes(), case.quoted("after"), "{}", case.name());
    }
}

#[test]
fn mitsubishi_does_what_the_app_does() {
    use mitsubishi::Remote;
    for case in cases(&open("apps/climate"), "mitsubishi") {
        let mut remote = opened(case, |text| read!(mitsubishi, text), |remote| text(remote.lines()));
        play(case, &mut remote, |remote: &mut Remote, what, value| {
            match (what, value) {
                ("press", "power") => return Some(remote.code(false)),
                ("press", "mode") => remote.mode = remote.mode.next(),
                ("press", "fan") => remote.fan = remote.fan.next(),
                ("press", "vane") => remote.vane = remote.vane.next(),
                ("press", "temp_up") => remote.temperature = remote.temperature.warmer(),
                ("press", "temp_down") => remote.temperature = remote.temperature.cooler(),
                ("opened" | "after", _) => return None,
                other => panic!("{other:?} is not known"),
            }
            Some(remote.code(true))
        });
        assert_eq!(text(remote.lines()).as_bytes(), case.quoted("after"), "{}", case.name());
    }
}

#[test]
fn the_signals_are_those_of_the_apps() {
    for case in open("apps/climate").cases().iter().filter(|case| case.name().ends_with(" signal")) {
        let code = match case.name() {
            "hitachi signal" => {
                // Its settings can be read in the bytes, so the remote is brought there.
                let bytes = case.hex("bytes");
                hitachi_like(&bytes).press_timer(0)
            }
            "midea signal" => {
                let mut remote = midea::Remote::default();
                remote.set_power(true);
                remote.send(midea::Command::Clean).expect("it is on")
            }
            _ => {
                let bytes = case.hex("bytes");
                mitsubishi::Remote {
                    mode: mitsubishi::Mode::Heat,
                    temperature: mitsubishi::Temperature::new(bytes[7] + 16).expect("it is one"),
                    fan: *mitsubishi::Fan::ALL.iter().find(|fan| **fan as u8 == bytes[9] & 0x87).expect("it is one"),
                    vane: *mitsubishi::Vane::ALL.iter().find(|vane| **vane as u8 == bytes[9] & 0x78).expect("it is"),
                }
                .code(true)
            }
        };
        assert_eq!(hex(code), case.get("bytes"));
        check_signal(case, code);
    }
}

/// A remote that is on, as one that sent these bytes to set a timer.
fn hitachi_like(bytes: &[u8]) -> hitachi::Remote {
    use hitachi::{Fan, Minutes, Mode, Remote, Side, Temperature, Vane};
    let mut remote = Remote::default();
    remote.set_power(true);
    remote.allow_auto(true);
    remote.side = if bytes[11] & 0x80 == 0 { Side::A } else { Side::B };
    let temperature = Temperature::new((bytes[15] >> 1) + 7).expect("it is one");
    while remote.temperature() < temperature {
        remote.warmer();
    }
    while remote.temperature() > temperature {
        remote.cooler();
    }
    let [low, middle, high] = [bytes[17], bytes[19], bytes[21]].map(u16::from);
    let timers = remote.timers_mut().expect("they do not run");
    timers.off = Minutes::new(low | (middle & 0xF) << 8).expect("it has 12 bits");
    timers.on = Minutes::new(middle >> 4 | high << 4).expect("it has 12 bits");
    remote.set_mode(*Mode::ALL.iter().find(|mode| **mode as u8 == bytes[23] & 0xF).expect("it is one"));
    remote.set_fan(*Fan::ALL.iter().find(|fan| **fan as u8 == bytes[23] & 0xF0).expect("it is one"));
    remote.set_vane(*Vane::ALL.iter().find(|vane| **vane as u8 == bytes[25]).expect("it is one"));
    remote
}

/// What was heard from real remotes, or is known of them, in the tests of IRremoteESP8266 2.8.6: `ir_Hitachi_test.cpp`
/// (HITACHI_AC3), `ir_Coolix_test.cpp` and `ir_Mitsubishi_test.cpp` (MITSUBISHI_AC).
mod outside {
    use super::*;

    #[test]
    fn hitachi_is_as_heard() {
        use hitachi::{Fan, Minutes, Mode, Remote, Vane};
        // Without the lowest bit of the temperature, and so with that of its opposite. See the module.
        let without_bit = |heard: &str, code: Code| {
            let mut bytes: Vec<String> = heard.split(' ').map(str::to_owned).collect();
            for at in [15, 16] {
                let byte = u8::from_str_radix(&bytes[at], 16).expect("it is hex") ^ 1;
                bytes[at] = format!("{byte:02x}");
            }
            assert_eq!(hex(code), bytes.concat());
        };
        let mut remote = Remote::default();
        remote.set_power(true);
        while remote.temperature() < hitachi::Temperature::MOST {
            remote.warmer();
        }
        remote.set_mode(Mode::Heat);
        let off = remote.set_power(false);
        without_bit("01 10 00 40 bf ff 00 e6 19 89 76 01 fe 3f c0 2f d0 18 e7 00 ff a0 5f", off);

        while remote.temperature() > hitachi::Temperature::LEAST {
            remote.cooler();
        }
        remote.set_power(true);
        let cooler = remote.cooler().expect("it is on");
        without_bit("01 10 00 40 bf ff 00 e3 1c 89 76 08 f7 3f c0 15 ea", cooler);
        remote.timers_mut().expect("they do not run").on = Minutes::new(20 * 60).expect("it is not too long");
        let timer = remote.press_timer(0);
        without_bit("01 10 00 40 bf ff 00 e8 17 89 76 0b f4 3f c0 15 ea 00 ff 00 ff 4b b4 18 e7 00 ff", timer);
        assert_eq!(hex(remote.reset_timer()), "01100040bfff00e21d89760df23fc0");

        for _ in 0..3 {
            remote.warmer();
        }
        remote.set_fan(Fan::Low);
        remote.set_vane(Vane::Second);
        let mode = remote.set_mode(Mode::Dry).expect("it is on");
        without_bit("01 10 00 40 bf ff 00 e5 1a 89 76 04 fb 3f c0 1b e4 14 eb 02 fd", mode);
    }

    #[test]
    fn midea_is_as_heard() {
        use midea::{Command, Fan, Mode, Remote, Temperature};
        // There the first bit is the highest, and the opposites are not written.
        let known = |code: Code| {
            let bytes = code.bytes();
            assert!(bytes.chunks(2).all(|pair| pair[0] == !pair[1]));
            [bytes[0], bytes[2], bytes[4]].iter().fold(0, |all, byte| all << 8 | u32::from(byte.reverse_bits()))
        };
        let mut remote = Remote::default();
        assert_eq!(known(remote.set_power(false)), 0xB2_7BE0);
        remote.set_temperature(Temperature::new(24).expect("it is one"));
        assert_eq!(known(remote.set_power(true)), 0xB2_BF40);
        remote.set_temperature(Temperature::new(18).expect("it is one"));
        for (mode, code) in [
            (Mode::Auto, 0xB2_1F18),
            (Mode::Cool, 0xB2_BF10),
            (Mode::Dry, 0xB2_1F14),
            (Mode::Heat, 0xB2_BF1C),
            (Mode::Fan, 0xB2_BFE4),
        ] {
            assert_eq!(remote.set_mode(mode).map(known), Some(code), "{mode:?}");
        }
        for (fan, code) in [(Fan::Low, 0xB2_9FE4), (Fan::Medium, 0xB2_5FE4), (Fan::High, 0xB2_3FE4)] {
            assert_eq!(remote.set_fan(fan).map(known), Some(code), "{fan:?}");
        }
        for (command, code) in [
            (Command::Swing, 0xB2_6BE0),
            (Command::Turbo, 0xB5_F5A2),
            (Command::Display, 0xB5_F5A5),
            (Command::Clean, 0xB5_F5AA),
        ] {
            assert_eq!(remote.send(command).map(known), Some(code), "{command:?}");
        }
    }

    #[test]
    fn mitsubishi_is_as_heard() {
        use mitsubishi::{Fan, Mode, Remote, Temperature, Vane};
        let temperature = Temperature::new(26).expect("it is one");
        let remote = Remote { mode: Mode::Cool, temperature, fan: Fan::One, vane: Vane::Swing };
        assert_eq!(hex(remote.code(false)), "23cb26010000180a367900000000000000e6");
    }
}

/// Whoever waits as long as it says misses nothing, and is not woken for nothing.
#[test]
fn the_timers_say_when_they_go_on() {
    let mut remote = hitachi::Remote::default();
    let timers = remote.timers_mut().expect("they do not run");
    timers.on = timers.on.plus(3);
    timers.off = timers.off.plus(5);
    let mut now = 1000;
    remote.press_timer(now);
    now += 20;
    let mut ticks = 0;
    while let Some(wait) = remote.wakes(now) {
        assert!(!remote.tick(now + wait - 1), "{ticks}");
        now += wait;
        assert!(remote.tick(now), "{ticks}");
        ticks += 1;
        assert_eq!(remote.is_on(), (3..5).contains(&ticks));
    }
    assert_eq!((ticks, now), (5, 1300));
}
