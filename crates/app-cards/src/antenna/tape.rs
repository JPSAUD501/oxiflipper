// SPDX-License-Identifier: GPL-3.0-only

//! Recordings of what is heard, in files and out of them. Between the antenna and the SD card there are the pulses of a
//! few hundred milliseconds, because a card is slow now and then.

use super::*;

use oxiflipper_design::Line;
use oxiflipper_kit::Missing;
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_rfid::{Chunk, RawHeader, RawReader, Wave};
use oxiflipper_sandbox::trouble;
use oxiflipper_signal::Level;
use oxiflipper_storage::{Error, File};

use crate::{fifo::Fifo, state::Recording};

/// What goes to the file and comes from it at once: a block, which is all of one question to the card. So a file is whole
/// after each.
const BLOCK: usize = 512;

/// Where the waves begin in a file. To play it again begins here.
const START: u64 = 20;

pub(crate) fn path(file: &Line) -> Result<Path<'_>, Refusal> {
    Folder::CARD.path(file.as_str()).map_err(of_card)
}

pub(crate) fn of_card(error: Error) -> Refusal {
    Refusal::File(trouble(error))
}

impl<H: Host> AppCards<'_, H> {
    /// Ends when something else should run, once all that was heard is in the file. The field is off before.
    pub(super) async fn record(&self, coil: &mut dyn Coil, turn: u32, file: &Line, field: Carrier) {
        let (listening, before) = {
            let state = self.state.borrow();
            (state.listening, state.recording.clone())
        };
        let mut place = self.place.lock().await;
        let mut files = Files::new(self.host.card());
        let done = async {
            let mut recording = match before {
                Some(recording) => recording,
                None => begin(&mut files, path(file)?, field).await?,
            };
            let (block, queue) = place.empty().split_at_mut(BLOCK);
            let fifo = Fifo::new(queue);
            let hearing = async {
                select(self.changed(turn), self.hear_into(coil, field, &fifo)).await;
                fifo.close();
                pending::<Infallible>().await
            };
            match select(hearing, write_from(&fifo, block, &mut files, &mut recording)).await {
                Either::First(never) => match never {},
                Either::Second(written) => written.map(|()| recording),
            }
        };
        let done = done.await;
        self.with(|state| {
            // The app may have begun another one, and this one is over.
            if state.listening == listening && matches!(state.hears, Some(Hears::Record(..))) {
                match done {
                    Ok(recording) => state.recording = Some(recording),
                    Err(refusal) => state.lose(refusal),
                }
            }
        });
    }

    async fn hear_into(&self, coil: &mut dyn Coil, field: Carrier, fifo: &Fifo<'_>) -> Infallible {
        let clock = self.host.clock();
        let mut reading = Reading::new(coil, field);
        let mut pulses = [Pulse::low(0); PIECE];
        let settled = clock.now() + u64::from(Reader::SETTLE);
        while let now = clock.now()
            && now < settled
        {
            clock.within(settled - now, || reading.hear(&mut pulses)).await;
        }
        loop {
            let is_whole = match reading.hear(&mut pulses).await {
                Heard::Pulses(count) => pulses[..count].iter().all(|pulse| fifo.push(*pulse).is_ok()),
                Heard::Silence => true,
                Heard::Lost => false,
            };
            if !is_whole {
                self.say(Item::Broken(Part::Rfid));
                // What comes next does not belong to what came last.
                fifo.has_room(1).await;
                let _ = fifo.push(Pulse::low(0));
            }
            yield_now().await;
        }
    }

    pub(super) async fn play(&self, coil: &mut dyn Coil, file: &Line, lasts: Lasts) -> Ending {
        let mut place = self.place.lock().await;
        let (block, queue) = place.empty().split_at_mut(BLOCK);
        let mut files = Files::new(self.host.card());
        let times = times(lasts);
        let mut tries = 0;
        loop {
            let fifo = Fifo::new(queue);
            let filling = async {
                match fill(&fifo, block, &mut files, file, times).await {
                    Ok(()) => pending().await,
                    Err(refusal) => refusal,
                }
            };
            match select(filling, self.load_from(coil, &fifo, times.is_some())).await {
                Either::First(refusal) => return Ending::Refused(refusal),
                Either::Second(Ok(())) => return Ending::Whole,
                Either::Second(Err(Late)) if tries < TRIES => tries += 1,
                Either::Second(Err(Late)) => return Ending::Refused(Refusal::NotPossible),
            }
        }
    }

    /// What has an end is [`Late`] when a part of it is missing, and has to begin again.
    async fn load_from(&self, coil: &mut dyn Coil, fifo: &Fifo<'_>, has_end: bool) -> Result<(), Late> {
        fifo.half().await;
        let mut loading = Loading::new(coil, &Began);
        if has_end {
            loading.reader(false).await;
        }
        while !fifo.is_over() {
            fifo.filled().await;
            let holes = loading.load(&mut from_fn(|| fifo.pop())).await;
            if has_end && holes > 0 {
                return Err(Late);
            }
            yield_now().await;
        }
        self.host.clock().sleep(TAIL).await;
        Ok(())
    }
}

