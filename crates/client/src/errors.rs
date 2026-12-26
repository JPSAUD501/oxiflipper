// SPDX-License-Identifier: GPL-3.0-only

use std::{fmt, io, path::PathBuf};

use crate::{
    Address, Found, Refused,
    oxi::{
        self,
        problem::{About, Code, Retry},
    },
    pb::CommandStatus,
    words,
};

/// Why something was not done.
#[derive(Debug)]
pub enum Error {
    /// The device said so.
    Problem(Problem),
    /// What was asked does not follow the schema of the operation, or there is no such operation.
    Refused(Refused),
    /// No Flipper is connected.
    NoDevice,
    /// There are several, and nobody said which.
    Several(Vec<Found>),
    /// It is not an address of a device.
    NoAddress(String),
    /// Nothing answers there.
    NotThere { address: Address, why: String },
    /// Another program has the port, and did not give it back in time. Only one can have it.
    PortTaken(Address),
    /// The device is there, and takes no program now.
    ShutOut(Address),
    /// It was there, and its port went away while it was opened.
    CableOut(Address),
    /// There is no code for this way yet.
    NoBluetooth,
    /// It works, and it is not Oxiflipper, so it has only what every Flipper has.
    OtherFirmware(String),
    /// The connection ended before the answer, and it did not come back in time.
    LinkLost {
        /// It was asked for something that changes something, and nobody knows whether it was done.
        may_be_done: bool,
    },
    /// The device started again, and forgot its jobs.
    Restarted,
    /// What it says makes no sense.
    NotUnderstood(&'static str),
    /// Something with a file of this computer.
    Here { path: PathBuf, why: io::Error },
    /// Others on this computer can read the secret of a pairing.
    Exposed(PathBuf),
}

/// What a device says when it does not do something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: Code,
    pub retry: Retry,
    /// The job that is in the way, or 0.
    pub job: u32,
    /// For how much longer the device refuses, or 0.
    pub again_after_ms: u32,
    /// What the device says more than the code.
    pub about: About,
    /// The value, the name or the program that `about` is about.
    pub subject: String,
    /// More than the code says, of an old message.
    pub detail: Option<&'static str>,
}

impl Problem {
    /// Only the code, and nothing more about it.
    pub const fn new(code: Code, retry: Retry) -> Self {
        Self { code, retry, job: 0, again_after_ms: 0, about: About::Nothing, subject: String::new(), detail: None }
    }

    pub(crate) fn invalid(detail: &'static str) -> Self {
        Self { detail: Some(detail), ..Self::new(Code::Invalid, Retry::Never) }
    }

    /// What an old message was answered with.
    pub(crate) fn of_old(status: CommandStatus) -> Self {
        use CommandStatus as Old;
        let (code, retry) = match status {
            Old::ErrorNotImplemented | Old::ErrorStorageNotImplemented => (Code::Unsupported, Retry::Never),
            Old::ErrorBusy | Old::ErrorStorageAlreadyOpen | Old::ErrorAppSystemLocked => (Code::Busy, Retry::Later),
            Old::ErrorStorageNotReady => (Code::NoCard, Retry::AfterChange),
            Old::ErrorStorageExist => (Code::Exists, Retry::AfterChange),
            Old::ErrorStorageNotExist => (Code::NotFound, Retry::AfterChange),
            Old::ErrorStorageInvalidName => {
                return Self::invalid(
                    "A Flipper cannot use this name. Take plain letters: ASCII. A folder cannot go into itself either.",
                );
            }
            Old::ErrorStorageDirNotEmpty => {
                return Self::invalid("The folder is not empty. Ask for `with_contents` to delete all that is in it.");
            }
            Old::ErrorStorageInvalidParameter => {
                return Self::invalid(
                    "This cannot be done with that path. It may be a folder where a file is needed, or a file where a \
                     folder is.",
                );
            }
            Old::ErrorInvalidParameters | Old::ErrorDecode => (Code::Invalid, Retry::Never),
            _ => (Code::Failed, Retry::Later),
        };
        Self::new(code, retry)
    }
}

impl From<oxi::Problem> for Problem {
    fn from(problem: oxi::Problem) -> Self {
        // A newer device can have a reason that this does not know.
        let code = Code::try_from(problem.code).unwrap_or(Code::Failed);
        let retry = Retry::try_from(problem.retry).unwrap_or(Retry::Never);
        Self {
            job: problem.job,
            again_after_ms: problem.again_after_ms,
            about: About::try_from(problem.about).unwrap_or(About::Nothing),
            subject: problem.subject,
            ..Self::new(code, retry)
        }
    }
}

