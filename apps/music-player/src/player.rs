// SPDX-License-Identifier: GPL-3.0-only

//! When each note is. They are given to the speaker a little before they are due, so the song is on time whatever the
//! card and the display do.

use oxiflipper_kit::{Fault, Files, Note as Heard, Pitch, Sound};
use oxiflipper_tunes::{Note, Place};

use crate::song::Song;

/// How long before it is due a note is made, in milliseconds. A new volume is heard after that.
const LEAD: u32 = 150;
/// As many as that is with the shortest notes that anybody can tell apart.
const AHEAD: usize = 16;
/// Between the end of a song and its start.
const AGAIN: u32 = 10;
/// Whoever is this late goes on from now, and does not catch up.
const LOST: u32 = 2_000;
/// How long a note may be for the speaker. It is gone long before that.
const LONGEST: u32 = 60_000;

#[derive(Clone, Copy)]
struct Due {
    at: u32,
    note: Note,
    /// Where it is in the file, and in the song, in microseconds.
    place: Place,
    from: u64,
}

pub struct Player {
    pub song: Song,
    /// From 0 to 100.
    pub volume: u8,
    pub is_playing: bool,
    /// The note that is on now, and what was before it.
    now: Option<Due>,
    pub before: [Option<Note>; 3],
    ahead: [Option<Due>; AHEAD],
    count: usize,
    /// The first note that is not there yet: when, with the microseconds that a millisecond has no room for, and where.
    next: u32,
    rest: u32,
    place: Place,
    from: u64,
    /// When the speaker has said all that it was given.
    said: Option<u32>,
}

const fn is_after(time: u32, than: u32) -> bool {
    time.wrapping_sub(than) as i32 > 0
}

impl Player {
    pub fn new(song: Song, volume: u8) -> Self {
        let place = song.tune.start();
        Self {
            song,
            volume,
            is_playing: false,
            now: None,
            before: [None; 3],
            ahead: [None; AHEAD],
            count: 0,
            next: 0,
            rest: 0,
            place,
            from: 0,
            said: None,
        }
    }

    pub fn note(&self) -> Option<Note> {
        self.now.map(|due| due.note)
    }

    /// Where the note that is on began in the song, in microseconds.
    pub fn began(&self) -> u64 {
        self.now.map_or(self.from, |due| due.from)
    }

    /// How far the song is, in microseconds.
    fn time(&self, now: u32) -> u64 {
        match self.now {
            Some(due) if self.is_playing => {
                let since = u64::from(now.wrapping_sub(due.at)) * 1000;
                due.from + since.min(due.note.microseconds.into())
            }
            _ => self.from,
        }
    }

    pub fn play(&mut self, now: u32, files: &mut dyn Files, sound: &mut dyn Sound) -> Result<(), Fault> {
        (self.next, self.rest, self.is_playing) = (now, 0, true);
        self.go_on(now, files, sound).map(drop)
    }

    /// It goes on later with the note that was on.
    pub fn pause(&mut self, sound: &mut dyn Sound) {
        sound.stop();
        if let Some(due) = self.now.take() {
            (self.place, self.from) = (due.place, due.from);
        }
        (self.count, self.said, self.is_playing) = (0, None, false);
    }

    /// To the note that is on this much later or earlier. Past the end is the start.
    pub fn jump(&mut self, by: i64, now: u32, files: &mut dyn Files, sound: &mut dyn Sound) -> Result<(), Fault> {
        let to = self.time(now).saturating_add_signed(by);
        self.pause(sound);
        // Forward is never back to the start of a long note.
        let least = if by > 0 { self.from + 1 } else { 0 };
        (self.place, self.from, self.before) = (self.song.tune.start(), 0, [None; 3]);
        while self.from < least || self.from < to {
            let mut next = self.place;
            let Some(note) = self.song.next(&mut next, files)? else {
                (self.place, self.from) = (self.song.tune.start(), 0);
                return Ok(());
            };
            let until = self.from + u64::from(note.microseconds);
            if until > to && self.from >= least {
                return Ok(());
            }
            (self.place, self.from) = (next, until);
        }
        Ok(())
    }

    pub fn wakes(&self) -> Option<u32> {
        let made = self.next.wrapping_sub(LEAD);
        self.is_playing.then(|| match self.ahead[0].filter(|_| self.count > 0) {
            Some(due) if self.count == AHEAD || !is_after(due.at, made) => due.at,
            _ => made,
        })
    }

    /// Says whether another note began.
    pub fn go_on(&mut self, now: u32, files: &mut dyn Files, sound: &mut dyn Sound) -> Result<bool, Fault> {
        if is_after(now, self.next.wrapping_add(LOST)) {
            (self.next, self.said) = (now, None);
        }
        let mut has_begun = false;
        loop {
            while self.count < AHEAD && !is_after(self.next, now.wrapping_add(LEAD)) {
                self.make(now, files, sound)?;
            }
            let Some(due) = self.ahead[0].filter(|due| self.count > 0 && !is_after(due.at, now)) else {
                return Ok(has_begun);
            };
            if let Some(last) = self.now.replace(due) {
                self.before = [Some(last.note), self.before[0], self.before[1]];
            }
            self.ahead.copy_within(1.., 0);
            self.count -= 1;
            has_begun = true;
        }
    }

    fn make(&mut self, now: u32, files: &mut dyn Files, sound: &mut dyn Sound) -> Result<(), Fault> {
        let (place, from) = (self.place, self.from);
        let Some(note) = self.song.next(&mut self.place, files)? else {
            (self.place, self.from) = (self.song.tune.start(), 0);
            self.next = self.next.wrapping_add(AGAIN);
            return Ok(());
        };
        let at = self.next;
        self.from += u64::from(note.microseconds);
        // Not in one sum: the longest note has no room for a millisecond more.
        self.rest += note.microseconds % 1000;
        // A song that says that its notes take no time still gives the device some.
        let time = (note.microseconds / 1000 + self.rest / 1000).max(1);
        self.rest %= 1000;
        self.next = at.wrapping_add(time);
        self.ahead[self.count] = Some(Due { at, note, place, from });
        self.count += 1;
        self.say(at, note, time, now, sound);
        Ok(())
    }

    fn say(&mut self, at: u32, note: Note, time: u32, now: u32, sound: &mut dyn Sound) {
        let time = time.min(LONGEST);
        let Some(key) = note.key.filter(|_| time > 0) else { return };
        let said = self.said.filter(|said| is_after(*said, now));
        // The rests are what is between two notes.
        let gap = (at.wrapping_sub(said.unwrap_or(now)) as i32).max(0);
        let notes = [Heard::rest(gap as u16), Heard::new(Pitch::key(key), time as u16).at(self.volume).fading()];
        let notes = if gap > 0 { &notes[..] } else { &notes[1..] };
        let taken = if said.is_some() { sound.add(notes) } else { sound.play(notes) };
        self.said = (taken == notes.len()).then(|| at.wrapping_add(time));
    }
}
