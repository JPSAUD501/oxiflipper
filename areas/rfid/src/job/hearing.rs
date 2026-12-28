// SPDX-License-Identifier: GPL-3.0-only

//! What raises the field to listen: a card is read, looked for on the back, recorded to the SD card, or found in a
//! recording that is already there.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Clock, Coil, Files, Heard, Reading, Saving, Stop};
use oxiflipper_rfid::{Card, Chunk, Decoder, Demodulation, RawHeader, RawReader, Reader, Wave};
use oxiflipper_signal::{Decoder as _, Level, Pulse};
use oxiflipper_storage::Error;
use oxiflipper_tags::Hearing;
use oxiflipper_ui::{Both, NewNames, first_free};

use super::{
    Trouble,
    files_group::{SAVED_IN, exists},
    place,
    sending::trouble_of,
};
use crate::{Found, Half, Listen, Looked, Recording, Stem, Ways};

/// How long each half of a recording is by default, in seconds, and the most it can be.
const DEFAULT: u64 = 5;
const LONGEST: u64 = 55;
const RECORDING: Both = Both("Recording", "Gravação");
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
        // It keeps its turn only once this way has decoded a card, so a slow card is not cut off halfway, but noise or
        // a card of the other way does not hold the turn and starve it.
        let wait = if only || reader.hint().is_some() { u64::MAX } else { deadline.saturating_sub(now) };
        let Some(heard) = clock.within(wait, || reading.hear(&mut buffer)).await else {
            if reader.hint().is_some() {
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

/// Says what is on the back, again and again, and writes nothing. What it said stays until another card is heard, or the
/// way that heard it has run a whole turn without it. So a card that answers only one way is not lost while the other way
/// has its turn.
pub async fn look(coil: &mut dyn Coil, clock: &dyn Clock, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let ways = [Demodulation::Ask, Demodulation::Psk];
    let mut at = 0;
    // The card that is believed, and which way last heard it.
    let mut said: Option<(Card, usize)> = None;
    loop {
        let way = at % ways.len();
        let demod = ways[way];
        at += 1;
        let mut reading = Reading::new(coil, demod.field());
        let mut reader = Reader::new(demod);
        let mut buffer = [Pulse::low(0); ROOM];
        let start = clock.now();
        let deadline = start + u64::from(Reader::SETTLE) + u64::from(Reader::PATIENCE);
        let mut heard_now = false;
        loop {
            let now = clock.now();
            let settled = now.saturating_sub(start) >= u64::from(Reader::SETTLE);
            let Some(heard) = clock.within(deadline.saturating_sub(now), || reading.hear(&mut buffer)).await else {
                break;
            };
            if let Some(card) = decode(heard, &buffer, &mut reader, settled) {
                heard_now = true;
                if said.map(|(believed, _)| believed) != Some(card) {
                    tell.fact(Found::There(Some(card))).await;
                }
                said = Some((card, way));
            }
            if heard == Heard::Silence {
                reader = Reader::new(demod);
            }
        }
        drop(reading);
        // It is gone only once the way that heard it last has had a whole turn without it.
        if let Some((_, heard_way)) = said
            && heard_way == way
            && !heard_now
        {
            said = None;
            tell.fact(Found::There(None)).await;
        }
        clock.sleep(u64::from(Reader::PAUSE)).await;
    }
}

/// Makes the halves of a new recording, each of `seconds` after the field is steady. An old recording is never
/// replaced, and nothing half made is kept when it is stopped.
#[allow(
    clippy::too_many_arguments,
    reason = "a recording touches the coil, the clock, the files, the stop and the program's answer"
)]
pub async fn record(
    stem: &Stem,
    seconds: u64,
    ways: Ways,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let millis = if seconds == 0 { DEFAULT } else { seconds.min(LONGEST) } * 1000;
    let halves = ways.halves();
    let stem = match stem {
        // A program names it: nothing it would make may be there already.
        Stem::Given(given) => {
            for half in halves {
                if exists(files, Line::from_format(format_args!("{}{}", given.as_str(), half.end())).as_str()).await? {
                    return Err(Error::Exists.into());
                }
            }
            given.clone()
        }
        Stem::New(names) => free_stem(*names, files, clock).await?,
    };
    match record_halves(stem.as_str(), millis, halves, coil, clock, files, stop, tell).await {
        Ok(Some(pulses)) => {
            let has = [halves.contains(&Half::First), halves.contains(&Half::Second)];
            tell.fact(Found::Pulses(pulses)).await;
            tell.fact(Found::Recording(Recording { path: stem, has })).await;
            Ok(())
        }
        // Stopped or failed before every half was whole, so nothing of it is kept.
        done => {
            discard(stem.as_str(), files).await;
            done.map(drop)
        }
    }
}

