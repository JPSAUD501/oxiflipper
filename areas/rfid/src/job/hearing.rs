// SPDX-License-Identifier: GPL-3.0-only

//! What raises the field to listen: a card is read, looked for on the back, recorded to the SD card, or found in a
//! recording that is already there.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, Coil, Files, Heard, Reading, Saving, Stop};
use oxiflipper_rfid::{Card, Chunk, Demodulation, RawHeader, RawReader, Reader, Wave};
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_storage::Error;
use oxiflipper_tags::Hearing;

use super::{Trouble, files_group::exists, place};
use crate::{Found, Half, Listen, Recording};

/// How long each half of a recording is, in milliseconds.
const SECONDS: u64 = 5000;
/// How many pulses a driver gives at a time.
const ROOM: usize = 64;

/// Listens until there is a card to believe. The two ways take turns, and one that starts to hear keeps its turn.
pub async fn listen(
    way: Listen,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let (ways, count) = match way {
        Listen::Only(demod) => ([demod, demod], 1),
        Listen::Turns => ([Demodulation::Ask, Demodulation::Psk], 2),
    };
    let mut said = Hearing::Nothing;
    let mut at = 0;
    loop {
        let demod = ways[at % count];
        at += 1;
        if let Some(card) = one_turn(demod, count == 1, coil, clock, &mut said, tell).await {
            tell.fact(Found::Card { card, password: None }).await;
            return Ok(());
        }
    }
}

/// One turn of one way. Gives the card if it is believed, or nothing when it is time to try the other way.
async fn one_turn(
    demod: Demodulation,
    only: bool,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    said: &mut Hearing,
    tell: &Tell<'_, Found>,
) -> Option<Card> {
    let mut reading = Reading::new(coil, demod.field());
    let mut reader = Reader::new(demod);
    let mut buffer = [Pulse::low(0); ROOM];
    let start = clock.now();
    let mut touched = None;
    let deadline = start + u64::from(Reader::SETTLE) + u64::from(Reader::PATIENCE);
    loop {
        let now = clock.now();
        let settled = now.saturating_sub(start) >= u64::from(Reader::SETTLE);
        // It keeps its turn while it hears something, so a slow card is not cut off halfway.
        let wait = if only || reader.is_touched() { u64::MAX } else { deadline.saturating_sub(now) };
        let Some(heard) = clock.within(wait, || reading.hear(&mut buffer)).await else {
            if reader.is_touched() {
                continue;
            }
            break;
        };
        if let Some(card) = decode(heard, &buffer, &mut reader, settled) {
            return Some(card);
        }
        if heard == Heard::Silence {
            reader = Reader::new(demod);
            touched = None;
        }
        let now = clock.now();
        let new = hearing_of(&reader, now, &mut touched);
        if new != *said {
            *said = new;
            tell.fact(Found::Hearing(new)).await;
        }
    }
    drop(reading);
    clock.sleep(u64::from(Reader::PAUSE)).await;
    None
}

/// Says what is on the back, again and again, and writes nothing. What it said stays until another card is heard, or
/// nothing is for a while.
pub async fn look(coil: &mut dyn Coil, clock: &dyn Clock, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let ways = [Demodulation::Ask, Demodulation::Psk];
    let patience = u64::from(Reader::PATIENCE);
    let mut at = 0;
    let mut said: Option<Card> = None;
    let mut last = clock.now();
    loop {
        let demod = ways[at % 2];
        at += 1;
        let mut reading = Reading::new(coil, demod.field());
        let mut reader = Reader::new(demod);
        let mut buffer = [Pulse::low(0); ROOM];
        let start = clock.now();
        let deadline = start + u64::from(Reader::SETTLE) + patience;
        loop {
            let now = clock.now();
            let settled = now.saturating_sub(start) >= u64::from(Reader::SETTLE);
            let Some(heard) = clock.within(deadline.saturating_sub(now), || reading.hear(&mut buffer)).await else {
                break;
            };
            match decode(heard, &buffer, &mut reader, settled) {
                Some(card) => {
                    last = clock.now();
                    if said != Some(card) {
                        said = Some(card);
                        tell.fact(Found::There(Some(card))).await;
                    }
                }
                None if said.is_some() && clock.now().saturating_sub(last) >= patience => {
                    said = None;
                    tell.fact(Found::There(None)).await;
                }
                None => {}
            }
            if heard == Heard::Silence {
                reader = Reader::new(demod);
            }
        }
        drop(reading);
        if said.is_some() && clock.now().saturating_sub(last) >= patience {
            said = None;
            tell.fact(Found::There(None)).await;
        }
        clock.sleep(u64::from(Reader::PAUSE)).await;
    }
}

