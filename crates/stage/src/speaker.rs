// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{NOTES, Note, RATES, SAMPLES, Sound};

/// How many samples wait to be heard. The app is asked for more when there is room for a whole piece.
const AHEAD: u64 = 4 * SAMPLES as u64;

/// A speaker that writes down what it was given. It takes as long as a real one, and the sound of the device makes no
/// difference to an app, so nothing here asks about it.
#[derive(Default)]
pub struct Speaker {
    heard: Vec<Heard>,
    samples: Vec<i16>,
    stream: Option<Stream>,
    /// How many streams there were, to tell one from the next.
    streams: u32,
}

/// A note, and when it was heard, in milliseconds since the app opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard {
    pub note: Note,
    pub from: u32,
    /// None is that nothing ends it.
    pub until: Option<u32>,
}

#[derive(Clone, Copy)]
struct Stream {
    number: u32,
    rate: u32,
    from: u32,
    given: u64,
    /// The app has no more of it.
    is_whole: bool,
}

impl Stream {
    /// How many samples were heard, had the app given them all in time.
    fn due(&self, now: u32) -> u64 {
        u64::from(now - self.from) * u64::from(self.rate) / 1000
    }
}

/// The speaker as the app has it. It takes nothing while something else is on the screen.
pub struct Mouth<'a> {
    pub speaker: &'a mut Speaker,
    pub now: u32,
    pub is_on: bool,
}

/// A speaker that nobody hears, for a test that calls the inside of an app and not the app on a stage.
pub struct Silence;

impl Sound for Silence {
    fn play(&mut self, notes: &[Note]) -> usize {
        notes.len().min(NOTES)
    }

    fn add(&mut self, notes: &[Note]) -> usize {
        self.play(notes)
    }

    fn stream(&mut self, _rate: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

impl Speaker {
    pub fn heard(&self) -> &[Heard] {
        &self.heard
    }

    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    pub fn is_sounding(&self, now: u32) -> bool {
        self.waiting(now) > 0 || self.is_streaming()
    }

    pub fn is_streaming(&self) -> bool {
        self.stream.is_some()
    }

    pub fn stop(&mut self, now: u32) {
        self.stream = None;
        self.heard.retain(|heard| heard.from < now);
        if let Some(last) = self.heard.last_mut() {
            last.until = Some(last.until.map_or(now, |until| until.min(now)));
        }
    }

    /// How many notes are not over yet.
    fn waiting(&self, now: u32) -> usize {
        self.heard.iter().rev().take_while(|heard| heard.until.is_none_or(|until| until > now)).count()
    }

    fn add(&mut self, notes: &[Note], now: u32) -> usize {
        let waiting = self.waiting(now);
        let mut from = self.heard.last().and_then(|last| last.until).filter(|_| waiting > 0).unwrap_or(now);
        let mut count = 0;
        for note in notes.iter().take(NOTES - waiting) {
            let until = note.milliseconds.map(|time| from + u32::from(time));
            self.heard.push(Heard { note: *note, from, until });
            count += 1;
            let Some(until) = until else { break };
            from = until;
        }
        count
    }

    /// The stream that needs more samples now, by its number.
    pub fn hungry(&mut self, now: u32) -> Option<u32> {
        let stream = self.stream?;
        if stream.is_whole && stream.given <= stream.due(now) {
            self.stream = None;
            return None;
        }
        let waits = stream.given.saturating_sub(stream.due(now));
        (!stream.is_whole && waits + SAMPLES as u64 <= AHEAD).then_some(stream.number)
    }

    /// What the app gave for this stream. It may have begun another one meanwhile, or stopped.
    pub fn feed(&mut self, number: u32, samples: &[i16], now: u32) {
        let Some(stream) = self.stream.as_mut().filter(|stream| stream.number == number) else { return };
        // What came late moves all the rest.
        stream.given = stream.given.max(stream.due(now)) + samples.len() as u64;
        stream.is_whole = samples.len() < SAMPLES;
        self.samples.extend_from_slice(samples);
    }
}

impl Sound for Mouth<'_> {
    fn play(&mut self, notes: &[Note]) -> usize {
        self.stop();
        if self.is_on { self.speaker.add(notes, self.now) } else { 0 }
    }

    fn add(&mut self, notes: &[Note]) -> usize {
        let has_no_end = self.speaker.heard.last().is_some_and(|last| last.until.is_none());
        if self.speaker.stream.is_some() || has_no_end || !self.is_on {
            return self.play(notes);
        }
        self.speaker.add(notes, self.now)
    }

    fn stream(&mut self, rate: u32) -> bool {
        self.stop();
        let can = self.is_on && RATES.contains(&rate);
        if can {
            self.speaker.streams += 1;
            let number = self.speaker.streams;
            self.speaker.stream = Some(Stream { number, rate, from: self.now, given: 0, is_whole: false });
        }
        can
    }

    fn stop(&mut self) {
        self.speaker.stop(self.now);
    }
}
