// SPDX-License-Identifier: GPL-3.0-only

//! What makes the device a card for a reader: a card in hand is used in the place of the real one, and a recording is
//! played again and again. Being a card never writes a blank, so it rests at once when it is stopped.

use oxiflipper_app::Tell;
use oxiflipper_ports::{Coil, Files, Loading, Path, Permit};
use oxiflipper_rfid::RawReader;
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Error;

use super::{Trouble, place, read_card};
use crate::{Found, What};

/// How many pulses are loaded at a time.
const ROOM: usize = 64;

/// The device is a card, until it is stopped. It says whether a reader's field is felt, so the screen can show it.
pub async fn use_card<P: Permit>(
    what: &What,
    coil: &mut dyn Coil,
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
}

/// Plays a recording again and again, until it is stopped. It says so once if the SD card is too slow to keep up.
pub async fn send<P: Permit>(
    path: &str,
    coil: &mut dyn Coil,
    files: &mut Files<'_>,
    permit: Option<&P>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let path = place(path)?;
    // The file is checked before anything is sent.
    validate(path, files).await?;
    let mut loading = Loading::new(coil, permit);
    let mut told = false;
    loop {
        play(path, &mut loading, files, &mut told, tell).await?;
    }
}

/// Reads the first bytes of the file to make sure it is a recording.
async fn validate(path: Path<'_>, files: &mut Files<'_>) -> Result<(), Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 20];
    let read = files.read(&mut file, 0, &mut bytes).await?;
    for byte in bytes.get(..read).unwrap_or_default() {
        raw.feed(*byte).map_err(|_| Trouble::Card(Error::Corrupt))?;
    }
    raw.header().map(drop).ok_or(Trouble::Card(Error::Corrupt))
}

/// Loads the whole recording once, reading it from the SD card as it goes.
async fn play(
    path: Path<'_>,
    loading: &mut Loading<'_>,
    files: &mut Files<'_>,
    told: &mut bool,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut file = files.open(path).await?;
    let mut raw = RawReader::new();
    let mut bytes = [0; 256];
    let mut pulses = [Pulse::low(0); ROOM];
    let mut count = 0;
    let mut at = 0;
    loop {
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
                    flush(loading, &pulses, told, tell).await?;
                    count = 0;
                }
            }
        }
    }
    flush(loading, pulses.get(..count).unwrap_or_default(), told, tell).await
}

/// Loads the pulses, and says once if the card ran dry because the reader's field needed them sooner.
async fn flush(
    loading: &mut Loading<'_>,
    pulses: &[Pulse],
    told: &mut bool,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    if loading.load(&mut pulses.iter().copied()).await.is_err() && !*told {
        *told = true;
        tell.fact(Found::Skips).await;
    }
    Ok(())
}
