// SPDX-License-Identifier: GPL-3.0-only

//! What a program reads when it asks what went wrong. The numbers and the words are upstream's (**Read**), because the
//! phone app may go by the number and show the text. Only of a remote upstream says the path too, which the program has.

use oxiflipper_protocol::{app::GetErrorResponse, oxi::ProblemCode};

use crate::names::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    code: u32,
    text: &'static str,
}

impl Fault {
    /// Also for what a program did in the wrong order, as upstream has it.
    pub const NONE: Self = Self { code: 0, text: "" };

    const REGION: Self = Self { code: 2, text: "Transmission on this frequency is restricted in your region" };

    const fn file(kind: Kind) -> Self {
        let text = match kind {
            Kind::Card => "Cannot load key file",
            Kind::Remote => "Failed to load the file",
            Kind::Signal => "Cannot parse file",
        };
        Self { code: 1, text }
    }

    const fn signal(kind: Kind) -> Self {
        let text = match kind {
            Kind::Remote => "Cannot load button data",
            Kind::Card | Kind::Signal => "Error in protocol parameters description",
        };
        Self { code: 3, text }
    }

    /// A file did not open.
    pub const fn loading(kind: Kind, code: ProblemCode) -> Self {
        if is_no_fault(code) { Self::NONE } else { Self::file(kind) }
    }

    /// A button did not send.
    pub const fn sending(kind: Kind, code: ProblemCode) -> Self {
        match code {
            _ if is_no_fault(code) => Self::NONE,
            ProblemCode::Region => Self::REGION,
            // The remote has no such button.
            ProblemCode::NotFound if matches!(kind, Kind::Remote) => Self::NONE,
            ProblemCode::NotFound | ProblemCode::NoCard | ProblemCode::CardUnreadable => Self::file(kind),
            _ => Self::signal(kind),
        }
    }

    pub const fn message(self) -> GetErrorResponse<'static> {
        GetErrorResponse { code: self.code, text: self.text }
    }
}

/// Nothing is wrong with the file: the device or the person did not let it happen now.
const fn is_no_fault(code: ProblemCode) -> bool {
    matches!(
        code,
        ProblemCode::Busy
            | ProblemCode::Locked
            | ProblemCode::Refused
            | ProblemCode::Stopped
            | ProblemCode::StoppedByPerson
            | ProblemCode::LinkLost
            | ProblemCode::TooManyOpen
    )
}
