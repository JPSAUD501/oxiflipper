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

    fn words(self, keys: &mut Down, media: &mut Down) -> String {
        let usage = |key: Option<Key>| u16::from(key.map_or(0, Key::usage));
        let with = |modifiers: Modifiers, key: u16| u16::from(modifiers.bits()) << 8 | key;
        match self {
            Self::Press(modifiers, key) => format!("press {}", with(modifiers, keys.press(usage(key)))),
            Self::Release(modifiers, key) => {
                keys.release(usage(key));
                format!("release {}", with(modifiers, usage(key)))
            }
            Self::PressMedia(key) => format!("press_media {}", media.press(key.usage())),
            Self::ReleaseMedia(key) => {
                media.release(key.usage());
                format!("release_media {}", key.usage())
            }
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

/// What is down, as long as there were places for it.
struct Down {
    keys: Vec<u16>,
    places: usize,
}

impl Down {
    /// What Momentum is asked to press. It gives a key that is down already a second place, and we do not, so there it is
    /// asked to press nothing, which is 0.
    fn press(&mut self, key: u16) -> u16 {
        if self.keys.contains(&key) {
            return 0;
        }
        if key != 0 && self.keys.len() < self.places {
            self.keys.push(key);
        }
        key
    }

    fn release(&mut self, key: u16) {
        self.keys.retain(|down| *down != key);
    }
}

impl Subject for Reports {
    type Input = (Link, Vec<Do>);
    type Answer = Vec<String>;
    const NAME: &'static str = "reports";
    /// There is one, and Momentum is asked around it: see [`Down`].
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[];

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
        let (mut keys, mut media) = (Down { keys: Vec::new(), places: 6 }, Down { keys: Vec::new(), places: 2 });
        let words: Vec<String> = steps.iter().map(|step| step.words(&mut keys, &mut media)).collect();
        let seen: Seen = oracle.ask(&format!("badusb press {link} {}", words.join(" ")))?;
        Ok(seen.reports.into_iter().map(|(_, report)| report).collect())
    }
}