/// Captures the halves, and gives how many waves they kept. `None` when it was stopped in the middle.
#[allow(clippy::too_many_arguments, reason = "a recording touches the coil, the clock, the files, the stop and answer")]
async fn record_halves(
    stem: &str,
    millis: u64,
    halves: &[Half],
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<Option<u32>, Trouble> {
    let whole = millis * halves.len() as u64;
    let mut pulses = 0;
    for (index, half) in halves.iter().enumerate() {
        if stop.is_stopped() {
            return Ok(None);
        }
        let before = index as u64 * millis;
        let file = Line::from_format(format_args!("{stem}{}", half.end()));
        let until = Until::Whole { before, whole, millis };
        match capture(half.demodulation(), until, file.as_str(), coil, clock, files, stop, tell).await? {
            Some(kept) => pulses += kept,
            None => return Ok(None),
        }
    }
    Ok(Some(pulses))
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

/// Records one way into a file until it is stopped, and keeps what came.
pub async fn follow(
    way: Demodulation,
    path: &str,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    capture(way, Until::Stopped, path, coil, clock, files, stop, tell).await.map(drop)
}

/// How long to record.
#[derive(Clone, Copy)]
enum Until {
    /// All of these milliseconds, or nothing is kept. `before` and `whole` are where they start in the progress and how
    /// long all of it is.
    Whole { before: u64, whole: u64, millis: u64 },
    /// What came until then is kept, also with holes.
    Stopped,
}

/// Captures one way, and gives how many waves it kept. `None` when it was stopped before it was whole.
#[allow(
    clippy::too_many_arguments,
    reason = "a capture touches the coil, the clock, the files and the person's answer"
)]
async fn capture(
    demod: Demodulation,
    until: Until,
    path: &str,
    coil: &mut dyn Coil,
    clock: &dyn Clock,
    files: &mut Files<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<Option<u32>, Trouble> {
    let path = place(path)?;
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
    let mut saving = files.save(path).await?;
    saving.write(&RawHeader::new(demod).bytes()).await.map_err(Trouble::Card)?;
    let mut chunk = Chunk::new();
    let mut high = None;
    let mut pulses = 0;
    let mut has_holes = false;
    let start = clock.now();
    loop {
        let left = match until {
            Until::Whole { before, whole, millis } => {
                let elapsed = clock.now().saturating_sub(start);
                if elapsed >= millis {
                    break;
                }
                tell.progress((before + elapsed) as u32, whole as u32);
                millis - elapsed
            }
            Until::Stopped => u64::MAX,
        };
        let heard = match stop.race(|| clock.within(left, || reading.hear(&mut buffer))).await {
            Ok(Some(heard)) => heard,
            Ok(None) => break,
            Err(_) if matches!(until, Until::Stopped) => break,
            Err(_) => return Ok(None),
        };
        match heard {
            Heard::Pulses(count) => {
                for pulse in buffer.get(..count).unwrap_or_default() {
                    pulses += u32::from(put(&mut chunk, &mut high, *pulse, &mut saving).await?);
                }
            }
            // The SD card could not keep up, so the recording would have holes.
            Heard::Lost if matches!(until, Until::Whole { .. }) => return Err(Trouble::Slow),
            Heard::Lost => {
                high = None;
                if !core::mem::replace(&mut has_holes, true) {
                    tell.fact(Found::Skips).await;
                }
            }
            Heard::Silence => {}
        }
    }
    saving.write(chunk.take()).await.map_err(Trouble::Card)?;
    saving.finish().await.map_err(Trouble::Card)?;
    Ok(Some(pulses))
}

/// Pairs a high and the gap that follows into a wave, and writes a chunk when it is full. Gives whether a wave was made.
async fn put(
    chunk: &mut Chunk,
    high: &mut Option<u32>,
    pulse: Pulse,
    saving: &mut Saving<'_>,
) -> Result<bool, Trouble> {
    if pulse.level() == Level::High {
        *high = Some(pulse.length());
        return Ok(false);
    }
    let Some(high) = high.take() else { return Ok(false) };
    let wave = Wave { high, period: high.saturating_add(pulse.length()) };
    if !chunk.push(wave) {
        saving.write(chunk.take()).await.map_err(Trouble::Card)?;
        chunk.push(wave);
    }
    Ok(true)
}

/// Looks for a card in the halves of a recording that is already on the SD card, and measures its waves. The numbers
/// are of the first half that is there; the card is the first one that any half gives.
pub async fn analyze(recording: &Recording, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut told = false;
    for (half, has) in Half::ALL.into_iter().zip(recording.has) {
        if !has {
            continue;
        }
        let looked = in_half(recording, half, files).await?;
        if !told {
            tell.fact(Found::Looked(looked)).await;
            told = true;
        }
        if let Some(card) = looked.card {
            tell.fact(Found::Card { card, password: None }).await;
            return Ok(());
        }
    }
    tell.fact(Found::NoCard).await;
    Ok(())
}

/// Reads one half, measures its waves and finds the first card. A recording that makes no sense is read to where it
/// stops making sense, with the card and the numbers of what came before.
async fn in_half(recording: &Recording, half: Half, files: &mut Files<'_>) -> Result<Looked, Trouble> {
    let mut file = files.open(place(recording.file(half).as_str())?).await?;
    let mut raw = RawReader::new();
    let mut reader = Reader::new(half.demodulation());
    let mut buffer = [0; 256];
    let mut at = 0;
    let mut looked = Looked::default();
    'file: loop {
        let count = files.read(&mut file, at, &mut buffer).await?;
        if count == 0 {
            break;
        }
        at += count as u64;
        for byte in buffer.get(..count).unwrap_or_default() {
            let wave = match raw.feed(*byte) {
                Ok(wave) => wave,
                // It ends in the middle of something, or a length runs over: the rest is nothing.
                Err(_) => {
                    looked.is_cut = true;
                    break 'file;
                }
            };
            let Some(wave) = wave else { continue };
            looked.waves += 1;
            looked.high_sum = looked.high_sum.saturating_add(wave.high);
            looked.period_sum = looked.period_sum.saturating_add(wave.period);
            looked.warnings += u32::from(!wave.is_sound());
            if looked.card.is_none() {
                for pulse in wave.pulses() {
                    if let Some(card) = reader.feed(pulse) {
                        looked.card = Some(card);
                        looked.at = looked.waves.saturating_sub(1);
                    }
                }
            }
        }
    }
    if let Some(header) = raw.header() {
        (looked.frequency, looked.duty) = (header.field.frequency, header.field.duty);
    }
    looked.is_cut |= raw.finish().is_err();
    Ok(looked)
}