/// Makes both halves of a new recording, each of 5 seconds after the field is steady. An old recording is never
/// replaced, and nothing half made is kept when it is stopped.
pub async fn record(
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let stem = free_stem(files).await?;
    match record_halves(stem.as_str(), coil, clock, files, stop, tell).await {
        Ok(true) => {
            tell.fact(Found::Recording(Recording { path: stem, has: [true, true] })).await;
            Ok(())
        }
        // Stopped or failed before both halves were whole, so nothing of it is kept.
        done => {
            discard(stem.as_str(), files).await;
            done.map(drop)
        }
    }
}

/// Captures both halves, and says whether both are whole. `false` when it was stopped in the middle.
async fn record_halves(
    stem: &str,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<bool, Trouble> {
    for (index, half) in Half::ALL.into_iter().enumerate() {
        if stop.is_stopped() {
            return Ok(false);
        }
        if !capture(half, index as u64, stem, coil, clock, files, stop, tell).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Takes away both halves of a recording that was not finished. The names were free, so these files are ours; one that
/// is not there is nothing to undo.
async fn discard(stem: &str, files: &mut Files<'_>) {
    for half in Half::ALL {
        let file = Line::from_format(format_args!("{stem}{}", half.end()));
        if let Ok(path) = place(file.as_str()) {
            let _ = files.delete(path).await;
        }
    }
}

/// Captures one half. Gives `false` when it was stopped before the half was whole, so that nothing is kept.
#[allow(
    clippy::too_many_arguments,
    reason = "a capture touches the coil, the clock, the files and the person's answer"
)]
async fn capture(
    half: Half,
    index: u64,
    stem: &str,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<bool, Trouble> {
    let demod = half.demodulation();
    let mut reading = Reading::new(coil, demod.field());
    let mut buffer = [Pulse::low(0); ROOM];
    // Let the field settle, reading and throwing away so that the buffer does not run over.
    let field_on = clock.now();
    while clock.now().saturating_sub(field_on) < u64::from(Reader::SETTLE) {
        let left = u64::from(Reader::SETTLE).saturating_sub(clock.now().saturating_sub(field_on));
        if clock.within(left, || reading.hear(&mut buffer)).await.is_none() {
            break;
        }
    }
    let file = Line::from_format(format_args!("{stem}{}", half.end()));
    let mut saving = files.save(place(file.as_str())?).await?;
    saving.write(&RawHeader::new(demod).bytes()).await.map_err(Trouble::Card)?;
    let mut chunk = Chunk::new();
    let mut high = None;
    let start = clock.now();
    loop {
        let elapsed = clock.now().saturating_sub(start);
        if elapsed >= SECONDS {
            break;
        }
        if stop.is_stopped() {
            return Ok(false);
        }
        tell.progress((index * SECONDS + elapsed) as u32, (2 * SECONDS) as u32);
        let Some(heard) = clock.within(SECONDS - elapsed, || reading.hear(&mut buffer)).await else {
            break;
        };
        match heard {
            Heard::Pulses(count) => {
                for pulse in buffer.get(..count).unwrap_or_default() {
                    put(&mut chunk, &mut high, *pulse, &mut saving).await?;
                }
            }
            // The SD card could not keep up, so the recording would have holes.
            Heard::Lost => return Err(Trouble::Slow),
            Heard::Silence => {}
        }
    }
    saving.write(chunk.take()).await.map_err(Trouble::Card)?;
    saving.finish().await.map_err(Trouble::Card)?;
    Ok(true)
}

/// Pairs a high and the gap that follows into a wave, and writes a chunk when it is full.
async fn put(chunk: &mut Chunk, high: &mut Option<u32>, pulse: Pulse, saving: &mut Saving<'_>) -> Result<(), Trouble> {
    if pulse.level() == Level::High {
        *high = Some(pulse.length());
        return Ok(());
    }
    let Some(high) = high.take() else { return Ok(()) };
    let wave = Wave { high, period: high.saturating_add(pulse.length()) };
    if !chunk.push(wave) {
        saving.write(chunk.take()).await.map_err(Trouble::Card)?;
        chunk.push(wave);
    }
    Ok(())
}

/// Looks for a card in both halves of a recording that is already on the SD card.
pub async fn analyze(recording: &Recording, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    for (half, has) in Half::ALL.into_iter().zip(recording.has) {
        if has && let Some(card) = in_half(recording, half, files).await? {
            tell.fact(Found::Card { card, password: None }).await;
            return Ok(());
        }
    }
    tell.fact(Found::NoCard).await;
    Ok(())
}

/// The card of one half, or none. A recording that makes no sense is read as no card, not as a failure.
async fn in_half(recording: &Recording, half: Half, files: &mut Files<'_>) -> Result<Option<Card>, Trouble> {
    let mut file = files.open(place(recording.file(half).as_str())?).await?;
    let mut raw = RawReader::new();
    let mut reader = Reader::new(half.demodulation());
    let mut buffer = [0; 256];
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, &mut buffer).await?;
        if count == 0 {
            return Ok(None);
        }
        at += count as u64;
        for byte in buffer.get(..count).unwrap_or_default() {
            let Ok(wave) = raw.feed(*byte) else { return Ok(None) };
            if let Some(wave) = wave {
                for pulse in wave.pulses() {
                    if let Some(card) = reader.feed(pulse) {
                        return Ok(Some(card));
                    }
                }
            }
        }
    }
}