impl Error {
    /// The same in every version, for a program that decides by it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Problem(problem) => problem.code.as_str_name(),
            Self::Refused(_) | Self::NoAddress(_) => "INVALID",
            Self::NoDevice | Self::NotThere { .. } => "NO_DEVICE",
            Self::Several(_) => "SEVERAL_DEVICES",
            Self::PortTaken(_) => "PORT_TAKEN",
            Self::ShutOut(_) => "SHUT_OUT",
            Self::NoBluetooth => "NO_BLUETOOTH",
            Self::OtherFirmware(_) => "OTHER_FIRMWARE",
            Self::LinkLost { .. } | Self::CableOut(_) => "LINK_LOST",
            Self::Restarted => "RESTARTED",
            Self::NotUnderstood(_) => "NOT_UNDERSTOOD",
            Self::Here { .. } | Self::Exposed(_) => "THIS_COMPUTER",
        }
    }

    pub fn retry(&self) -> Retry {
        match self {
            Self::Problem(problem) => problem.retry,
            Self::Refused(_) | Self::NoAddress(_) | Self::NoBluetooth | Self::OtherFirmware(_) => Retry::Never,
            Self::LinkLost { may_be_done: false } | Self::PortTaken(_) => Retry::Later,
            _ => Retry::AfterChange,
        }
    }

    /// The job that is in the way, or 0.
    pub fn job(&self) -> u32 {
        match self {
            Self::Problem(problem) => problem.job,
            _ => 0,
        }
    }

    /// For how much longer the device refuses, or 0.
    pub fn again_after_ms(&self) -> u32 {
        match self {
            Self::Problem(problem) => problem.again_after_ms,
            _ => 0,
        }
    }

    /// What the device says more than the code, and the value, the name or the program that this is about.
    pub fn about(&self) -> (About, &str) {
        match self {
            Self::Problem(problem) => (problem.about, &problem.subject),
            _ => (About::Nothing, ""),
        }
    }

    pub(crate) const fn is_lost(&self) -> bool {
        matches!(self, Self::LinkLost { .. })
    }

    pub(crate) fn is(&self, code: Code) -> bool {
        matches!(self, Self::Problem(problem) if problem.code == code)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Problem(problem) => {
                let said = words::said(
                    problem.code.as_str_name(),
                    problem.again_after_ms,
                    problem.about.as_str_name(),
                    &problem.subject,
                );
                to.write_str(problem.detail.or(said.as_deref()).unwrap_or("It did not work."))
            }
            Self::Refused(why) => write!(to, "What was asked makes no sense: {why}."),
            Self::NoDevice => to.write_str("No Flipper is connected. Plug it in with a cable that carries data."),
            Self::Several(found) => {
                to.write_str("There are several devices. Say which one with --device:")?;
                found.iter().try_for_each(|found| write!(to, "\n  {}  {}", found.address, found.name))
            }
            Self::NoAddress(text) => {
                write!(to, "\"{text}\" is not a device. It is like usb:/dev/ttyACM0, or sim:4242 for a simulated one.")
            }
            Self::NotThere { address, why } => write!(to, "Nothing answers at {address}: {why}."),
            Self::PortTaken(address) => write!(
                to,
                "Another program has {address}, and only one can. Another oxi gives it back when its command or its job \
                 ends. qFlipper and lab.flipper.net keep it until someone closes them."
            ),
            Self::ShutOut(address) => write!(
                to,
                "The device at {address} takes no program now. It is locked, or it has no place for one more."
            ),
            Self::CableOut(address) => write!(
                to,
                "The Flipper at {address} went away while oxi opened it, so nothing was done. The cable came out, or it \
                 started again. Plug it in and ask again."
            ),
            Self::NoBluetooth => to.write_str("oxi cannot use Bluetooth yet. Use the cable."),
            Self::OtherFirmware(firmware) => write!(
                to,
                "This Flipper runs {firmware}, and not Oxiflipper. Only its files and what it says of itself are in reach."
            ),
            Self::LinkLost { may_be_done: false } => to.write_str("The connection to the Flipper was lost."),
            Self::LinkLost { may_be_done: true } => to.write_str(
                "The connection to the Flipper was lost before it answered, so this may have been done or not. Look at \
                 the history, or at the file, before asking again.",
            ),
            Self::Restarted => to.write_str("The Flipper started again, and forgot what it was doing."),
            Self::NotUnderstood(what) => write!(to, "The device says something that oxi does not understand: {what}."),
            Self::Here { path, why } => write!(to, "{}: {why}.", path.display()),
            Self::Exposed(path) => write!(
                to,
                "Others on this computer can read {}, and whoever has it can use the Flipper. Take the pairing back on the \
                 device, delete that file and pair again.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<Refused> for Error {
    fn from(why: Refused) -> Self {
        Self::Refused(why)
    }
}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}
