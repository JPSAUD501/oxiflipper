// SPDX-License-Identifier: GPL-3.0-only

//! What makes the device a card for a reader: a card in hand is used in the place of the real one, and a recording is
//! played again and again. Being a card never writes a blank, so it rests at once when it is stopped.

use oxiflipper_app::Tell;
use oxiflipper_files::Fault;
use oxiflipper_ports::{Clock, Coil, Files, Loading, Path, Stop};
use oxiflipper_rfid::{RawError, RawReader};
use oxiflipper_signal::{Carrier, Pulse};
use oxiflipper_ui::Permit;

use super::{Trouble, place, read_card};
use crate::{Found, What};

/// How many pulses are loaded at a time.
const ROOM: usize = 64;

/// The device is a card, until `seconds` pass or it is stopped. 0 seconds is until it is stopped. It says whether a
/// reader's field is felt, so the screen can show it and a program can count how often one came near.
pub async fn use_card(
    what: &What,
    seconds: u64,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&Permit>,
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
            // A card's pulses have no end, so it never comes to one.
            let Some(now) = loading.load_until_reader(&mut pulses, known).await else { return };
            known = now;
        }
    };
    clock.within(millis(seconds), || run).await;
    Ok(())
}

/// How long to be a card. 0 seconds is until it is stopped.
fn millis(seconds: u64) -> u64 {
    if seconds == 0 { u64::MAX } else { seconds.saturating_mul(1000) }
}

/// Plays a recording again and again, until `seconds` pass or it is stopped. 0 seconds is until it is stopped. It says
/// once if the SD card is too slow, and counts how often that was, and how long it played.
#[allow(clippy::too_many_arguments, reason = "a send touches the coil, the clock, the files, the stop and the answer")]
pub async fn send(
    path: &str,
    seconds: u64,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let path = place(path)?;
    // The file is checked before anything is sent.
    tell.fact(Found::Opened(validate(path, files).await?)).await;
    let start = clock.now();
    let mut loading = Loading::new(coil, permit);
    let mut told = false;
    let mut holes = 0;
    // Without a reader nothing goes out and the coil takes no more, so the wait for it is what ends.
    let run = async {
        loop {
            if let Err(trouble) = play(path, &mut loading, files, &mut told, &mut holes, tell).await {
                break trouble;
            }
        }
    };
    if let Ok(Some(trouble)) = stop.while_wanted(|| clock.within(millis(seconds), || run)).await {
        return Err(trouble);
    }
    drop(loading);
    let played = clock.now().saturating_sub(start).min(millis(seconds));
    let played = played.saturating_sub(Loading::AHEAD.into());
    tell.fact(Found::Played { ms: u32::try_from(played).unwrap_or(u32::MAX), holes }).await;
    Ok(())
}

/// Reads the first bytes of the file to make sure it is a recording.
async fn validate(path: Path<'_>, files: &mut Files<'_>) -> Result<Carrier, Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 20];
    let read = files.read(&mut file, 0, &mut bytes).await?;
    for byte in bytes.get(..read).unwrap_or_default() {
        raw.feed(*byte).map_err(trouble_of)?;
    }
    raw.header().map(|header| header.field).ok_or(Trouble::Damaged)
}

/// A `.raw` of another kind or version says so, and one that is cut or makes no sense is damaged: the SD card is not at
/// fault for any of them.
pub(super) fn trouble_of(error: RawError) -> Trouble {
    match error {
        RawError::OtherKind => Trouble::File(oxiflipper_files::Error { line: 0, fault: Fault::OtherKind }),
        RawError::OtherVersion(version) => {
            Trouble::File(oxiflipper_files::Error { line: 0, fault: Fault::OtherVersion(version) })
        }
        RawError::TooLong | RawError::Cut | RawError::OutOfRange => Trouble::Damaged,
    }
}

/// Loads the whole recording once, reading it from the SD card as it goes. One with nothing to play in it is damaged.
async fn play(
    path: Path<'_>,
    loading: &mut Loading<'_>,
    files: &mut Files<'_>,
    told: &mut bool,
    holes: &mut u32,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 256];
    let mut pulses = [Pulse::low(0); ROOM];
    let mut count = 0;
    let mut is_empty = true;
    let mut at = 0;
    'file: loop {
        let read = files.read(&mut file, at, &mut bytes).await?;
        if read == 0 {
            break;
        }
        at += read as u64;
        for byte in bytes.get(..read).unwrap_or_default() {
            // A recording that makes no sense from here on is over here.
            let Ok(wave) = raw.feed(*byte) else { break 'file };
            let Some(wave) = wave else { continue };
            is_empty = false;
            for pulse in wave.pulses() {
                pulses[count] = pulse;
                count += 1;
                if count == pulses.len() {
                    flush(loading, &pulses, told, holes, tell).await;
                    count = 0;
                }
            }
        }
    }
    flush(loading, pulses.get(..count).unwrap_or_default(), told, holes, tell).await;
    if is_empty { Err(Trouble::Damaged) } else { Ok(()) }
}

/// Loads the pulses, and counts each time the card ran dry because the reader's field needed them sooner. It says so
/// once, for the screen.
async fn flush(loading: &mut Loading<'_>, pulses: &[Pulse], told: &mut bool, holes: &mut u32, tell: &Tell<'_, Found>) {
    let new = loading.load(&mut pulses.iter().copied()).await;
    *holes += new;
    if new > 0 && !core::mem::replace(told, true) {
        tell.fact(Found::Skips).await;
    }
}