/// The first "Record N" that no recording has, as a whole path without an ending.
async fn free_stem(files: &mut Files<'_>) -> Result<Line, Trouble> {
    for number in 1..=u16::MAX {
        let stem = Line::from_format(format_args!("Record {number}"));
        let mut taken = false;
        for half in Half::ALL {
            let file = Line::from_format(format_args!("{}{}", stem.as_str(), half.end()));
            taken |= exists(files, file.as_str()).await?;
        }
        if !taken {
            return Ok(Line::from_format(format_args!("/ext/lfrfid/{}", stem.as_str())));
        }
    }
    Err(Trouble::Card(Error::Exists))
}

/// Feeds what the field says to the reader, and gives the card to believe once the field has settled.
fn decode(heard: Heard, buffer: &[Pulse], reader: &mut Reader, settled: bool) -> Option<Card> {
    let Heard::Pulses(count) = heard else { return None };
    let card = buffer.get(..count).unwrap_or_default().iter().filter_map(|pulse| reader.feed(*pulse)).last();
    card.filter(|_| settled)
}

/// Whether the reader hears something, and for how long, in the words of the screen.
fn hearing_of(reader: &Reader, now: u64, touched: &mut Option<u64>) -> Hearing {
    if reader.hint().is_some() {
        return Hearing::Begins;
    }
    if !reader.is_touched() {
        *touched = None;
        return Hearing::Nothing;
    }
    let since = *touched.get_or_insert(now);
    // It is something, not noise, only after a while of it.
    if now.saturating_sub(since) >= u64::from(Reader::PATIENCE) { Hearing::Something } else { Hearing::Nothing }
}
