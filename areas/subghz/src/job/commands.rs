// SPDX-License-Identifier: GPL-3.0-only

//! What a command of a terminal asks for. None of it has a screen, and nothing that is heard is kept. The commands are in
//! parts as the screens are, so each of these has only the works of its own.

use oxiflipper_app::Tell;
use oxiflipper_ports::codes::{Cipher, Codes};
use oxiflipper_ports::{Clock, Files, Permit, Radio, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;

use super::{Bench, Done, Trouble, air, card, follow, path_of, secrets};
use crate::{Found, Stream, What, Work};

/// A work of a command, and what the device lends for it.
///
/// It is one value, and aligned as the futures that it goes into are. With anything else beside it, or with less, the
/// compiler puts each of those together on the stack first.
#[repr(align(8))]
pub struct CommandJob<'j, P> {
    pub work: &'j Work,
    pub files: Files<'j>,
    pub clock: &'j dyn Clock,
    /// None for a command that needs none.
    pub radio: Option<&'j mut dyn Radio>,
    /// As in [`Tools`](super::Tools), and so are the others.
    pub cipher: &'j mut dyn Cipher,
    pub codes: &'j mut dyn Codes,
    pub random: &'j dyn Random,
    pub permit: Option<&'j P>,
    pub stop: &'j Stop,
    pub tell: &'j Tell<'j, Found>,
}

/// To listen, and to look into a recording.
pub async fn listens_for_command<P: Permit>(job: CommandJob<'_, P>) -> Result<(), ProblemCode> {
    let CommandJob { work, files, clock, radio, cipher, codes, stop, tell, .. } = job;
    let bench = &mut Bench { files, clock, cipher, codes, tell };
    let done = match (work, radio) {
        (Work::Watch(_), Some(radio)) => stop.race(|| looks_outside(radio, tell)).await,
        (Work::LookForMakers, _) => stop.race(|| look_for_makers(bench)).await,
        (Work::Follow { from: Stream::Air(setting), gives }, Some(radio)) => {
            stop.race(|| follow::air(setting, *gives, bench, radio)).await
        }
        (Work::Follow { from: Stream::File(path), gives }, _) => {
            stop.race(|| follow::file(path.as_str(), *gives, bench)).await
        }
        _ => return Err(ProblemCode::Unsupported),
    };
    say(done, tell).await
}

/// To send what is in no file.
pub async fn sends_for_command<P: Permit>(job: CommandJob<'_, P>) -> Result<(), ProblemCode> {
    let CommandJob { work, files, clock, radio, cipher, codes, permit, stop, tell, .. } = job;
    let bench = &mut Bench { files, clock, cipher, codes, tell };
    let done = match (work, radio) {
        (Work::Watch(_), Some(radio)) => stop.race(|| looks_outside(radio, tell)).await,
        (Work::Send(how), Some(radio)) => Ok(air::send_told(how, bench, radio, permit, stop).await),
        _ => return Err(ProblemCode::Unsupported),
    };
    say(done, tell).await
}

/// To send what is in a file. That of a sensor or of a pager is one that nobody can send, and so it is an unknown one here.
pub async fn sends_files_for_command<P: Permit>(job: CommandJob<'_, P>) -> Result<(), ProblemCode> {
    let CommandJob { work, files, clock, radio, cipher, codes, permit, stop, tell, .. } = job;
    let bench = &mut Bench { files, clock, cipher, codes, tell };
    let done = match (work, radio) {
        (Work::Watch(_), Some(radio)) => stop.race(|| looks_outside(radio, tell)).await,
        (Work::LookForMakers, _) => stop.race(|| look_for_makers(bench)).await,
        (Work::Open { what: what @ What::File(_) }, _) => {
            stop.race(|| card::open_file(path_of(what).unwrap_or_default(), bench)).await
        }
        (Work::Send(how), Some(radio)) => Ok(air::send_file(how, &|| None, bench, radio, permit, stop).await),
        _ => return Err(ProblemCode::Unsupported),
    };
    say(done, tell).await
}

/// To make a file with the keys of makers, or with a table.
pub async fn encrypts_for_command<P: Permit>(job: CommandJob<'_, P>) -> Result<(), ProblemCode> {
    let CommandJob { work, files, clock, cipher, codes, random, stop, tell, .. } = job;
    let Work::Encrypt { path, from, start, is_numbered } = work else { return Err(ProblemCode::Unsupported) };
    let (mut to, from) = (path.clone(), from.as_str());
    let bench = &mut Bench { files, clock, cipher, codes, tell };
    let made = stop.race(|| secrets::encrypt(from, &mut to, *start, *is_numbered, bench, random)).await;
    say(card::finish(made).await, tell).await
}

/// To talk, which is no work of the area. It only asks for the radio outside.
pub async fn looks_for_command<P: Permit>(job: CommandJob<'_, P>) -> Result<(), ProblemCode> {
    let CommandJob { work, radio, stop, tell, .. } = job;
    match (work, radio) {
        (Work::Watch(_), Some(radio)) => say(stop.race(|| looks_outside(radio, tell)).await, tell).await,
        _ => Err(ProblemCode::Unsupported),
    }
}

/// Whether there is a radio outside. A command looks once, before it begins.
async fn looks_outside(radio: &mut dyn Radio, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    tell.fact(Found::HasModule(radio.has_module())).await;
    Ok(())
}

async fn look_for_makers(bench: &mut Bench<'_>) -> Result<(), Trouble> {
    let makers = secrets::makers(bench).await;
    bench.tell.fact(Found::Makers(makers)).await;
    Ok(())
}

async fn say(done: Done, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    match done {
        Ok(Err(trouble)) => Err(trouble.tell(tell).await),
        // Stopped, or done.
        _ => Ok(()),
    }
}
