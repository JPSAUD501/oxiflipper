// SPDX-License-Identifier: GPL-3.0-only

//! RC4. The usual crate is for whoever gives it a whole text at once, and here one byte goes after the other.

use zeroize::Zeroizing;

pub struct Rc4 {
    places: Zeroizing<[u8; 256]>,
    at: u8,
    other: u8,
}

impl Rc4 {
    /// None without a key, or with one that is longer than the places.
    pub fn new(key: &[u8]) -> Option<Self> {
        if !(1..=256).contains(&key.len()) {
            return None;
        }
        let mut places = Zeroizing::new(core::array::from_fn(|at| at as u8));
        let mut other = 0_u8;
        for at in 0..places.len() {
            other = other.wrapping_add(places[at]).wrapping_add(key[at % key.len()]);
            places.swap(at, other.into());
        }
        Some(Self { places, at: 0, other: 0 })
    }

    pub fn next(&mut self) -> u8 {
        self.at = self.at.wrapping_add(1);
        self.other = self.other.wrapping_add(self.places[usize::from(self.at)]);
        self.places.swap(self.at.into(), self.other.into());
        let [one, other] = [self.at, self.other].map(|at| self.places[usize::from(at)]);
        self.places[usize::from(one.wrapping_add(other))]
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rc4::{KeyInit as _, StreamCipher as _};

    proptest! {
        #[test]
        fn any_key_gives_what_the_usual_crate_gives(key in prop::collection::vec(any::<u8>(), 1..=256)) {
            let (mut ours, mut usual) = (super::Rc4::new(&key).expect("it has a key"), [0; 300]);
            rc4::Rc4::new_from_slice(&key).expect("it has a key").apply_keystream(&mut usual);
            prop_assert_eq!([(); 300].map(|()| ours.next()), usual);
        }
    }
}
