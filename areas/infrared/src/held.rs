// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_infrared::{Decoder, Raw, SILENCE, Signal};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};
use oxiflipper_ui::Stays;

use crate::{Found, HearAs, Heard, keys::Learned};

/// Fewer lengths than this are light from somewhere else, and no remote (Assumed).
const FEWEST: usize = 4;

/// What is learned, as it was heard. A signal that no protocol knows is only its lengths, and one of them may take all
/// the room that there is. So they stay here for the work that sends them, or saves them, and the screen has their
/// place.
///
/// Those that are on the card too make room for the next ones, the oldest first.
#[derive(Stays)]
pub struct Held {
    /// One signal after the other. What is free after them is for the one that a [`Hearing`] hears.
    lengths: [u32; Raw::MOST],
    /// Where each of them ends.
    ends: [u16; Learned::MOST],
    /// The first one that is here. Those before it are only on the card.
    first: usize,
    count: usize,
    /// Those before this one are on the card, or nobody wants them any more.
    safe: usize,
    on_card: OnCard,
    /// Which remote was learned here.
    session: u8,
    /// A bit that some protocols turn over from one press to the next, so that a TV does not take two for one that is
    /// held.
    is_toggled: bool,
    /// The last thing that was heard is over.
    pub(crate) is_silent: bool,
}

/// The file with what was learned and is not saved yet.
#[derive(Stays)]
pub(crate) struct OnCard {
    pub is_there: bool,
    /// How large it was. A file with another size is not the one that was written.
    pub size: u64,
    /// Of all that it says, to know when there is nothing new to write.
    pub digest: u32,
    /// Where each signal is that no protocol knows. One that ends at 0 is not there.
    pub places: [Lines; Learned::MOST],
}

/// The lines of one signal in a file.
#[derive(Clone, Copy, Default, Stays)]
pub(crate) struct Lines {
    /// With the line of its name.
    pub start: u32,
    pub end: u32,
    /// How long the line of its name is.
    pub name: u8,
}

impl OnCard {
    pub const NOTHING: Self =
        Self { is_there: false, size: 0, digest: 0, places: [Lines { start: 0, end: 0, name: 0 }; Learned::MOST] };
}

impl Default for Held {
    fn default() -> Self {
        Self {
            lengths: [0; Raw::MOST],
            ends: [0; Learned::MOST],
            first: 0,
            count: 0,
            safe: 0,
            on_card: OnCard::NOTHING,
            session: 0,
            is_toggled: false,
            is_silent: false,
        }
    }
}

/// The signal that is heard now. Each work that listens begins with a new one, so half of a signal from before it is
/// never a part of the next.
pub struct Hearing {
    hear_as: HearAs,
    decoder: Decoder,
    /// A protocol read what was heard since the last silence.
    is_known: bool,
    /// How many lengths there were since then, also when there is no room for them.
    heard: usize,
    /// Some of it came too fast, so nothing counts until the next silence.
    is_lost: bool,
}

impl Hearing {
    pub fn new(hear_as: HearAs) -> Self {
        Self { hear_as, decoder: Decoder::default(), is_known: false, heard: 0, is_lost: false }
    }

    /// The next thing that the receiver heard, and what it was the end of.
    pub fn hear(&mut self, pulse: Pulse, held: &mut Held) -> Option<Found> {
        let is_silence = pulse.length() > SILENCE;
        let ended = if is_silence { self.silence(held) } else { None };
        if self.is_lost {
            return None;
        }
        let found = if self.hear_as == HearAs::Raw { None } else { self.decoder.feed(pulse) };
        self.is_known |= found.is_some();
        // A signal begins with light.
        if !is_silence && (self.heard > 0 || pulse.level() == Level::High) {
            if let Some(free) = held.free(self.heard) {
                *free = pulse.length();
            }
            self.heard += 1;
        }
        ended.or(found.map(said))
    }

    /// Nothing came for [`SILENCE`].
    pub fn silence(&mut self, held: &mut Held) -> Option<Found> {
        if core::mem::take(&mut self.is_lost) {
            return None;
        }
        let found = if self.hear_as == HearAs::Raw { None } else { self.decoder.silence() };
        let is_known = core::mem::take(&mut self.is_known) || found.is_some();
        let heard = core::mem::take(&mut self.heard);
        if is_known || heard < FEWEST {
            return found.map(said);
        }
        if self.hear_as == HearAs::Known {
            return Some(Found::Unknown);
        }
        if heard > Raw::MOST {
            return Some(Found::TooLong);
        }
        Some(held.keep(heard).map_or(Found::Full, Found::Heard))
    }

    /// Some of what came was missed, so the rest of this signal is not a signal.
    pub fn lost(&mut self) -> Found {
        self.skip();
        Found::Missed
    }

