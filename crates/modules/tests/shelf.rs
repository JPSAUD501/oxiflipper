// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use oxiflipper_modules::Shelf;
use proptest::prelude::*;

/// It does not start at a multiple of everything.
const START: usize = 1004;
const SIZE: usize = 100;

#[derive(Clone, Debug)]
enum Do {
    Take { size: usize, align: u32 },
    GiveBack(prop::sample::Index),
    Shrink(prop::sample::Index, usize),
}

fn any_do() -> impl Strategy<Value = Do> {
    prop_oneof![
        (0..40usize, 0..5u32).prop_map(|(size, align)| Do::Take { size, align }),
        any::<prop::sample::Index>().prop_map(Do::GiveBack),
        (any::<prop::sample::Index>(), 0..40usize).prop_map(|(index, size)| Do::Shrink(index, size)),
    ]
}

proptest! {
    /// Whatever comes and goes: nobody gets what someone else has, nobody is sent away while there is a gap, and at the
    /// end all of it is one piece again.
    #[test]
    fn nothing_is_shared_or_lost(steps in prop::collection::vec(any_do(), 0..60)) {
        let mut shelf = Shelf::<8>::new(START..START + SIZE);
        let mut held: Vec<Range<usize>> = Vec::new();
        for step in steps {
            match step {
                Do::Take { size, align } => {
                    let align = 1 << align;
                    let is_free = |start: usize| {
                        let wanted = start..start + size;
                        held.iter().all(|other| wanted.end <= other.start || other.end <= wanted.start)
                    };
                    let lowest = (START..=START + SIZE - size).find(|start| start % align == 0 && is_free(*start));
                    let lowest = lowest.filter(|_| held.len() < 8).map(|start| start..start + size);
                    prop_assert_eq!(shelf.take(size, align), lowest.clone());
                    held.extend(lowest);
                }
                Do::GiveBack(index) if !held.is_empty() => shelf.give_back(&held.swap_remove(index.index(held.len()))),
                Do::Shrink(index, size) if !held.is_empty() => {
                    let index = index.index(held.len());
                    let old = held[index].clone();
                    let smaller = (size <= old.len()).then_some(old.start..old.start + size);
                    prop_assert_eq!(shelf.shrink(&old, size), smaller.clone());
                    held[index] = smaller.unwrap_or(old);
                }
                Do::GiveBack(_) | Do::Shrink(..) => {}
            }
            if held.len() < 8 {
                let widest = shelf.widest(4);
                prop_assert_eq!(shelf.take(widest + 1, 4), None);
                let all = shelf.take(widest, 4);
                prop_assert!(all.is_some());
                all.iter().for_each(|range| shelf.give_back(range));
            }
            prop_assert_eq!(shelf.free(), SIZE - held.iter().map(Range::len).sum::<usize>());
        }
        held.iter().for_each(|range| shelf.give_back(range));
        prop_assert_eq!(shelf.take(SIZE, 1), Some(START..START + SIZE));
    }
}
