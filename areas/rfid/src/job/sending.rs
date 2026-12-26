// SPDX-License-Identifier: GPL-3.0-only

//! What makes the device a card for a reader: a card in hand is used in the place of the real one, and a recording is
//! played again and again. Being a card never writes a blank, so it rests at once when it is stopped.

use oxiflipper_app::Tell;
use oxiflipper_files::Fault;
use oxiflipper_ports::{Clock, Coil, Files, Loading, Path, Permit, Stop};
use oxiflipper_rfid::{RawError, RawReader};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Error;

use super::{Trouble, place, read_card};
use crate::{Found, What};

/// How many pulses are loaded at a time.
const ROOM: usize = 64;
/// What the coil may hold ahead, so this much of the end does not go out when it is stopped.
const TAIL: u64 = 250;

/// The device is a card, until `seconds` pass or it is stopped. 0 seconds is until it is stopped. It says whether a
/// reader's field is felt, so the screen can show it and a program can count how often one came near.
pub async fn use_card<P: Permit>(
    what: &What,
    seconds: u64,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&P>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let card = match what {
        What::Card(card) => *card,
        What::File(path) => {
            let (card, password) = read_card(files, place(path.as_str())?).await?;
            tell.fact(Found::Card { card, password }).await;
            card
        }
    };
    let mut loading = Loading::new(coil, permit);
    let run = async {
        let mut pulses = card.encoder();
        let mut known = false;
        loop {
            tell.fact(Found::Reader(known)).await;
            match loading.load_until_reader(&mut pulses, known).await {
                Ok(Some(now)) => known = now,
                // A card's pulses have no end, so this comes only if one ever did.
                Ok(None) => return Ok(()),
                Err(_) => return Err(Trouble::Late),
            }
        }
    };
    match seconds {
        0 => run.await,
        seconds => clock.within(seconds * 1000, || run).await.unwrap_or(Ok(())),
    }
}

/// Plays a recording again and again, until `seconds` pass or it is stopped. 0 seconds is until it is stopped. It says
/// once if the SD card is too slow, and counts how often that was, and how long it played.
#[allow(clippy::too_many_arguments, reason = "a send touches the coil, the clock, the files, the stop and the answer")]
pub async fn send<P: Permit>(
    path: &str,
    seconds: u64,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&P>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let path = place(path)?;
    // The file is checked before anything is sent.
    validate(path, files).await?;
    let start = clock.now();
    let until = (seconds != 0).then(|| start.saturating_add(seconds * 1000));
    let mut loading = Loading::new(coil, permit);
    let mut told = false;
    let mut holes = 0;
    // A send goes out whole and then stops, so a stop is felt between passes, not in the middle of one.
    while stop.is_wanted() && until.is_none_or(|end| clock.now() < end) {
        play(path, &mut loading, files, &mut told, &mut holes, stop, until, clock, tell).await?;
    }
    let elapsed = clock.now().saturating_sub(start);
    let played = match until {
        Some(_) => elapsed.min(seconds * 1000),
        None => elapsed,
    };
    tell.fact(Found::Played { ms: played.saturating_sub(TAIL) as u32, holes }).await;
    Ok(())
}

/// Reads the first bytes of the file to make sure it is a recording.
async fn validate(path: Path<'_>, files: &mut Files<'_>) -> Result<(), Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 20];
    let read = files.read(&mut file, 0, &mut bytes).await?;
    for byte in bytes.get(..read).unwrap_or_default() {
        raw.feed(*byte).map_err(trouble_of)?;
    }
    raw.header().map(drop).ok_or(Trouble::Card(Error::Corrupt))
}

/// A `.raw` of another kind or version says so plainly, so the person is not told the SD card is at fault for a file
/// that is simply not a 125 kHz recording. What is truly truncated or malformed stays a card error.
fn trouble_of(error: RawError) -> Trouble {
    match error {
        RawError::OtherKind => Trouble::File(oxiflipper_files::Error { line: 0, fault: Fault::OtherKind }),
        RawError::OtherVersion(version) => {
            Trouble::File(oxiflipper_files::Error { line: 0, fault: Fault::OtherVersion(version) })
        }
        RawError::TooLong | RawError::Cut | RawError::OutOfRange => Trouble::Card(Error::Corrupt),
    }
}

/// Loads the whole recording once, reading it from the SD card as it goes, and stops between flushes when the time is up.
#[allow(clippy::too_many_arguments, reason = "a pass touches the coil, the clock, the files, the stop and the answer")]
async fn play(
    path: Path<'_>,
    loading: &mut Loading<'_>,
    files: &mut Files<'_>,
    told: &mut bool,
    holes: &mut u32,
    stop: &Stop,
    until: Option<u64>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 256];
    let mut pulses = [Pulse::low(0); ROOM];
    let mut count = 0;
    let mut at = 0;
    loop {
        if !stop.is_wanted() || until.is_some_and(|end| clock.now() >= end) {
            return Ok(());
        }
        let read = files.read(&mut file, at, &mut bytes).await?;
        if read == 0 {
            break;
        }
        at += read as u64;
        for byte in bytes.get(..read).unwrap_or_default() {
            // A recording that makes no sense just stops; there is nothing more to play.
            let Ok(wave) = raw.feed(*byte) else { return Ok(()) };
            let Some(wave) = wave else { continue };
            for pulse in wave.pulses() {
                pulses[count] = pulse;
                count += 1;
                if count == pulses.len() {
                    flush(loading, &pulses, told, holes, tell).await?;
                    count = 0;
                }
            }
        }
    }
    flush(loading, pulses.get(..count).unwrap_or_default(), told, holes, tell).await
}

/// Loads the pulses, and counts each time the card ran dry because the reader's field needed them sooner. It says so
/// once, for the screen.
async fn flush(
    loading: &mut Loading<'_>,
    pulses: &[Pulse],
    told: &mut bool,
    holes: &mut u32,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    if loading.load(&mut pulses.iter().copied()).await.is_err() {
        *holes += 1;
        if !core::mem::replace(told, true) {
            tell.fact(Found::Skips).await;
        }
    }
    Ok(())
}
