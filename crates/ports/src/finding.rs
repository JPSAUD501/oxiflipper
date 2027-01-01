// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_findmy::{PublicKey, Seconds, Strength, Tag};
use oxiflipper_stays::Stays;

use crate::{Holder, LastingYes, Silent, Unkept};

/// How many keys of a file the device keeps on itself. While there is a card it goes through all that the file has, and
/// without one it goes round these, each for a quarter of an hour. The store has no room for more beside the longest settings
/// of all areas.
pub const KEYS: usize = 12;

/// The beacon by which the person finds the device. It goes on with no screen, behind the lock, after a restart and without
/// a card, so the device keeps all that it takes, and goes on to the next key and to another level of the battery by
/// itself. Files are not its business: whoever reads them gives it what was in them.
pub trait Finding {
    fn finds(&self) -> Finds;

    /// Why nothing goes out, whether it is on or not.
    fn silent(&self) -> Option<Silent>;

    /// These count at once.
    fn set(&self, how: How);

    /// Sends from now on, for the person until somebody turns it off or for a program until it lets go. What the person has
    /// on stays theirs.
    fn begin(&self, owner: Owner, yes: &LastingYes);

    /// Nobody wants it any more. While the device turns off `comes_back` is true: then the switch of the person is still on.
    fn end(&self, comes_back: bool);

    /// The first keys of a file that has more than one, up to [`KEYS`]. They count from the next [`Finding::replace`] on.
    fn keep_keys(&self, keys: &[PublicKey]) -> Result<(), Unkept>;

    /// Puts this one in the place of the one that is there. `keys` is how many its file has, and `card` is as in
    /// [`Finding::agrees`].
    fn replace(&self, tag: Tag, keys: u32, card: u32);

    /// The card has all of this now. `card` is the sum of what is there, by which it is known again.
    fn agrees(&self, card: u32);
}

/// What the device knows of it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Finds {
    /// The one that is sent, or would be.
    pub tag: Option<Tag>,
    /// How many keys it goes through.
    pub keys: u32,
    pub how: How,
    /// Whose beacon it is, when it is on.
    pub owner: Option<Owner>,
    /// The switch of the person, who may have it on while nobody sends: the device is turning off.
    pub is_on: bool,
    /// What the card had when both agreed last. There is none before the first card.
    pub card: Option<u32>,
    /// Since then something is another way here.
    pub is_ahead: bool,
}

/// What a person sets of it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct How {
    pub every: Seconds,
    pub strength: Strength,
    pub shows_address: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Owner {
    /// It is on until somebody turns it off.
    Person,
    /// This program borrowed it, and it ends with its link.
    Agent(Holder),
}

/// The keys of a file with more than [`KEYS`], one after another and each as long as the others, so that the device finds
/// the one whose turn it is without reading all of them. Whoever read the file writes it.
pub struct KeyRecord;

impl KeyRecord {
    pub const FILE: &str = "keys.bin";
    pub const LENGTH: usize = 32;

    /// `first` is the first key of the file, which says that a record is of that one.
    pub fn of(key: &PublicKey, first: &PublicKey) -> [u8; Self::LENGTH] {
        let mut record = [0; Self::LENGTH];
        let [a, b, c, d, ..] = first.0;
        record[..28].copy_from_slice(&key.0);
        record[28..].copy_from_slice(&[a, b, c, d]);
        record
    }

    pub fn key(record: &[u8; Self::LENGTH], first: &PublicKey) -> Option<PublicKey> {
        let (key, sign) = record.split_first_chunk::<28>()?;
        first.0.starts_with(sign).then_some(PublicKey(*key))
    }
}
