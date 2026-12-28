// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use oxiflipper_modules::Shelf;
use proptest::prelude::*;

/// It does not start at a multiple of everything.
const START: usize = 1004;
const SIZE: usize = 100;

#[derive(Clone, Debug)]
enum Do {
    Take { size: usize, align: u32, is_last: bool },
    GiveBack(prop::sample::Index),
    Shrink(prop::sample::Index, usize),
}

fn any_do() -> impl Strategy<Value = Do> {
    prop_oneof![
        (0..40usize, 0..5u32, any::<bool>()).prop_map(|(size, align, is_last)| Do::Take { size, align, is_last }),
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
                Do::Take { size, align, is_last } => {
                    let align = 1 << align;
                    let is_free = |start: &usize| {
                        let wanted = *start..start + size;
                        held.iter().all(|other| wanted.end <= other.start || other.end <= wanted.start)
                    };
                    let mut places = (START..=START + SIZE - size).filter(|start| start % align == 0 && is_free(start));
                    let place = if is_last { places.next_back() } else { places.next() };
                    let place = place.filter(|_| held.len() < 8).map(|start| start..start + size);
                    let taken = if is_last { shelf.take_last(size, align) } else { shelf.take(size, align) };
                    prop_assert_eq!(taken, place.clone());
                    held.extend(place);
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
