// SPDX-License-Identifier: GPL-3.0-only

//! Cards in bad air, that leave, and that are not alone. The card is ours, and does what ST's datasheets say.

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Card, Dialog, Frame, Technology, Trouble};
use oxiflipper_st25tb::{Chip, Identity, Memory, Model, Place, Reader, Reading, Writing};
use proptest::prelude::*;

fn some_of(harm: impl Strategy<Value = Harm> + 'static) -> impl Strategy<Value = Vec<Harm>> {
    prop::collection::vec(prop_oneof![5 => Just(Harm::None).boxed(), 1 => harm.boxed()], 0..400)
}

fn harms() -> impl Strategy<Value = Vec<Harm>> {
    some_of(prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..100_usize).prop_map(Harm::Flip)])
}

/// For several cards. When two of them made up the same name, only the noise of both answers says that they are two. So
/// none of them is lost alone, because no reader could tell their blocks apart after that.
fn harms_of_all() -> impl Strategy<Value = Vec<Harm>> {
    some_of(prop_oneof![Just(Harm::Break), (0..100_usize).prop_map(Harm::Flip)])
}

fn one_by_one(harms: Vec<Harm>) -> impl FnMut(&Frame) -> Harm {
    let mut harms = harms.into_iter();
    move |_| harms.next().unwrap_or(Harm::None)
}

fn identity(model: Model, last: u8) -> Identity {
    let kind = match model {
        Model::Srix4k => 0x3,
        Model::Srix512 => 0x4,
        Model::St25tb512Ac => 0x6,
        Model::St25tb04k => 0x7,
        Model::St25tb512At => 0xC,
        Model::St25tb02k => 0xF,
    };
    Identity { uid: [0xD0, 0x02, kind << 2, 0x44, 0x55, 0x66, 0x77, last] }
}

/// A card with a different thing in each block.
fn memory(model: Model, last: u8, system: [u8; 4]) -> Memory {
    let mut memory = Memory::new(identity(model, last), model);
    for block in 0..model.blocks() {
        memory.set(Place::Block(block), [block, last, 0x5A, !block]);
    }
    memory.set(Place::System, system);
    memory
}

/// Lets the cards stay for so many steps. The reader goes on without them until it gives up.
fn play<D: Dialog<Identity>>(
    dialog: D,
    cards: &mut [&mut Chip],
    stay: usize,
    mut harms: impl FnMut(&Frame) -> Harm,
) -> (Option<Result<(), Trouble>>, D) {
    let mut reader = Reader::new(dialog);
    let mut field: Vec<(Technology, &mut dyn Card)> =
        cards.iter_mut().map(|card| (Technology::B, &mut **card as &mut dyn Card)).collect();
    if !meet(&mut reader, &mut field, &mut harms, stay) {
        meet(&mut reader, &mut [], harms, 1000);
    }
    (reader.result(), reader.into_dialog())
}

fn has(mut places: impl Iterator<Item = Place>, place: Place) -> bool {
    places.any(|other| other == place)
}

const OPEN: [u8; 4] = [0xFF; 4];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Each block is what the card has or not known, and the reading is only good when all are known.
    #[test]
    fn a_reading_makes_nothing_up(
        model in prop::sample::select(&Model::ALL),
        stay in prop_oneof![Just(5000), 0..300_usize],
        harms in harms(),
    ) {
        let card = memory(model, 1, OPEN);
        let (result, reading) = play(Reading::default(), &mut [&mut Chip::new(card.clone())], stay, one_by_one(harms));
        let Some(read) = reading.memory() else {
            prop_assert!(matches!(result, Some(Err(_))));
            return Ok(());
        };
        prop_assert_eq!((read.identity, read.model), (card.identity, model));
        prop_assert_eq!(result == Some(Ok(())), read.missing().next().is_none());
        for place in model.places() {
            prop_assert!(read.get(place).is_none_or(|bytes| Some(bytes) == card.get(place)));
        }
    }

    /// Momentum reads neither of them.
    #[test]
    fn one_of_several_cards_is_read_whole(numbers in prop::collection::hash_set(any::<u8>(), 2..5), harms in harms_of_all()) {
        let mut chips: Vec<Chip> =
            numbers.iter().map(|last| Chip::new(memory(Model::St25tb512Ac, *last, OPEN))).collect();
        let mut cards: Vec<&mut Chip> = chips.iter_mut().collect();
        let (result, reading) = play(Reading::default(), &mut cards, 5000, one_by_one(harms));
        if let Some(read) = reading.memory() {
            let card = memory(Model::St25tb512Ac, read.identity.uid[7], OPEN);
            prop_assert!(numbers.contains(&read.identity.uid[7]));
            for place in card.model.places() {
                prop_assert!(read.get(place).is_none_or(|bytes| Some(bytes) == card.get(place)));
            }
            prop_assert_eq!(result == Some(Ok(())), read.missing().next().is_none());
        }
    }

    /// Whatever happens in between, the card has what the writing says that it has, and nothing else of it changed.
    #[test]
    fn a_writing_knows_what_it_did(
        model in prop::sample::select(&Model::ALL),
        locks: u16,
        wanted in prop::collection::btree_map(0..20_u8, any::<[u8; 4]>(), 1..6),
        stay in prop_oneof![Just(5000), 0..60_usize],
        harms in harms(),
    ) {
        let [low, high] = locks.to_le_bytes();
        let before = memory(model, 1, [0xFF, 0xFF, low, high]);
        let mut to_write = Memory::new(before.identity, model);
        wanted.iter().for_each(|(block, bytes)| to_write.set(Place::Block(*block), *bytes));
        let places = wanted.keys().map(|block| Place::Block(*block));
        let mut card = Chip::new(before.clone());
        let (result, writing) =
            play(Writing::new(to_write.clone(), places), &mut [&mut card], stay, one_by_one(harms));
        let after = card.memory();
        for place in model.places() {
            match (has(writing.done(), place), has(writing.refused(), place), has(writing.left(), place)) {
                (true, false, false) => prop_assert_eq!(after.get(place), to_write.get(place)),
                (false, true, false) => prop_assert_ne!(after.get(place), to_write.get(place)),
                (false, false, true) => prop_assert!(to_write.get(place).is_some()),
                (false, false, false) => {
                    prop_assert_eq!(to_write.get(place), None);
                    prop_assert_eq!(after.get(place), before.get(place));
                }
                many => prop_assert!(false, "{:?} is in {:?}", place, many),
            }
        }
        prop_assert!(result != Some(Ok(())) || writing.left().next().is_none());
    }

    /// Only the card that was chosen first is written to, even when it has to be found again.
    #[test]
    fn one_of_two_cards_is_written(bytes: [u8; 4], harms in harms_of_all()) {
        let model = Model::St25tb04k;
        let [first, second] = [1, 2].map(|last| memory(model, last, OPEN));
        let mut wanted = first.clone();
        wanted.set(Place::Block(20), bytes);
        let [mut one, mut other] = [&first, &second].map(|card| Chip::new(card.clone()));
        let writing = Writing::new(wanted, [Place::Block(20)]);
        play(writing, &mut [&mut one, &mut other], 5000, one_by_one(harms));
        prop_assert!(one.memory() == &first || other.memory() == &second);
    }
}
