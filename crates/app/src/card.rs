// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;

/// What a person and a program are told of an [`Error`] of the card, so that each job says the same.
pub const fn problem(error: Error) -> ProblemCode {
    match error {
        Error::Gone => ProblemCode::NoCard,
        Error::Damaged | Error::Unknown => ProblemCode::CardNotRead,
        Error::Corrupt => ProblemCode::Damaged,
        Error::Full => ProblemCode::Full,
        Error::FolderFull => ProblemCode::FolderFull,
        Error::NoLog => ProblemCode::CardBlocked,
        Error::NotFound | Error::NotAFolder => ProblemCode::NotFound,
        Error::Exists => ProblemCode::Exists,
        Error::Protected => ProblemCode::Protected,
        Error::BadName | Error::IsAFolder | Error::NotEmpty | Error::Inside | Error::TooLarge => ProblemCode::Invalid,
        Error::Changed => ProblemCode::Changed,
    }
}
