// SPDX-License-Identifier: GPL-3.0-only

/// Where the writer and DMA are in a ring of samples that is played round and round.
///
/// What was played becomes silence, so a writer that is late leaves a silence, and what was played before is not played
/// again. For that somebody has to [`follow`](Ring::follow) before DMA is around once.
#[derive(Debug)]
pub struct Ring {
    length: u32,
    /// What DMA takes next.
    place: u32,
    /// How many wait to be played, from that place on.
    ahead: u32,
}

impl Ring {
    /// How far in front of DMA a writer starts that is late, because DMA goes on meanwhile.
    pub const MARGIN: u32 = 32;

    /// `length` is a good deal more than twice [`Ring::MARGIN`].
    pub const fn new(length: u32) -> Self {
        Self { length, place: 0, ahead: 0 }
    }

    /// DMA has this many to go until it is around. Gives the places that it left since the last time, which have to
    /// become silence.
    pub fn follow(&mut self, to_go: u32) -> impl Iterator<Item = usize> + use<> {
        let (length, from) = (self.length, self.place);
        self.place = (length - to_go) % length;
        let steps = (self.place + length - from) % length;
        self.ahead = self.ahead.saturating_sub(steps);
        (from..from + steps).map(move |at| (at % length) as usize)
    }

    /// How many were not played yet. With none, what is heard is silence.
    pub const fn waiting(&self) -> u32 {
        self.ahead
    }

    /// How many more samples fit.
    pub fn room(&self) -> u32 {
        // Some stay free, so that a full ring is not taken for an empty one.
        self.length - Self::MARGIN - self.ahead.max(Self::MARGIN)
    }

    /// The place of one more sample, or none when there is no room.
    pub fn claim(&mut self) -> Option<usize> {
        if self.room() == 0 {
            return None;
        }
        let after = self.ahead.max(Self::MARGIN);
        self.ahead = after + 1;
        Some(((self.place + after) % self.length) as usize)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{vec, vec::Vec};

    use proptest::prelude::*;

    use super::*;

    const LENGTH: usize = 256;

    /// DMA, and what is heard of it. A silence is 0.
    struct Player {
        memory: Vec<u32>,
        at: usize,
        heard: Vec<u32>,
    }

    impl Player {
        fn play(&mut self, count: usize) {
            for _ in 0..count {
                self.heard.extend(Some(self.memory[self.at]).filter(|sample| *sample != 0));
                self.at = (self.at + 1) % LENGTH;
            }
        }

        fn to_go(&self) -> u32 {
            (LENGTH - self.at) as u32
        }
    }

    proptest! {
        /// However long the writer takes between two looks, all of it is heard, once and in its order.
        #[test]
        fn what_is_written_is_heard_once(steps in prop::collection::vec((0..LENGTH - 20, 0..300, 0..20_usize), 1..60)) {
            let mut ring = Ring::new(LENGTH as u32);
            let mut player = Player { memory: vec![0; LENGTH], at: 0, heard: Vec::new() };
            let mut written = 0;
            for (plays, writes, meanwhile) in steps {
                player.play(plays);
                ring.follow(player.to_go()).for_each(|place| player.memory[place] = 0);
                let places: Vec<_> = (0..writes).map_while(|_| ring.claim()).collect();
                // DMA goes on before the first of them is there.
                player.play(meanwhile);
                for place in places {
                    written += 1;
                    player.memory[place] = written;
                }
            }
            player.play(LENGTH - 20);
            prop_assert_eq!(player.heard, (1..=written).collect::<Vec<_>>());
        }
    }
}