/// A new file with the start of a recording, in the place of what was there.
async fn begin(files: &mut Files<'_>, path: Path<'_>, field: Carrier) -> Result<Recording, Refusal> {
    let mut file = match files.create(path).await {
        Err(Error::Exists) => {
            let mut file = files.open(path).await.map_err(of_card)?;
            files.shorten(&mut file, 0).await.map_err(of_card)?;
            file
        }
        file => file.map_err(of_card)?,
    };
    let header = RawHeader { field, chunk: BLOCK as u32 };
    files.write(&mut file, 0, &header.bytes()).await.map_err(of_card)?;
    Ok(Recording { file, at: START })
}

/// Until all that ever comes is in the file.
async fn write_from(
    fifo: &Fifo<'_>,
    block: &mut [u8],
    files: &mut Files<'_>,
    Recording { file, at }: &mut Recording,
) -> Result<(), Refusal> {
    let mut chunk = Chunk::over(block);
    let mut write = async |bytes: &[u8]| {
        files.write(file, *at, bytes).await.map_err(of_card)?;
        *at += bytes.len() as u64;
        Ok(())
    };
    let mut high = None;
    while !fifo.is_over() {
        fifo.filled().await;
        while let Some(pulse) = fifo.pop() {
            if pulse.level() == Level::High {
                high = Some(pulse.length());
                continue;
            }
            let Some(high) = high.take().filter(|_| pulse.length() > 0) else { continue };
            let wave = Wave { high, period: high + pulse.length() };
            if !chunk.push(wave) {
                write(chunk.take()).await?;
                chunk.push(wave);
            }
        }
    }
    write(chunk.take()).await
}

/// Reads the waves of a file so many times, or without an end.
async fn fill(
    fifo: &Fifo<'_>,
    block: &mut [u8],
    files: &mut Files<'_>,
    name: &Line,
    times: Option<u16>,
) -> Result<(), Refusal> {
    const NOTHING: Refusal = Refusal::Missing(Missing::File);

    let mut file: File = files.open(path(name)?).await.map_err(of_card)?;
    let mut raw = RawReader::new();
    let (mut at, mut left, mut has_waves) = (0, times, false);
    loop {
        let count = files.read(&mut file, at, block).await.map_err(of_card)?;
        at += count as u64;
        for byte in &block[..count] {
            let wave = raw.feed(*byte).map_err(|_| NOTHING)?;
            // Upstream records whatever its timer said, and nothing cannot be played.
            for pulse in wave.filter(Wave::is_sound).iter().flat_map(|wave| wave.pulses()) {
                has_waves = true;
                fifo.has_room(1).await;
                let _ = fifo.push(pulse);
            }
        }
        if count == 0 {
            if raw.finish().is_err() || !has_waves {
                return Err(NOTHING);
            }
            left = left.map(|left| left - 1);
            if left == Some(0) {
                fifo.close();
                return Ok(());
            }
            at = START;
        }
    }
}
