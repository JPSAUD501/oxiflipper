// SPDX-License-Identifier: GPL-3.0-only

//! Asks a protocol all that is recorded about it: `crates/golden/recorded/subghz`, which `tools/oracle/README.md`
//! describes. A new protocol only has to say how upstream writes its facts, and call [`Tested::check`].

use std::sync::LazyLock;

use oxiflipper_golden::Case;
use oxiflipper_signal::{Encoder, Pulse, Repeat};
use oxiflipper_subghz::{
    Code, Fact, Key, Learning, MakerKey, Name, Needs, New, Owner, Press, Protocol, Refused, Remote, Search, Secret,
    Signal, Step,
};

use crate::support::{START, Said, codes, hear, joined, open, press, pulse, text, updated, write};

pub struct Tested {
    pub protocol: Protocol,
    /// What a person reads of a code in the other firmware.
    pub text: fn(&Code, &[Fact]) -> String,
    /// Cases of `encode` where upstream sends something else than the remote would, so ours has to differ. What we send
    /// is only heard again then. A line of `presses` can be here too, and is not asked.
    pub better: &'static [&'static str],
}

/// Made up, as all of them are here.
static KEYS: LazyLock<Vec<MakerKey>> = LazyLock::new(|| {
    let golden = oxiflipper_golden::open("subghz/keys");
    let key = |case: &Case| MakerKey {
        name: Name::new(case.name()).expect("it is short"),
        learning: Learning::from_number(case.get("learning").parse().expect("it is a number")).expect("it is known"),
        key: u64::from_str_radix(case.get("key"), 16).expect("it is in hex"),
    };
    golden.cases().iter().map(key).collect()
});

fn key(name: &str) -> &'static MakerKey {
    KEYS.iter().find(|key| key.name.as_str() == name).expect("it is in the list")
}

/// The code as it is after the search for its maker, and what the search found. The tables are those of the oracle
/// (`tools/oracle/src/subghz.c`).
pub fn secret(code: &Code) -> (Code, Secret) {
    match code.protocol().needs() {
        Needs::Nothing => (*code, Secret::None),
        Needs::Maker => {
            let codes = codes();
            let mut search = Search::new(&*codes, code);
            let _ = search.is_over() || KEYS.iter().any(|key| search.offer(&*codes, key));
            search.finish(&*codes)
        }
        Needs::NiceFlorSTable => (*code, table("3A91C5074FE2186DB87E2C53F1960DAB64D93F80A712EE4B05C87631BD5AF429")),
        Needs::AlutechAt4nTable => (*code, table("6AF37BE054761032A1B2C3D4ECA864215E6F708192A3B4C513579BDF00000000")),
    }
}

fn table(digits: &str) -> Secret {
    let mut table = [0; 32];
    for (at, byte) in table.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[at * 2..][..2], 16).expect("it is in hex");
    }
    Secret::Table(table)
}

fn code_of(file: &str) -> (Code, u32) {
    let saved = open(file).unwrap_or_else(|error| panic!("{error:?} in {file}"));
    let Signal::Code(code) = saved.signal else { panic!("{file} has no code") };
    (code, saved.mode)
}

/// The word after a label, in what a person reads.
fn read_out<'t>(text: &'t str, label: &str) -> &'t str {
    let (_, rest) = text.split_once(label).unwrap_or_else(|| panic!("{text} has no {label}"));
    rest.split_whitespace().next().expect("something comes after it")
}

/// `60-68 76` for 60, 64, 68 and 76.
fn percents(ranges: &str) -> Vec<u32> {
    let numbers = |range: &str| {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        let number = |text: &str| text.parse::<u32>().expect("it is a number");
        (number(first)..=number(last)).step_by(4).collect::<Vec<_>>()
    };
    ranges.split_whitespace().flat_map(numbers).collect()
}

impl Tested {
    pub fn check(&self) {
        self.is_the_protocol_that_upstream_has();
        self.hears_the_captures();
        self.sends_and_hears_itself();
        self.goes_on_from_press_to_press();
        self.makes_new_remotes();
    }

    pub fn say(&self, code: &Code, secret: &Secret) -> String {
        let mut facts = Vec::new();
        codes().facts(code, secret, &mut |fact| facts.push(fact));
        assert!(facts.len() <= Fact::MOST, "{facts:?}");
        (self.text)(code, &facts)
    }

