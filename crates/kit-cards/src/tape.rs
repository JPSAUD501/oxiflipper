// SPDX-License-Identifier: GPL-3.0-only

//! Recordings of what is heard at 125 kHz, in `.ask.raw` and `.psk.raw` files and out of them.

use core::iter::from_fn;

use oxiflipper_kit::{
    Files, Hardware, Lasts, Missing, News, OnCoil, Over, Part, Refusal, Rfid, WAVES,
    rfid::{Chunk, RawHeader, RawReader, Reader, Wave, Waves},
    signal::{Carrier, Level},
};

/// A card of the one or the other kind, or all that was heard where one should be.
pub struct Recording {
    chunk: Chunk<[u8; BLOCK]>,
    high: Option<u32>,
    settled: u32,
}

/// What goes to the file at once: a block, which is all of one question to the SD card. So a file is whole after each.
const BLOCK: usize = 512;

const NOTHING_IN_IT: Refusal = Refusal::Missing(Missing::File);

impl Recording {
    /// Listens in this field from now on, and begins the file, in the place of the one with this name. The fields for the
    /// two kinds of cards are of [`Demodulation::field`](oxiflipper_kit::rfid::Demodulation::field).
    pub fn begin(
        rfid: &mut dyn Rfid,
        files: &mut dyn Files,
        name: &str,
        field: Carrier,
        now: u32,
    ) -> Result<Self, Refusal> {
        let header = RawHeader { field, chunk: BLOCK as u32 }.bytes();
        let mut left = &header[..];
        let mut fill = |piece: &mut [u8]| {
            let (now, later) = left.split_at(piece.len().min(left.len()));
            piece[..now.len()].copy_from_slice(now);
            left = later;
            now.len()
        };
        files.save(name, Over::Itself, &mut fill).map_err(Refusal::File)?;
        rfid.listen(field)?;
        Ok(Self { chunk: Chunk::of(), high: None, settled: now.wrapping_add(Reader::SETTLE) })
    }

    /// Takes what the app hears, all of it.
    pub fn news(&mut self, files: &mut dyn Files, name: &str, news: &News<'_>, now: u32) -> Result<(), Refusal> {
        let pulses = match news {
            News::Pulses(Part::Rfid, pulses) if crate::is_over(self.settled, now) => pulses,
            // What comes next does not belong to what came last.
            News::Broken(Part::Rfid, _) => {
                self.high = None;
                return Ok(());
            }
            _ => return Ok(()),
        };
        for pulse in *pulses {
            if pulse.level() == Level::High {
                self.high = Some(pulse.length());
                continue;
            }
            let Some(high) = self.high.take().filter(|_| pulse.length() > 0) else { continue };
            let wave = Wave { high, period: high + pulse.length() };
            if !self.chunk.push(wave) {
                self.keep(files, name)?;
                self.chunk.push(wave);
            }
        }
        Ok(())
    }

    /// Puts all that was heard by now in the file. The last time it comes after
    /// [`stop`](oxiflipper_kit::Hardware::stop).
    pub fn keep(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Refusal> {
        match self.chunk.take() {
            [] => Ok(()),
            bytes => files.add(name, bytes).map_err(Refusal::File),
        }
    }
}

/// Is the card of this recording. What is longer than [`WAVES`] is cut there, which is a second of it, and then it says
/// false. It [`Sends`](oxiflipper_kit::Nature::Sends).
pub fn play(hardware: &mut dyn Hardware, files: &mut dyn Files, name: &str, lasts: Lasts) -> Result<bool, Refusal> {
    let (mut raw, mut piece) = (RawReader::new(), [0; 256]);
    let (mut from, mut at, mut count) = (0, 0, 0);
    let (mut waves, mut wrong, mut is_whole) = (0, None, false);
    let next = from_fn(|| {
        loop {
            if at == count {
                (at, count) = match files.read(name, from, &mut piece) {
                    Ok(count) => (0, count),
                    Err(trouble) => {
                        wrong = Some(Refusal::File(trouble));
                        return None;
                    }
                };
                from += count as u32;
                if count == 0 {
                    is_whole = raw.finish().is_ok();
                    return None;
                }
            }
            at += 1;
            match raw.feed(piece[at - 1]) {
                // Upstream records whatever its timer said, and nothing cannot be played.
                Ok(Some(wave)) if wave.is_sound() => {
                    waves += 1;
                    let part = |length| u16::try_from(length).unwrap_or(u16::MAX);
                    return Some(Waves::once(part(wave.high), part(wave.period - wave.high)));
                }
                Ok(_) => {}
                Err(_) => {
                    wrong = Some(NOTHING_IN_IT);
                    return None;
                }
            }
        }
    });
    let sent = hardware.rfid().send(OnCoil::Load(lasts), &mut next.take(WAVES));
    match wrong {
        Some(wrong) => {
            // What was good of it may be on the air by now.
            hardware.stop(Part::Rfid);
            Err(wrong)
        }
        None if waves == 0 => Err(NOTHING_IN_IT),
        None => sent.map(|()| is_whole),
    }
}
