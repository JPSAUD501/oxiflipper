// SPDX-License-Identifier: GPL-3.0-only

//! What the mods say about a card that was read.

use oxiflipper_calls::{LONGEST_FACTS, Reader, Writer};
use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_ports::mods::{Answer, Trouble};

use super::{
    Done, Keeper, Machine, Opening,
    counter::{Counter, Item, Question},
};

/// What one mod says.
pub struct Facts {
    bytes: [u8; LONGEST_FACTS],
    length: usize,
}

impl Facts {
    const NONE: Self = Self { bytes: [0; _], length: 0 };

    /// One that has no room is left out. A mod cannot say more than there is room for.
    pub fn add(&mut self, fact: Fact<'_>) {
        let mut to = Writer::new(&mut self.bytes[self.length..]);
        to.put(fact);
        self.length += to.finish().unwrap_or_default();
    }
}

impl<M: Machine> Keeper<'_, M> {
    /// Asks those that the person allowed, in the order of the list, until one says something.
    pub(super) async fn explain(
        &mut self,
        counter: &Counter,
        question: &Question,
        file: &Line,
    ) -> Result<Answer, Trouble> {
        let mut from = 0;
        while let Done::Ready(ready) = self.look_up(counter, question, from).await? {
            from = ready.at + 1;
            let mut facts = Facts::NONE;
            let opening = Opening { card: self.card, ready: &ready, file: Some(file.as_str()) };
            match self.machine.explain(opening, &mut facts).await {
                Ok(()) => {}
                Err(Trouble::NoCard) => return Err(Trouble::NoCard),
                // Another one may know it.
                Err(_) => continue,
            }
            let mut from = Reader::new(&facts.bytes[..facts.length]);
            while let Ok(fact) = from.take::<Fact<'_>>() {
                counter.offer(Item::Fact { name: Text::of(fact.name), value: Line::of(fact.value) }).await;
            }
            if facts.length > 0 {
                break;
            }
        }
        Ok(Answer::Done)
    }
}