    /// Whether it is right, as far as anybody knows.
    fn checksum(&self, code: &Code, secret: &Secret) -> Option<bool> {
        let mut is_right = None;
        codes().facts(code, secret, &mut |fact| {
            if let Fact::Checksum(_, known) = fact {
                is_right = known;
            }
        });
        is_right
    }

    /// Goes through the cases of a golden file that are about this protocol.
    fn each(&self, golden: &str, check: impl Fn(&Case)) {
        let first = format!("Protocol: {}\n", self.protocol.name());
        let golden = oxiflipper_golden::open(golden);
        golden.cases().iter().filter(|case| text(case, "file").starts_with(&first)).for_each(check);
    }

    fn is_the_protocol_that_upstream_has(&self) {
        let golden = oxiflipper_golden::open("subghz/protocols");
        let case = golden.cases().iter().find(|case| case.name() == self.protocol.name()).expect("upstream has it");
        assert_eq!(self.protocol.is_rolling(), case.get("type") == "dynamic", "{}", case.name());
        let has = |flag| case.get("flags").split(' ').any(|other| other == flag);
        assert_eq!(self.protocol.can_be_saved(), has("save"), "{}", case.name());
        assert_eq!(self.protocol.can_be_sent(), has("send"), "{}", case.name());
    }

    fn hears_the_captures(&self) {
        self.each("subghz/captures", |case| {
            let mut heard = hear(case.pulses("pulses").into_iter().map(pulse));
            // Where upstream needs to hear a code twice, the piece has it twice.
            heard.dedup();
            let [heard] = heard.as_slice() else { panic!("{}: {heard:?}", case.name()) };
            let (code, secret) = secret(heard);
            assert_eq!(self.say(&code, &secret), text(case, "text"), "{}", case.name());
            assert_eq!(write(code.lines()), text(case, "file"), "{}", case.name());
        });
    }

    fn sends_and_hears_itself(&self) {
        self.each("subghz/encode", |case| {
            let name = case.name();
            let file = START.to_owned() + &text(case, "file");
            let (saved, mode) = code_of(&file);
            // Upstream made this one with no key at all, so nothing is in it.
            if saved.key() == 0 {
                return;
            }
            let (code, secret) = secret(&saved);
            assert_eq!(self.say(&code, &secret), text(case, "text"), "{name}");
            let pressed = Press { mode, ..Press::of(Key::Ok) };
            let sending = press(&code, &pressed, &secret).unwrap_or_else(|error| panic!("{name}: {error:?}"));

            if self.better.contains(&name) {
                self.is_better(&code, &secret, sending.said);
                return;
            }
            let after = case.find("after").map_or(file.clone(), |_| START.to_owned() + &text(case, "after"));
            assert_eq!(updated(&file, &sending.kept), after, "{name}");

            let part = |key| case.find(key).map_or(Vec::new(), |_| case.pulses(key));
            let count: usize = case.get("rounds").parse().expect("it is a number");
            let recorded = |count| -> Vec<i32> { [part("before"), part("round").repeat(count), part("end")].concat() };
            let few = recorded(count.min(8));
            let recorded = recorded(count);
            let expected = joined(recorded.iter().copied().map(pulse));
            let mut sent = joined(sending.said.clone().chain(endless(sending.said)).take(recorded.len() * 2));
            sent.truncate(expected.len());
            // Nothing says how long the silence at the end is.
            let wrong = (0..expected.len() - 1).find(|at| sent.get(*at) != expected.get(*at));
            if let Some(at) = wrong {
                let (sent, expected) = (sent.get(at..at + 9), expected.get(at..at + 9));
                panic!("{name}: from pulse {at} on it is\n{sent:?}, and not\n{expected:?}");
            }

            let first = |percent: u32| {
                let stretched = |signed: &i32| {
                    let length = i64::from(*signed) * i64::from(percent) / 100;
                    pulse(length.clamp(-999_999, 999_999) as i32)
                };
                hear(few.iter().map(stretched)).into_iter().next()
            };
            let heard = first(100);
            if case.find("heard") == Some("nothing") {
                assert_eq!(heard, None, "{name}");
                return;
            }
            let heard = heard.unwrap_or_else(|| panic!("{name} is not heard"));
            let (owned, found) = self::secret(&heard);
            if heard.protocol() == self.protocol {
                assert_eq!(self.say(&owned, &found), text(case, "heard_text"), "{name}");
            }
            if case.find("heard").is_some() {
                assert_eq!(write(owned.lines()), text(case, "heard"), "{name}");
            }
            // Two protocols can fit the same signal, and hear it by turns.
            let mut protocols = vec![heard.protocol()];
            let mut later = Vec::new();
            for code in hear(recorded.iter().copied().map(pulse)) {
                if !protocols.contains(&code.protocol()) {
                    protocols.push(code.protocol());
                    later.push(write(code.lines()));
                }
            }
            let expected: Vec<Vec<u8>> = case.all("heard_later").map(oxiflipper_golden::unquote).collect();
            assert_eq!(later, expected.iter().map(|file| String::from_utf8_lossy(file)).collect::<Vec<_>>(), "{name}");

            let sent = |code: &Code| (code.protocol(), code.bits(), code.key());
            let is_heard = |percent: &u32| first(*percent).is_some_and(|code| sent(&code) == sent(&heard));
            let at: Vec<u32> = (60..=140).step_by(4).filter(is_heard).collect();
            let mut expected = percents(case.get("heard_at_percent"));
            // We hear these from the first silence between two of them on, and upstream only when that silence can pass
            // for a part of a code.
            if self.protocol == Protocol::ReversRb2 {
                expected.extend((116..=128).step_by(4));
            }
            assert_eq!(at, expected, "{name}");

            for (field, key) in [("up", Key::Up), ("down", Key::Down), ("left", Key::Left), ("right", Key::Right)] {
                let other = match press(&code, &Press { key, ..pressed }, &secret) {
                    Ok(other) => other,
                    Err(error) => {
                        assert_eq!(case.find(field), None, "{name}");
                        let is_offered = codes().button(&code, key, &secret).is_some();
                        assert_eq!(is_offered, error != Refused::NoSuchButton, "{name} {field}");
                        continue;
                    }
                };
                let expected = case.find(field).map_or(after.clone(), |_| START.to_owned() + &text(case, field));
                assert_eq!(updated(&file, &other.sent), expected, "{name} {field}");
                // The button that was saved stays. Only its counter moves, and not when another one teaches a receiver.
                let is_that_button = codes().button(&code, key, &secret) == codes().button(&code, Key::Ok, &secret);
                let kept = if is_that_button { vec![other.sent] } else { vec![code, sending.kept] };
                assert!(kept.contains(&other.kept), "{name} {field}");
            }
        });
    }

