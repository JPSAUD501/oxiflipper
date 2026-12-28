// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::pb::CommandStatus;
use oxiflipper_storage::Error;

/// Why something could not be done with a file, as programs know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NotReady,
    /// Somebody else has the card, or the file, such as the computer that a disk image is lent to.
    InUse,
    Exists,
    NotFound,
    /// It is only for reading, or a folder that is not empty.
    Denied,
    NotEmpty,
    BadName,
    /// The card has no room.
    Full,
    Internal,
    Unsupported,
}

impl Failure {
    /// Scripts read these. They do not know what a full card is, and take it for an unknown error.
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotReady => "filesystem not ready",
            Self::InUse => "file is already open",
            Self::Exists => "file/dir already exist",
            Self::NotFound => "file/dir not exist",
            Self::Denied | Self::NotEmpty => "access denied",
            Self::BadName => "invalid name/path",
            Self::Full => "the card is full",
            Self::Internal => "internal error",
            Self::Unsupported => "function not implemented",
        }
    }

    pub const fn status(self) -> CommandStatus {
        match self {
            Self::NotReady => CommandStatus::ErrorStorageNotReady,
            Self::InUse => CommandStatus::ErrorStorageAlreadyOpen,
            Self::Exists => CommandStatus::ErrorStorageExist,
            Self::NotFound => CommandStatus::ErrorStorageNotExist,
            Self::Denied => CommandStatus::ErrorStorageDenied,
            Self::NotEmpty => CommandStatus::ErrorStorageDirNotEmpty,
            Self::BadName => CommandStatus::ErrorStorageInvalidName,
            // Upstream finds out that a write was short, and has no other word for it.
            Self::Full | Self::Internal => CommandStatus::ErrorStorageInternal,
            Self::Unsupported => CommandStatus::ErrorStorageNotImplemented,
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Gone | Error::Unknown | Error::Unfinished => Self::NotReady,
            Error::InUse => Self::InUse,
            Error::Exists => Self::Exists,
            // Where a file is wanted, upstream does not see a folder, and the other way round.
            Error::NotFound | Error::NotAFolder | Error::IsAFolder => Self::NotFound,
            Error::Protected | Error::Locked | Error::FolderFull => Self::Denied,
            Error::NotEmpty => Self::NotEmpty,
            Error::BadName | Error::Inside => Self::BadName,
            Error::Full => Self::Full,
            Error::Damaged | Error::Corrupt | Error::NoLog | Error::TooLarge | Error::Changed => Self::Internal,
        }
    }
}
