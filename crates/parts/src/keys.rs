// SPDX-License-Identifier: GPL-3.0-only

//! What the contacts of the keys mean.

use oxiflipper_design::Key;

/// A contact bounces for less than this, so a level read twice in a row is real. In milliseconds.
pub const BOUNCE: u32 = 10;

/// In the order of the bits of [`Closed`].
pub const KEYS: [Key; 6] = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok, Key::Back];

/// One bit for each of [`KEYS`], set while its contact is closed.
pub type Closed = u8;

#[derive(Default)]
pub struct Contacts {
    last: Closed,
    down: Closed,
}

impl Contacts {
    /// Takes them as they are now, and has to wait [`BOUNCE`] for the next time. Gives the key that changed, and whether
    /// it is down. When more than one did, each comes at a time of its own, so that the picture is drawn in between.
    pub fn read(&mut self, closed: Closed) -> Option<(Key, bool)> {
        let changed = (closed ^ self.down) & !(closed ^ self.last);
        self.last = closed;
        let index = changed.trailing_zeros() as usize;
        let key = *KEYS.get(index)?;
        self.down ^= 1 << index;
        Some((key, self.down & (1 << index) != 0))
    }

    /// No key is down, and none is on its way. Only a contact that closes can change that.
    pub fn is_at_rest(&self) -> bool {
        self.last | self.down == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Closed = 1 << 0;
    const BACK: Closed = 1 << 5;

    #[test]
    fn a_bounce_is_not_a_key() {
        let mut contacts = Contacts::default();
        let mut read = |closed| contacts.read(closed);
        assert_eq!([UP, 0, UP, 0, 0].map(&mut read), [None; 5]);
        assert_eq!([UP, UP].map(&mut read), [None, Some((Key::Up, true))]);
        assert_eq!([0, UP, UP].map(&mut read), [None; 3]);
        assert_eq!([0, 0].map(&mut read), [None, Some((Key::Up, false))]);
    }

    #[test]
    fn two_at_once_come_one_after_the_other() {
        let mut contacts = Contacts::default();
        let read = [UP | BACK; 4].map(|closed| contacts.read(closed));
        assert_eq!(read, [None, Some((Key::Up, true)), Some((Key::Back, true)), None]);
    }

    /// Whoever waits for a contact to close would never hear of a key that opens.
    #[test]
    fn it_only_rests_when_every_key_is_known_to_be_up() {
        let mut contacts = Contacts::default();
        let rests = [0, BACK, BACK, 0, 0].map(|closed| {
            contacts.read(closed);
            contacts.is_at_rest()
        });
        assert_eq!(rests, [true, false, false, false, true]);
    }
}
