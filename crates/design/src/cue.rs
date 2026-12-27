// SPDX-License-Identifier: GPL-3.0-only

//! What the device says beside the [signals](crate::Signal): what a key did, what came in or went out, and how it starts
//! and turns off. Up is for what comes, goes on or went well, and down for what goes, ends or did not.

use crate::{
    signal::{Color, Light, Pattern, Rhythm, SHORT, TICK},
    tone::{HOME, LOW, Tone},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    /// Another screen opened, or the one before came back.
    Open,
    Back,
    /// Another row or value.
    Choice,
    SwitchedOn,
    SwitchedOff,
    /// The list went around.
    End,
    /// A letter or a digit.
    Typed,
    /// A key was held for long enough, so the finger may go.
    Held,
    /// How loud it is now.
    Loud,
    /// What the person gave is not right: a passcode. They try again, so it is less than a failure.
    Wrong,
    /// It went out, and all of it.
    Sent,
    /// It was read, and it can be used.
    Read,
    CardIn,
    CardOut,
    CableIn,
    Charging,
    /// Somebody new may do things here.
    Paired,
    LevelUp,
    /// The dolphin leaps with the first note, and the second is there as it falls into the water.
    Start,
    /// The picture closes. The push comes when it is off.
    TurnsOff,
}

/// The other notes of the family. With [`LOW`] and [`HOME`] they are the chord of E, whose notes sound well in any order.
const DEEP: u16 = 659;
const THIRD: u16 = 831;
const HIGH: u16 = 1661;
const TOP: u16 = 1976;

/// When the dolphin of the start is back in the water, in milliseconds. It goes with [`START`](crate::system::START).
const LANDS: u16 = 960;

impl Cue {
    pub const ALL: [Self; 20] = [
        Self::Open,
        Self::Back,
        Self::Choice,
        Self::SwitchedOn,
        Self::SwitchedOff,
        Self::End,
        Self::Typed,
        Self::Held,
        Self::Loud,
        Self::Wrong,
        Self::Sent,
        Self::Read,
        Self::CardIn,
        Self::CardOut,
        Self::CableIn,
        Self::Charging,
        Self::Paired,
        Self::LevelUp,
        Self::Start,
        Self::TurnsOff,
    ];

    /// Whether a key does it, so that it comes hundreds of times in a day. The person chooses if they want those.
    pub const fn is_of_key(self) -> bool {
        matches!(
            self,
            Self::Open
                | Self::Back
                | Self::Choice
                | Self::SwitchedOn
                | Self::SwitchedOff
                | Self::End
                | Self::Typed
                | Self::Held
        )
    }

    pub const fn pattern(self) -> Pattern {
        const NONE: Light = Light::Once(&[]);
        const BRIEF: Light = Light::Once(&[400]);
        const GOOD: Light = Light::Once(&[600]);
        let (color, light, vibration): (_, _, Rhythm) = match self {
            Self::Open
            | Self::Back
            | Self::Choice
            | Self::SwitchedOn
            | Self::SwitchedOff
            | Self::Typed
            | Self::Loud
            | Self::TurnsOff => (Color::White, NONE, &[]),
            Self::End | Self::Held | Self::CardOut | Self::CableIn | Self::Charging => (Color::White, NONE, &[TICK]),
            Self::Wrong => (Color::Red, BRIEF, &[TICK, 60, TICK]),
            Self::CardIn => (Color::Green, BRIEF, &[SHORT]),
            Self::Sent | Self::Read => (Color::Green, GOOD, &[SHORT]),
            Self::Paired => (Color::Green, GOOD, &[SHORT, 80, SHORT]),
            Self::LevelUp => (Color::White, Light::Once(&[200, 200, 700]), &[SHORT, 80, SHORT, 80, SHORT]),
            Self::Start => (Color::White, Light::Once(&[1400]), &[]),
        };
        Pattern { color, light, vibration, tones: self.tones(), insists: false }
    }

    const fn tones(self) -> &'static [Tone] {
        /// What a key does is less loud than what the device has to say.
        const SOFT: u8 = 45;
        const fn soft(hertz: u16, time: u16) -> Tone {
            Tone::new(hertz, time).loud(SOFT)
        }
        const fn note(hertz: u16, time: u16) -> Tone {
            Tone::new(hertz, time)
        }
        match self {
            Self::Open => const { &[soft(LOW, 12), soft(HOME, 24).fades(30)] },
            Self::Back => const { &[soft(HOME, 12), soft(LOW, 24).fades(30)] },
            Self::Choice => const { &[soft(HOME, 8)] },
            Self::SwitchedOn => const { &[soft(LOW, 16), soft(HIGH, 32).fades(30)] },
            Self::SwitchedOff => const { &[soft(HIGH, 16), soft(LOW, 32).fades(30)] },
            Self::End => const { &[soft(DEEP, 24).fades(30)] },
            Self::Typed => const { &[soft(HIGH, 8)] },
            Self::Held => const { &[soft(LOW, 40).slides(HOME)] },
            Self::Loud => const { &[note(HOME, 80).fades(60)] },
            Self::Wrong => const { &[note(THIRD, 60), Tone::rest(20), note(DEEP, 110).fades(20)] },
            Self::Sent => const { &[note(LOW, 120).slides(TOP), note(TOP, 100).fades(0)] },
            Self::Read => const { &[note(LOW, 50), note(HOME, 50), note(HIGH, 150).fades(20)] },
            Self::CardIn => const { &[note(DEEP, 60).slides(HOME), note(HOME, 90).fades(20)] },
            Self::CardOut => const { &[note(HOME, 90).slides(DEEP).fades(40)] },
            Self::CableIn => const { &[note(LOW, 40), note(TOP, 110).fades(20)] },
            Self::Charging => const { &[note(DEEP, 60), note(LOW, 60), note(HOME, 150).fades(20)] },
            Self::Paired => const { &[note(HOME, 60), note(HIGH, 60), note(HOME, 60), note(TOP, 160).fades(20)] },
            Self::LevelUp => const { &[note(LOW, 80), note(HOME, 80), note(HIGH, 80), note(TOP, 300).fades(10)] },
            Self::Start => {
                const { &[note(LOW, 90).loud(80).fades(60), Tone::rest(LANDS - 90), note(HOME, 320).loud(80).fades(10)] }
            }
            Self::TurnsOff => const { &[note(HOME, 90), note(LOW, 90), note(DEEP, 220).loud(90).fades(10)] },
        }
    }
}
