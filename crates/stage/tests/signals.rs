// SPDX-License-Identifier: GPL-3.0-only

//! A signal that is made while it goes out, by infrared and by radio, and what a radio says before and beside it.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, Buttons, Ending, Lasts, News, Part, Pin, Radio, Refusal, Right, Rights, Tuning, With,
    signal::{Carrier, Pulse},
    subghz::{self, Preset, Step},
};
use oxiflipper_stage::{Act, Stage};
use plain::{Does, Plain, stage};

const HERE: Tuning = Tuning::new(433_920_000, Preset::Am650);
const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

/// OK sends a mark and a pause again and again, as long as the number that Up changes, and Left does it by radio. Right
/// sends three of them, and Down does not say that it sends.
struct Siren {
    length: u32,
    left: Option<u32>,
    said: Vec<Result<(), Refusal>>,
    ends: Vec<Ending>,
    is_high: bool,
}

impl Does for Siren {
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);

    fn open(_: &mut With<'_>) -> Self {
        Self { length: 500, left: None, said: Vec::new(), ends: Vec::new(), is_high: false }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        self.left = (key == Key::Right).then_some(3);
        let said = match key {
            Key::Up => {
                self.length = 9000;
                return;
            }
            Key::Left => with.hardware.subghz().send_made(&HERE, Lasts::UntilStopped),
            _ => with.hardware.infrared().send_made(CARRIER, Lasts::Once),
        };
        self.said.push(said);
    }

    fn news(&mut self, news: News<'_>, _: &mut With<'_>) {
        if let News::Ended(_, ending) = news {
            self.ends.push(ending);
        }
    }

    fn pulses(&mut self, _: Part, into: &mut [Pulse], _: &mut With<'_>) -> usize {
        let count = self.left.map_or(into.len(), |left| into.len().min(left as usize));
        self.left = self.left.map(|left| left - count as u32);
        for place in &mut into[..count] {
            self.is_high = !self.is_high;
            *place = Pulse::new(self.is_high.into(), self.length);
        }
        count
    }
}

fn length(stage: &Stage<Plain<Siren>>) -> u32 {
    stage.made().iter().map(|pulse| pulse.length()).sum()
}

#[test]
fn a_signal_without_an_end_is_made_a_moment_before_it_goes_out() {
    for (key, part) in [(Key::Ok, Part::Infrared), (Key::Left, Part::SubGhz)] {
        let mut stage = stage::<Siren>();
        stage.down(key);
        stage.up(key);
        assert_eq!(stage.app().0.said, [Ok(())]);
        let mut before = length(&stage);
        for _ in 0..50 {
            stage.wait(100);
            let made = length(&stage) - before;
            assert!((90_000..=150_000).contains(&made), "{made} in 100 ms");
            before = length(&stage);
        }
        // What the person does while it goes out is in it at once, though each pulse is longer than all of a piece was.
        stage.down(Key::Up);
        let (count, before) = (stage.made().len(), length(&stage));
        stage.wait(300);
        assert!(stage.made()[count..].iter().any(|pulse| pulse.length() == 9000));
        assert!(length(&stage) - before < 300_000 + 32 * 9000);
        stage.up(Key::Up);
        stage.press(Key::Back);
        let count = stage.made().len();
        stage.wait(500);
        assert_eq!((stage.made().len(), stage.uses(part)), (count, false));
        assert_eq!(stage.app().0.ends, [Ending::Stopped]);
    }
}

#[test]
fn a_signal_that_is_made_ends_when_the_app_has_no_more_and_begins_with_a_key() {
    let mut stage = stage::<Siren>();
    stage.press(Key::Down);
    assert_eq!(stage.app().0.said, [Err(Refusal::NotAllowed(Ban::Key))]);
    stage.press(Key::Right);
    assert_eq!(stage.made(), [Pulse::high(500), Pulse::low(500), Pulse::high(500)]);
    assert_eq!(stage.app().0.ends, [Ending::Whole]);
}

/// Sends the button above the saved one with OK. Left shows the radio on a pin, and Right takes it back.
struct Panel {
    said: Vec<Result<(), Refusal>>,
    region: Option<String>,
}

impl Does for Panel {
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio).with(Right::Pins);

    fn open(with: &mut With<'_>) -> Self {
        let radio = with.hardware.subghz();
        let said = vec![radio.listen_raw(&HERE, 10_000), radio.mirror(Some(Pin::C3))];
        Self { said, region: radio.region().map(|region| region.name().to_owned()) }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let radio = with.hardware.subghz();
        self.said.push(match key {
            Key::Ok => {
                let step = Step::By(5);
                radio.press_file("/ext/subghz/Gate.sub", subghz::Key::Up, step, Radio::Chosen, Lasts::Once)
            }
            Key::Left => radio.mirror(Some(Pin::C3)),
            Key::Right => radio.mirror(None),
            _ => radio.may_send(433_920_000).map(|band| assert!((band.from..=band.to).contains(&433_920_000))),
        });
    }
}

#[test]
fn only_a_button_that_the_remote_has_is_sent() {
    let mut stage = stage::<Panel>();
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.said.last(), Some(&Err(Refusal::NotPossible)));
    stage.change_bench(|bench| bench.buttons = Buttons::NONE.with(subghz::Key::Up));
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.said.last(), Some(&Ok(())));
    let press = Act::PressesButton("/ext/subghz/Gate.sub".to_owned(), subghz::Key::Up, Step::By(5));
    assert!(stage.done().iter().any(|done| done.act == press));
}

#[test]
fn the_region_says_why_nothing_goes_out() {
    let mut stage = stage::<Panel>();
    assert_eq!(stage.app().0.region.as_deref(), Some("BR"));
    let mut ask = |change: fn(&mut oxiflipper_stage::Bench)| {
        stage.change_bench(change);
        stage.press(Key::Up);
        *stage.app().0.said.last().expect("it asked")
    };
    assert_eq!(ask(|_| ()), Ok(()));
    assert_eq!(ask(|bench| bench.rests = Some(7)), Err(Refusal::NotAllowed(Ban::Airtime { minutes: 7 })));
    assert_eq!(ask(|bench| bench.country = None), Err(Refusal::NotAllowed(Ban::Region)));
}

#[test]
fn the_pin_with_the_radio_on_it_takes_a_key_and_ends_with_the_lock() {
    let mut stage = stage::<Panel>();
    assert_eq!(stage.app().0.said, [Ok(()), Err(Refusal::NotAllowed(Ban::Key))]);
    stage.press(Key::Left);
    assert!(stage.uses(Part::Pins));
    stage.press(Key::Right);
    let mirrors: Vec<_> = stage.done().iter().filter(|done| matches!(done.act, Act::Mirrors(_))).collect();
    assert_eq!(mirrors.len(), 2);
    stage.press(Key::Left);
    stage.lock();
    stage.wait(100);
    assert!(!stage.uses(Part::Pins) && stage.uses(Part::SubGhz));
}
