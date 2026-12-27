// SPDX-License-Identifier: GPL-3.0-only

//! Which keys the fingers are on, and what they do there, one touch at a time. The arrows are a ring around OK, so a
//! thumb on OK touches them, and a quick one is on the next key before OK is up. Nobody can tell which of the two it
//! was before that. So an arrow that goes down under OK is kept here until OK is up, and then they come one by one, as
//! if they had come after it.

use oxiflipper_design::{HOLD, Key, Keys, Meaning, Touch, Turn};

use crate::guards::Guards;

/// A finger on a key.
#[derive(Clone, Copy)]
struct Contact {
    /// What the key was as it went down. The person may turn the picture with it.
    meant: Key,
    since: u32,
}

/// An arrow that went down under OK, or before the others from there were given.
#[derive(Clone, Copy)]
pub struct Later {
    /// As it is on the device.
    pub key: Key,
    /// What it did as the finger touched it.
    pub meaning: Option<Meaning>,
    /// The finger is gone by now.
    pub is_up: bool,
}

/// Where a finger is on a key is known here. What a key does for as long as it is down, and what waits until it is up,
/// only hear of it from [`Fingers::touch`] and [`Fingers::lift`], so neither goes on without the other.
pub struct Fingers {
    pub keys: Keys,
    pub guards: Guards,
    /// By what the key is on the device.
    contacts: [Option<Contact>; 6],
    /// When each key went down last, by what it was then.
    began: [u32; 6],
    /// From the first to the last, and then nothing.
    later: [Option<Later>; 8],
}

impl Fingers {
    pub const fn new() -> Self {
        Self { keys: Keys::new(), guards: Guards::new(), contacts: [None; _], began: [0; _], later: [None; _] }
    }

    /// The finger is on a key. Says which one the person means.
    pub fn touch(&mut self, key: Key, turn: Turn, now: u32) -> Key {
        let meant = turn.key(key);
        self.contacts[key as usize] = Some(Contact { meant, since: now });
        self.began[meant as usize] = now;
        self.guards.touch(meant);
        meant
    }

    /// The finger is gone. Says what comes of it. When OK was held, the thumb only touched the arrows.
    pub fn lift(&mut self, key: Key, now: u32) -> Option<Touch> {
        let contact = self.contacts[key as usize].take();
        if key == Key::Ok && contact.is_some_and(|contact| now.wrapping_sub(contact.since) >= HOLD) {
            self.forget();
        }
        if let Some(later) = self.later.iter_mut().flatten().rfind(|later| later.key == key) {
            later.is_up = true;
        }
        if let Some(contact) = contact {
            self.guards.end(contact.meant, now);
        }
        self.keys.up(key)
    }

    /// Whether a finger is on what was this key as it went down, and when it last did.
    pub fn began(&self, meant: Key) -> (bool, u32) {
        (self.contacts.iter().flatten().any(|contact| contact.meant == meant), self.began[meant as usize])
    }

    /// Whatever became of what it said.
    pub const fn is_down(&self, key: Key) -> bool {
        self.contacts[key as usize].is_some()
    }

    pub fn is_any_down(&self) -> bool {
        self.contacts.iter().any(Option::is_some)
    }

    pub fn is_arrow_down(&self) -> bool {
        [Key::Up, Key::Down, Key::Left, Key::Right].into_iter().any(|key| self.is_down(key))
    }

    /// Whether OK is down, and what it does then is neither done nor waits for it to come up.
    pub fn is_ok_on_its_way(&self) -> bool {
        self.is_down(Key::Ok) && self.keys.is_on_its_way(Key::Ok) && self.keys.armed().is_none()
    }

    pub const fn has_more(&self) -> bool {
        self.later[0].is_some()
    }

    /// Keeps it for later. What does not fit any more was no thumb that knew where it went, and counts for nothing.
    pub fn keep(&mut self, key: Key, meaning: Option<Meaning>) {
        if let Some(place) = self.later.iter_mut().find(|place| place.is_none()) {
            *place = Some(Later { key, meaning, is_up: false });
        }
    }

    /// The next one, once OK is up.
    pub fn next(&mut self) -> Option<Later> {
        if self.is_down(Key::Ok) {
            return None;
        }
        self.later.rotate_left(1);
        self.later.last_mut().and_then(Option::take)
    }

    /// What was kept is for nothing any more.
    pub fn forget(&mut self) {
        self.later = [None; _];
    }
}