/// Gives the waves of a file one after the other, as they are, up to the first card. It believes the first round of a
/// card, because whoever looks at waves wants to know which of them make one.
pub async fn waves(path: &str, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut file = files.open(place(path)?).await?;
    let mut raw = RawReader::new();
    let mut decoder = Decoder::new(Demodulation::Ask);
    let mut buffer = [0; 256];
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, &mut buffer).await?;
        if count == 0 {
            return raw.finish().map_err(trouble_of);
        }
        at += count as u64;
        for byte in buffer.get(..count).unwrap_or_default() {
            let is_new = raw.header().is_none();
            let wave = raw.feed(*byte).map_err(trouble_of)?;
            if let Some(header) = raw.header().filter(|_| is_new) {
                if header.field == Demodulation::Psk.field() {
                    decoder = Decoder::new(Demodulation::Psk);
                }
                tell.fact(Found::Opened(header.field)).await;
            }
            if let Some(wave) = wave {
                let card = wave.pulses().into_iter().filter_map(|pulse| decoder.feed(pulse)).next();
                tell.fact(Found::Wave { wave, card }).await;
                if card.is_some() {
                    return Ok(());
                }
            }
        }
    }
}

/// A name that no recording has, as a whole path without an ending.
async fn free_stem(names: NewNames, files: &mut Files<'_>, clock: &dyn Clock) -> Result<Line, Trouble> {
    let name = names.name(RECORDING.of(names.language()), clock.date(), clock.now());
    let wanted = Line::from_format(format_args!("{SAVED_IN}{}", name.as_str()));
    let stem = first_free(wanted.as_str(), async |stem| {
        let mut is_taken = false;
        for half in Half::ALL {
            is_taken |= exists(files, Line::from_format(format_args!("{stem}{}", half.end())).as_str()).await?;
        }
        Ok::<_, Trouble>(is_taken)
    });
    stem.await?.ok_or(Trouble::Card(Error::Exists))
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
