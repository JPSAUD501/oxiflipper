// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Place};
use oxiflipper_kit::{Files, Trouble};
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::RawReader;

/// What is known of a recording. Times are in microseconds.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Counts {
    pub high: u32,
    pub low: u32,
    pub time: u64,
    pub shortest: Option<u32>,
    pub longest: u32,
    /// The first line that makes no sense. What comes after it is counted.
    pub error: Option<Error>,
}

/// Goes through a recording, which may be longer than a minute, a piece at a time.
pub struct Counting {
    reader: RawReader,
    from: u32,
    pub is_over: bool,
    pub counts: Counts,
}

impl Counting {
    pub fn new(place: Place) -> Self {
        Self { reader: RawReader::at(place), from: place.offset, is_over: false, counts: Counts::default() }
    }

    pub fn percent(&self, size: u32) -> u8 {
        (u64::from(self.from) * 100 / u64::from(size.max(1))).min(100) as u8
    }

    pub fn go_on(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
        let mut piece = [0; 2048];
        let count = files.read(name, self.from, &mut piece)?;
        self.from += count as u32;
        self.feed(&piece[..count]);
        Ok(())
    }

    /// The next piece of the file. An empty one is its end.
    pub fn feed(&mut self, mut text: &[u8]) {
        self.is_over = text.is_empty();
        while let Some(read) = self.reader.next(&mut text) {
            self.counts.take(read);
        }
        if self.is_over
            && let Some(read) = self.reader.finish()
        {
            self.counts.take(read);
        }
    }
}

impl Counts {
    fn take(&mut self, read: Result<Pulse, Error>) {
        let pulse = match read {
            Ok(pulse) => pulse,
            Err(error) => {
                self.error.get_or_insert(error);
                return;
            }
        };
        match pulse.level() {
            Level::High => self.high += 1,
            Level::Low => self.low += 1,
        }
        let length = pulse.length();
        self.time += u64::from(length);
        self.shortest = Some(self.shortest.map_or(length, |shortest| shortest.min(length)));
        self.longest = self.longest.max(length);
    }
}