    /// What goes on now began before anybody listened, so nothing counts until it is over.
    pub fn skip(&mut self) {
        self.decoder.reset();
        (self.is_known, self.heard, self.is_lost) = (false, 0, true);
    }
}

fn said(found: oxiflipper_infrared::Found) -> Found {
    if found.is_repeat { Found::Again(found.message) } else { Found::Heard(Heard::Known(found.message)) }
}

impl Held {
    /// The receiver takes the carrier away, so nobody knows which one it was. This is what most remotes have.
    pub(crate) const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

    /// What was learned of another remote goes, and what was learned of this one stays.
    pub(crate) fn begin(&mut self, session: u8) {
        if core::mem::replace(&mut self.session, session) != session {
            self.clear();
        }
    }

    /// Forgets all that was learned.
    pub(crate) fn clear(&mut self) {
        (self.first, self.count, self.safe, self.on_card) = (0, 0, 0, OnCard::NOTHING);
    }

    /// The place for one more length of the signal that is heard. There is none when it needs more than there can be.
    fn free(&mut self, heard: usize) -> Option<&mut u32> {
        while self.end(self.count) + heard >= Raw::MOST && self.make_room() {}
        let at = self.end(self.count) + heard;
        self.lengths.get_mut(at)
    }

    /// Lets go of the oldest one that is here, when it is on the card.
    fn make_room(&mut self) -> bool {
        if self.first >= self.safe {
            return false;
        }
        let size = self.ends[self.first];
        self.lengths.copy_within(usize::from(size).., 0);
        self.first += 1;
        self.ends[self.first..self.count].iter_mut().for_each(|end| *end -= size);
        true
    }

    /// Keeps so many lengths of what was free, unless that is a signal that it has. There is none without room.
    fn keep(&mut self, count: usize) -> Option<Heard> {
        let start = self.end(self.count);
        let new = self.lengths.get(start..start + count).filter(|_| self.count < Learned::MOST)?;
        let at = (self.first..self.count).find(|at| is_like(self.lengths(*at), new)).unwrap_or(self.count);
        if at == self.count {
            self.ends[at] = (start + count) as u16;
            self.count += 1;
        }
        Some(Heard::Recorded { at: at as u8, lengths: self.lengths(at).len() as u16 })
    }

    /// One that is on the card and not here.
    pub(crate) fn keep_on_card(&mut self, lines: Lines, lengths: usize) -> Option<Heard> {
        let at = self.count;
        *self.on_card.places.get_mut(at)? = lines;
        self.count += 1;
        (self.first, self.safe) = (self.count, self.count);
        Some(Heard::Recorded { at: at as u8, lengths: lengths as u16 })
    }

    pub(crate) const fn on_card(&self) -> &OnCard {
        &self.on_card
    }

    /// All that is wanted of what was learned is in this file now.
    pub(crate) fn is_on_card(&mut self, there: OnCard) {
        self.safe = self.count;
        self.on_card = there;
    }

    /// All of the room, for a work that is not about what was learned. That is gone with it.
    pub(crate) fn room(&mut self) -> &mut [u32] {
        self.clear();
        &mut self.lengths
    }

    /// What was put in the room.
    pub(crate) fn recorded(&self, carrier: Carrier, count: usize) -> Option<Raw<'_>> {
        Raw::new(carrier, self.lengths.get(..count)?)
    }

    /// The room that is left when all that is on the card too went, for one of those.
    pub(crate) fn rest(&mut self) -> &mut [u32] {
        while self.make_room() {}
        let start = self.end(self.count);
        &mut self.lengths[start..]
    }

    /// What was put in the [rest](Self::rest).
    pub(crate) fn in_rest(&self, carrier: Carrier, count: usize) -> Option<Raw<'_>> {
        let start = self.end(self.count);
        Raw::new(carrier, self.lengths.get(start..start + count)?)
    }

    pub(crate) const fn toggle(&mut self) -> bool {
        self.is_toggled = !self.is_toggled;
        self.is_toggled
    }

    /// What was learned, as it goes out. There is none when it is only on the card.
    pub fn signal(&self, heard: Heard) -> Option<Signal<'_>> {
        match heard {
            Heard::Known(message) => Some(Signal::Known(message)),
            Heard::Recorded { at, .. } => {
                let at = Some(usize::from(at)).filter(|at| (self.first..self.count).contains(at))?;
                Raw::new(Self::CARRIER, self.lengths(at)).map(Signal::Raw)
            }
        }
    }

    /// Where the ones before this one end.
    fn end(&self, at: usize) -> usize {
        if at > self.first { self.ends[at - 1].into() } else { 0 }
    }

    fn lengths(&self, at: usize) -> &[u32] {
        &self.lengths[self.end(at)..self.end(at + 1)]
    }
}

/// Whether it is the same key again. No remote and no receiver gives the same lengths twice.
fn is_like(one: &[u32], other: &[u32]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.abs_diff(*other) <= one.max(other) / 4)
}
