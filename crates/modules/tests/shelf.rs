// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use oxiflipper_modules::Shelf;
use proptest::prelude::*;

/// It does not start at a multiple of everything.
const START: usize = 1004;
const SIZE: usize = 100;
/// So much of it is only for what stays.
const APART: usize = 24;

#[derive(Clone, Debug)]
enum Do {
    Take { size: usize, align: u32, place: Place },
    Raise(prop::sample::Index),
    GiveBack(prop::sample::Index),
    Shrink(prop::sample::Index, usize),
}

#[derive(Clone, Copy, Debug)]
enum Place {
    First,
    Last,
    Apart,
}

/// Where something goes that has to, when somebody looks at each place.
fn find(held: &[Range<usize>], size: usize, align: usize, place: Place) -> Option<Range<usize>> {
    let (start, end) = match place {
        Place::Apart => (START, START + APART),
        Place::First | Place::Last => (START + APART, START + SIZE),
    };
    let is_free = |at: &usize| held.iter().all(|other| at + size <= other.start || other.end <= *at);
    let mut places = (start..=end.checked_sub(size)?).filter(|at| at % align == 0 && is_free(at));
    let is_last = match place {
        Place::First => false,
        Place::Last => true,
        Place::Apart => size <= APART / 2,
    };
    let at = if is_last { places.next_back() } else { places.next() };
    at.map(|at| at..at + size)
}

fn any_do() -> impl Strategy<Value = Do> {
    prop_oneof![
        (0..40usize, 0..5u32, prop_oneof![Just(Place::First), Just(Place::Last), Just(Place::Apart)])
            .prop_map(|(size, align, place)| Do::Take { size, align, place }),
        any::<prop::sample::Index>().prop_map(Do::Raise),
        any::<prop::sample::Index>().prop_map(Do::GiveBack),
        (any::<prop::sample::Index>(), 0..40usize).prop_map(|(index, size)| Do::Shrink(index, size)),
    ]
}

proptest! {
    /// Whatever comes and goes: nobody gets what someone else has, nobody is sent away while there is a gap, and at the
    /// end all of it is one piece again.
    #[test]
    fn nothing_is_shared_or_lost(steps in prop::collection::vec(any_do(), 0..60)) {
        let mut shelf = Shelf::<8, APART>::new(START..START + SIZE);
        let mut held: Vec<Range<usize>> = Vec::new();
        for step in steps {
            match step {
                Do::Take { size, align, place } => {
                    let align = 1 << align;
                    let there = Some(&held).filter(|held| held.len() < 8).and_then(|held| find(held, size, align, place));
                    let taken = match place {
                        Place::First => shelf.take(size, align),
                        Place::Last => shelf.take_last(size, align),
                        Place::Apart => shelf.take_apart(size, align),
                    };
                    prop_assert_eq!(taken, there.clone());
                    held.extend(there);
                }
                Do::Raise(index) if !held.is_empty() => {
                    let old = held.swap_remove(index.index(held.len()));
                    let higher = find(&held, old.len(), 1, Place::Last).filter(|_| old.start >= START + APART);
                    let higher = higher.unwrap_or_else(|| old.clone());
                    prop_assert_eq!(shelf.raise(&old, 1), higher.clone());
                    held.push(higher);
                }
                Do::GiveBack(index) if !held.is_empty() => shelf.give_back(&held.swap_remove(index.index(held.len()))),
                Do::Shrink(index, size) if !held.is_empty() => {
                    let index = index.index(held.len());
                    let old = held[index].clone();
                    let smaller = (size <= old.len()).then_some(old.start..old.start + size);
                    prop_assert_eq!(shelf.shrink(&old, size), smaller.clone());
                    held[index] = smaller.unwrap_or(old);
                }
                Do::Raise(_) | Do::GiveBack(_) | Do::Shrink(..) => {}
            }
            if held.len() < 8 {
                let widest = shelf.widest(4);
                prop_assert_eq!(shelf.take(widest + 1, 4), None);
                let all = shelf.take(widest, 4);
                prop_assert!(all.is_some());
                all.iter().for_each(|range| shelf.give_back(range));
            }
            let shared = held.iter().filter(|range| range.start >= START + APART);
            prop_assert_eq!(shelf.free(), SIZE - APART - shared.map(Range::len).sum::<usize>());
        }
        held.iter().for_each(|range| shelf.give_back(range));
        prop_assert_eq!(shelf.take_apart(APART, 1), Some(START..START + APART));
        prop_assert_eq!(shelf.take(SIZE - APART, 1), Some(START + APART..START + SIZE));
    }
}
