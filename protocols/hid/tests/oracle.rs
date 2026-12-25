// SPDX-License-Identifier: GPL-3.0-only

//! The reports against those of Momentum, for presses in any order. `cargo oracle hid`.

use std::process::ExitCode;

use oxiflipper_hid::{Buttons, Key, Keyboard, Link, Media, Modifiers, Mouse, Report, Slots};
use oxiflipper_oracle::{Difference, Oracle, Subject, Trouble, run};
use proptest::prelude::*;
use serde::Deserialize;

fn main() -> ExitCode {
    run("hid", |run| run.compare::<Reports>())
}

#[derive(Deserialize)]
struct Seen {
    reports: Vec<(u32, String)>,
}

/// The report after each thing that is pressed or let go of.
struct Reports;

#[derive(Clone, Copy, Debug)]
enum Do {
    Press(Modifiers, Option<Key>),
    Release(Modifiers, Option<Key>),
    PressMedia(Media),
    ReleaseMedia(Media),
    PressMouse(Buttons),
    ReleaseMouse(Buttons),
    Move(i8, i8),
    Scroll(i8),
}

impl Do {
    /// Few keys, so that the same one often comes again.
    fn any() -> impl Strategy<Value = Self> {
        let keys = || {
            let key =
                prop::option::weighted(0.8, (4..14_u8).prop_map(|usage| Key::new(usage).expect("it is not zero")));
            (prop_oneof![Just(0_u8), any::<u8>()].prop_map(Modifiers::new), key)
        };
        let media = || prop::sample::select(&[Media::MUTE, Media::GLOBE, Media::PLAY, Media::BACK][..]);
        let buttons = || {
            let all = [Buttons::LEFT, Buttons::RIGHT, Buttons::MIDDLE, Buttons::LEFT | Buttons::RIGHT];
            prop::sample::select(all.to_vec())
        };
        prop_oneof![
            3 => keys().prop_map(|(modifiers, key)| Self::Press(modifiers, key)),
            2 => keys().prop_map(|(modifiers, key)| Self::Release(modifiers, key)),
            1 => media().prop_map(Self::PressMedia),
            1 => media().prop_map(Self::ReleaseMedia),
            1 => buttons().prop_map(Self::PressMouse),
            1 => buttons().prop_map(Self::ReleaseMouse),
            1 => any::<(i8, i8)>().prop_map(|(x, y)| Self::Move(x, y)),
            1 => any::<i8>().prop_map(Self::Scroll),
        ]
    }

    fn words(self) -> String {
        let keys = |modifiers: Modifiers, key: Option<Key>| {
            u16::from(modifiers.bits()) << 8 | u16::from(key.map_or(0, Key::usage))
        };
        match self {
            Self::Press(modifiers, key) => format!("press {}", keys(modifiers, key)),
            Self::Release(modifiers, key) => format!("release {}", keys(modifiers, key)),
            Self::PressMedia(media) => format!("press_media {}", media.usage()),
            Self::ReleaseMedia(media) => format!("release_media {}", media.usage()),
            Self::PressMouse(buttons) => format!("press_mouse {}", buttons.bits()),
            Self::ReleaseMouse(buttons) => format!("release_mouse {}", buttons.bits()),
            Self::Move(x, y) => format!("move {x} {y}"),
            Self::Scroll(wheel) => format!("scroll {wheel}"),
        }
    }
}

fn hex(report: Report, link: Link) -> String {
    let number = (link == Link::Bluetooth).then_some(report.number());
    let bytes = report.bytes(link).expect("both links know all reports");
    number.iter().chain(bytes.iter()).map(|byte| format!("{byte:02X}")).collect()
}

/// Momentum presses a key again that is already down, in a second place. Then each release takes one of the two.
fn presses_twice((_, steps): &(Link, Vec<Do>)) -> bool {
    let (mut keys, mut media) = (Slots::<Key, 6>::default(), Slots::<Media, 2>::default());
    steps.iter().any(|step| match *step {
        Do::Press(_, Some(key)) => keys.contains(key) || !keys.press(key),
        Do::Release(_, Some(key)) => keys.release(key) && false,
        Do::PressMedia(key) => media.contains(key) || !media.press(key),
        Do::ReleaseMedia(key) => media.release(key) && false,
        _ => false,
    })
}

impl Subject for Reports {
    type Input = (Link, Vec<Do>);
    type Answer = Vec<String>;
    const NAME: &'static str = "reports";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[Difference {
        why: "a key that is down is not pressed again, and Momentum gives it a second place",
        is: |input, _, _| presses_twice(input),
    }];

    fn inputs() -> BoxedStrategy<Self::Input> {
        (prop::sample::select(&[Link::Usb, Link::Bluetooth][..]), prop::collection::vec(Do::any(), 1..12)).boxed()
    }

    fn ours((link, steps): &Self::Input) -> Self::Answer {
        let (mut keyboard, mut mouse, mut media) = (Keyboard::default(), Mouse::default(), Slots::default());
        let mut reports = Vec::new();
        for step in steps {
            let report = match *step {
                Do::Press(modifiers, key) => {
                    keyboard.modifiers |= modifiers;
                    key.map(|key| keyboard.keys.press(key));
                    Report::Keyboard(keyboard)
                }
                Do::Release(modifiers, key) => {
                    keyboard.modifiers = keyboard.modifiers.without(modifiers);
                    key.map(|key| keyboard.keys.release(key));
                    Report::Keyboard(keyboard)
                }
                Do::PressMedia(key) => {
                    media.press(key);
                    Report::Media(media)
                }
                Do::ReleaseMedia(key) => {
                    media.release(key);
                    Report::Media(media)
                }
                Do::PressMouse(buttons) => {
                    mouse.buttons = mouse.buttons | buttons;
                    Report::Mouse(mouse)
                }
                Do::ReleaseMouse(buttons) => {
                    mouse.buttons = mouse.buttons.without(buttons);
                    Report::Mouse(mouse)
                }
                Do::Move(x, y) => Report::Mouse(Mouse { x, y, ..mouse }),
                Do::Scroll(wheel) => Report::Mouse(Mouse { wheel, ..mouse }),
            };
            reports.push(hex(report, *link));
        }
        reports
    }

    fn theirs(oracle: &mut Oracle, (link, steps): &Self::Input) -> Result<Self::Answer, Trouble> {
        let link = if *link == Link::Bluetooth { "bluetooth" } else { "usb" };
        let words: Vec<String> = steps.iter().map(|step| step.words()).collect();
        let seen: Seen = oracle.ask(&format!("badusb press {link} {}", words.join(" ")))?;
        Ok(seen.reports.into_iter().map(|(_, report)| report).collect())
    }
}