    fn makes_new_remotes(&self) {
        let from = format!("new {} 0x", self.protocol.name());
        self.each("subghz/encode", |case| {
            let Some(numbers) = case.name().strip_prefix(&from) else { return };
            let words: Vec<&str> = numbers.split(' ').collect();
            let [serial, _, counter, seed, maker] = words[..] else { panic!("{} has another form", case.name()) };
            let number =
                |text: &str| u32::from_str_radix(text.trim_start_matches("0x"), 16).expect("it is a number in hex");
            let file = text(case, "file");
            let (saved, _) = code_of(&(START.to_owned() + &file));
            let secret = match self.protocol.needs() {
                Needs::Maker => Secret::Maker(match maker {
                    "AN-Motors" => Owner::AN_MOTORS,
                    "HCS101" => Owner::HCS101,
                    maker => Owner::of(key(maker)).expect("the key says how it is used"),
                }),
                _ => secret(&saved).1,
            };
            // Upstream does not always take the button that it is asked for, and some protocols count once before they
            // write the file.
            let button = codes().button(&saved, Key::Ok, &secret).expect("it has one");
            let counted = codes().remote(&saved, &secret).and_then(|remote| remote.counter);
            let remote = Remote { serial: number(serial).into(), button, counter: counted.or(Some(number(counter))) };
            let seed = Some(number(seed)).filter(|seed| *seed != 0);
            let new = New { protocol: self.protocol, bits: saved.bits(), remote, seed };
            let code = codes().create(&new, &secret).expect("it can be made");
            if saved.key() == 0 {
                let sending = press(&code, &Press::of(Key::Ok), &secret).expect("it can be sent");
                self.is_better(&code, &secret, sending.said);
            } else if self.checksum(&saved, &secret) == Some(false) {
                // Upstream made it with a checksum that is not its own.
                assert_eq!((code.key(), self.checksum(&code, &secret)), (saved.key(), Some(true)), "{}", case.name());
            } else {
                assert_eq!(write(code.lines()), file, "{}", case.name());
            }
        });
    }

