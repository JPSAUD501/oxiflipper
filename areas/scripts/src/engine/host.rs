// SPDX-License-Identifier: GPL-3.0-only

//! What every script finds on the device, without asking for it. What these do is in [`life`](super::life).

use oxiflipper_script::{ClassId, Classes};

use super::things::things;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Print,
    /// The same with a mark before each line.
    Warn,
    /// Only a computer reads it.
    Log,
    Delay,
    Load,
    Require,
    Fits(Fits),
    /// The next line that the person types, and what came of it: see [`CONSOLE`].
    NextLine,
    SaidLine,
    WrongLine,
}

/// Whether a script fits here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fits {
    /// Stops the script when it does not.
    CheckVersion,
    IsVersion,
    HowVersion,
    /// The same as the first.
    CheckFeatures,
    HasFeatures,
}

things! {
    Call, Classes::FIRST;
    /// What is there without a module.
    #[expect(dead_code, reason = "a script has the first class without anybody giving it")]
    Global {
        "print": Call::Print,
        "delay": Call::Delay,
        "load": Call::Load,
        "require": Call::Require,
        "checkSdkCompatibility": Call::Fits(Fits::CheckVersion),
        "isSdkCompatible": Call::Fits(Fits::IsVersion),
        "sdkCompatibilityStatus": Call::Fits(Fits::HowVersion),
        "checkSdkFeatures": Call::Fits(Fits::CheckFeatures),
        "doesSdkSupport": Call::Fits(Fits::HasFeatures),
    }
    Console {
        "log": Call::Log,
        "info": Call::Log,
        "debug": Call::Log,
        "warn": Call::Warn,
        "error": Call::Warn,
    }
    /// Something that can happen, which a script subscribes to. Any module can give one.
    Source true {}
    /// Who types the lines of "Try code".
    Prompt { "next": Call::NextLine, "said": Call::SaidLine, "wrong": Call::WrongLine, }
}

/// The function of a class that the engine says was called, if it is none of a module.
pub fn call(class: ClassId, item: u8) -> Option<Call> {
    find(Classes::FIRST.places_to(class)?, item)
}

/// What runs the lines that a person types, one after the other. Each of them is a file of its own, whose value is what
/// `next` gives. What goes wrong in one is caught here, so the names of the ones before stay.
pub const CONSOLE: &str = "\
(function (lines) {
    for (;;) {
        try {
            lines.said(lines.next());
        } catch (error) {
            lines.wrong(error);
        }
    }
});";
