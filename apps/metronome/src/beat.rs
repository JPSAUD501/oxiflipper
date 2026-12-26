// SPDX-License-Identifier: GPL-3.0-only

//! When each beat is. The sound of a beat is given to the speaker before it is due, so it is on time whatever the
//! display does. What the person changes counts from the first beat that is not there yet.

use oxiflipper_kit::{Note, Pitch, Sound};

use crate::settings::{Settings, Signal};

/// Beats are made this long before they are due, in milliseconds, and one at least.
const LEAD: u32 = 200;
/// As many as that is with the fastest beat, and one more.
const AHEAD: usize = 6;
/// Someone who is this late begins again from now, and does not catch up.
const LOST: u32 = 2_000;
const STRONG: Pitch = Pitch::hertz(440);
const WEAK: Pitch = Pitch::hertz(220);
const CLICK: u32 = 50;

#[derive(Clone, Copy, Default)]
struct Beat {
    at: u32,
    place: u8,
    /// How long it is heard.
    click: u16,
}

pub struct Beats {
    /// Those that are due, the next one first.
    ahead: [Beat; AHEAD],
    count: usize,
    /// The first one that is not there yet, with the microseconds that a millisecond has no room for.
    next: u32,
    rest: u32,
    place: u8,
    /// The beat that is on now. Before the first one there is none.
    pub now: Option<u8>,
    /// When the speaker has said all that it was given. None is that it has nothing.
    said: Option<u32>,
}

const fn is_after(time: u32, than: u32) -> bool {
    time.wrapping_sub(than) as i32 > 0
}

impl Beats {
    /// The first beat is now.
    pub fn new(now: u32, settings: &Settings, sound: &mut dyn Sound) -> Self {
        let mut new =
            Self { ahead: [Beat::default(); AHEAD], count: 0, next: now, rest: 0, place: 0, now: None, said: None };
        sound.stop();
        new.go_on(now, settings, sound);
        new
    }

    pub fn wakes(&self) -> u32 {
        if self.count > 0 { self.ahead[0].at } else { self.next }
    }

    /// Says whether a beat began.
    pub fn go_on(&mut self, now: u32, settings: &Settings, sound: &mut dyn Sound) -> bool {
        if is_after(now, self.wakes().wrapping_add(LOST)) {
            (self.count, self.next, self.said) = (0, now, None);
        }
        let mut has_begun = false;
        loop {
            while self.count < AHEAD && (self.count == 0 || !is_after(self.next, now.wrapping_add(LEAD))) {
                self.make(now, settings, sound);
            }
            if is_after(self.ahead[0].at, now) {
                return has_begun;
            }
            (self.now, has_begun) = (Some(self.ahead[0].place), true);
            self.ahead.copy_within(1.., 0);
            self.count -= 1;
        }
    }

    fn make(&mut self, now: u32, settings: &Settings, sound: &mut dyn Sound) {
        if self.place >= settings.beats {
            self.place = 0;
        }
        let time = settings.beat_time();
        let click = CLICK.min(time / 1000 * 2 / 5) as u16;
        let beat = Beat { at: self.next, place: self.place, click };
        self.rest += time;
        self.next = self.next.wrapping_add(self.rest / 1000);
        self.rest %= 1000;
        self.place += 1;
        self.ahead[self.count] = beat;
        self.count += 1;
        if settings.signal == Signal::Sound {
            self.say(beat, now, sound);
        }
    }

    fn say(&mut self, beat: Beat, now: u32, sound: &mut dyn Sound) {
        let said = self.said.filter(|said| is_after(*said, now));
        let gap = beat.at.wrapping_sub(said.unwrap_or(now)) as i32;
        let pitch = if beat.place == 0 { STRONG } else { WEAK };
        let notes = [Note::rest(gap.max(0) as u16), Note::new(pitch, beat.click)];
        let notes = if gap > 0 { &notes[..] } else { &notes[1..] };
        let taken = if said.is_some() { sound.add(notes) } else { sound.play(notes) };
        self.said = (taken == notes.len()).then(|| beat.at.wrapping_add(beat.click.into()));
    }

    /// The person chose another signal, so what waits is said again, or not at all.
    pub fn change_signal(&mut self, now: u32, settings: &Settings, sound: &mut dyn Sound) {
        sound.stop();
        self.said = None;
        if settings.signal == Signal::Sound {
            for at in 0..self.count {
                self.say(self.ahead[at], now, sound);
            }
        }
    }

    /// The speaker forgot what it was given. The next beat that is made is heard again, when it can be.
    pub fn silenced(&mut self) {
        self.said = None;
    }
}