    /// What "Add manually" makes in one step upstream, from the numbers that a person would give here. For a protocol
    /// that keeps how fast it is, that is one of these numbers.
    pub fn makes_what_is_added_by_hand(&self) {
        let from = format!("by hand {} ", self.protocol.name());
        self.each("subghz/encode", |case| {
            if !case.name().starts_with(&from) {
                return;
            }
            let file = text(case, "file");
            let (saved, _) = code_of(&(START.to_owned() + &file));
            let remote = codes().remote(&saved, &Secret::None).expect("it has a serial");
            let new = New { protocol: self.protocol, bits: saved.bits(), remote, seed: None };
            let code = codes().create(&new, &Secret::None).expect("it can be made");
            assert_eq!(write(code.with(*saved.extra()).lines()), file, "{}", case.name());
        });
    }

    /// Whoever hears it finds the same remote, one press later.
    fn is_better(&self, code: &Code, secret: &Secret, said: Said) {
        let heard = hear(said.clone().chain(endless(said)).take(1000));
        let (heard, found) = self::secret(heard.first().expect("it is heard"));
        assert_eq!(found, *secret);
        let mut remote = codes().remote(code, secret).expect("it has a serial");
        remote.counter = remote.counter.map(|counter| counter + 1);
        assert_eq!(codes().remote(&heard, &found), Some(remote));
    }

    fn goes_on_from_press_to_press(&self) {
        let golden = oxiflipper_golden::open("subghz/presses");
        let Some(case) = golden.cases().iter().find(|case| case.name() == self.protocol.name()) else { return };
        let (code, _) = code_of(&(START.to_owned() + &text(case, "file")));
        let (code, secret) = secret(&code);
        let say = |code: &Code| self.say(code, &secret);
        if let Some(counter) = case.find("counter") {
            assert_eq!(read_out(&say(&code), "Cnt:"), counter);
        }
        let mut known = vec![code];
        for (key, value) in case.fields() {
            let expected: Vec<&str> = value.split(' ').collect();
            let (what, which) = key.split_once(' ').unwrap_or_default();
            let step = |key| match which {
                "-2147483647" => Press { step: Step::AroundZero, ..Press::of(key) },
                _ => Press { step: Step::By(which.parse().expect("it is a number")), ..Press::of(key) },
            };
            let pressed = match what {
                "step" => step(Key::Ok),
                "up" => step(Key::Up),
                "mode" => Press { mode: which.parse().expect("it is a number"), ..Press::of(Key::Ok) },
                "button" => {
                    // The code that teaches a receiver may say no button.
                    let button =
                        |code: &Code| say(code).contains("Btn:").then(|| read_out(&say(code), "Btn:").to_owned());
                    let is_it = |code: &&Code| button(code).as_deref() == Some(which);
                    let from = *known.iter().find(is_it).unwrap_or_else(|| panic!("no key leads to {which}"));
                    let mut buttons = Vec::new();
                    for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
                        let sent = press(&from, &Press::of(key), &secret).ok().map(|sending| sending.sent);
                        buttons.push(sent.as_ref().and_then(button).unwrap_or(which.to_owned()));
                        known.extend(sent);
                    }
                    // Upstream has two ways to say that a key does nothing, and one of them sends what was saved.
                    let expected = expected.into_iter().map(|button| if button == "-" { which } else { button });
                    let expected: Vec<&str> = expected.collect();
                    assert_eq!(buttons, expected, "{} {key}", case.name());
                    continue;
                }
                _ => continue,
            };
            if self.better.contains(&key) {
                continue;
            }
            let mut code = code;
            for counter in expected {
                code = press(&code, &pressed, &secret).expect("it can be sent").sent;
                assert_eq!(read_out(&say(&code), "Cnt:"), counter, "{} {key}", case.name());
            }
        }
    }
}

/// The same code again and again.
fn endless(mut said: Said) -> impl Iterator<Item = Pulse> {
    said.again();
    Repeat::new(said, 1, || true)
}

/// Looks for one fact among those of a code.
pub fn find<T>(facts: &[Fact], is_it: impl Fn(&Fact) -> Option<T>) -> Option<T> {
    facts.iter().find_map(is_it)
}
