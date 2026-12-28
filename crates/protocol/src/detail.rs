// SPDX-License-Identifier: GPL-3.0-only

use crate::oxi::{Problem, ProblemAbout, ProblemCode, ProblemRetry};

/// The longest subject of a problem, as `oxi.proto` has it.
const MOST: usize = 64;

/// More about why something was not done than its code says, so that a program does better the next time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Detail<'a> {
    /// This value of the request makes no sense: the name of its field in the definitions, such as "frequency_hz".
    WrongValue(&'a str),
    /// Something has the name, and nothing in the same folder has this one.
    FreeName(&'a str),
    /// Who has what this needs, as the person knows it.
    HeldBy(&'a str),
    /// The person turned the sound off in the settings of the device.
    SoundOff,
    VibrationOff,
}

/// A [`Detail`] that stays after whoever said it is gone, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeptDetail {
    about: ProblemAbout,
    subject: [u8; MOST],
    length: usize,
}

impl Default for KeptDetail {
    fn default() -> Self {
        Self::NONE
    }
}

impl KeptDetail {
    pub const NONE: Self = Self { about: ProblemAbout::Nothing, subject: [0; MOST], length: 0 };

    pub fn new(detail: Detail<'_>) -> Self {
        let (about, text) = detail.parts();
        if text.len() > MOST && about == ProblemAbout::FreeName {
            // Half a name can be the name of something else.
            return Self::NONE;
        }
        let mut length = text.len().min(MOST);
        while !text.is_char_boundary(length) {
            length -= 1;
        }
        let mut subject = [0; MOST];
        subject[..length].copy_from_slice(&text.as_bytes()[..length]);
        Self { about, subject, length }
    }

    pub fn get(&self) -> Option<Detail<'_>> {
        // It was cut out of a text, between two letters.
        let subject = core::str::from_utf8(&self.subject[..self.length]).unwrap_or_default();
        Some(match self.about {
            ProblemAbout::Nothing => return None,
            ProblemAbout::WrongValue => Detail::WrongValue(subject),
            ProblemAbout::FreeName => Detail::FreeName(subject),
            ProblemAbout::HeldBy => Detail::HeldBy(subject),
            ProblemAbout::SoundOff => Detail::SoundOff,
            ProblemAbout::VibrationOff => Detail::VibrationOff,
        })
    }
}

impl<'a> Detail<'a> {
    const fn parts(self) -> (ProblemAbout, &'a str) {
        match self {
            Self::WrongValue(name) => (ProblemAbout::WrongValue, name),
            Self::FreeName(name) => (ProblemAbout::FreeName, name),
            Self::HeldBy(who) => (ProblemAbout::HeldBy, who),
            Self::SoundOff => (ProblemAbout::SoundOff, ""),
            Self::VibrationOff => (ProblemAbout::VibrationOff, ""),
        }
    }
}

impl<'a> Problem<'a> {
    pub const fn new(code: ProblemCode, retry: ProblemRetry) -> Self {
        let about = ProblemAbout::Nothing;
        Self { code, retry, job: 0, again_after_ms: 0, missing_kb: 0, about, subject: "" }
    }

    /// The same, with what more there is to say of it.
    #[must_use]
    pub fn with(self, detail: Option<Detail<'a>>) -> Self {
        let Some(detail) = detail else { return self };
        // The work may have failed for another reason since.
        let fits = match detail {
            Detail::FreeName(_) => self.code == ProblemCode::Exists,
            Detail::HeldBy(_) => self.code == ProblemCode::Busy,
            Detail::WrongValue(_) | Detail::SoundOff | Detail::VibrationOff => true,
        };
        if !fits {
            return self;
        }
        let (about, subject) = detail.parts();
        // Trying again changes no setting.
        let is_off = matches!(detail, Detail::SoundOff | Detail::VibrationOff);
        let retry = if is_off { ProblemRetry::AfterChange } else { self.retry };
        Self { about, subject, retry, ..self }
    }
}
