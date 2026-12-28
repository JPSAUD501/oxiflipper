// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Beacon, LONGEST};
use oxiflipper_findmy::{Battery, Network, PublicKey, Seconds, Strength, Tag};
use oxiflipper_ports::{
    Store, Unkept,
    finding::{Finds, How, KEYS, KeyRecord, Owner},
};
use oxiflipper_storage::Stamp;

const VERSION: u8 = 2;
/// The version, the switches, the time and the strength, how many keys there are, the sum of the card, the network and the
/// address. The data comes after them.
const START: usize = 1 + 1 + 1 + 1 + 4 + 4 + 1 + 6;
const IS_ON: u8 = 1;
const IS_AHEAD: u8 = 2;
const SHOWS_ADDRESS: u8 = 4;
const HAS_CARD: u8 = 8;
/// In the place of the number of a network, when there is no tag.
const NO_TAG: u8 = u8::MAX;

/// Of the keys.
const KEYS_VERSION: u8 = 1;
const KEY: usize = 28;
/// How long each key of several is used.
const TURN_MINUTES: u8 = 15;

/// The beacon by which the person finds the device, with all that it takes to go on: the tag, whose it is, and in a value of
/// its own the first keys of a file that has several. It is kept on the device, so it comes back with nothing else there.
#[derive(Clone, Debug, Default)]
pub struct LeftOn {
    finds: Finds,
    /// Which of the keys is in use, once one was looked for.
    turn: Option<u32>,
    /// The store does not have it as it is.
    is_new: bool,
}

/// A key that the store has no room for, so the card has to say it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OnCard {
    /// Where its [`KeyRecord`] is in the file of them.
    pub at: u64,
    first: PublicKey,
}

impl LeftOn {
    /// What it is kept under in the store.
    pub const NAME: &str = "bluetooth.beacon";
    /// The most bytes that are kept.
    pub const LONGEST: usize = START + LONGEST;
    /// And the keys, one after another.
    pub const KEYS_NAME: &str = "bluetooth.beacon.keys";
    pub const KEYS_LONGEST: usize = 1 + KEYS * KEY;

    /// After a start, with what was kept.
    pub fn read(store: &dyn Store) -> Self {
        let mut bytes = [0; Self::LONGEST];
        let mut length = 0;
        store.show(Self::NAME, &mut |piece| {
            let room = bytes.get_mut(length..).unwrap_or_default();
            length += room.iter_mut().zip(piece).map(|(to, from)| *to = *from).count();
        });
        let finds = bytes.get(..length).and_then(read).unwrap_or_default();
        Self { finds, turn: None, is_new: false }
    }

    pub const fn finds(&self) -> &Finds {
        &self.finds
    }

    /// What goes out now, or should.
    pub fn beacon(&self, battery: Battery) -> Option<Beacon> {
        self.finds.owner.as_ref()?;
        self.finds.tag?.beacon(self.finds.how.every, self.finds.how.strength, battery)
    }

    pub fn set(&mut self, how: How) {
        if how != self.finds.how {
            self.finds.how = how;
            self.is_other();
        }
    }

    /// Something is another way than on the card.
    const fn is_other(&mut self) {
        (self.finds.is_ahead, self.is_new) = (true, true);
    }

    fn switch(&mut self, is_on: bool) {
        if self.finds.is_on != is_on {
            self.finds.is_on = is_on;
            self.is_other();
        }
    }

    /// What the person has on stays theirs. A program's is not kept, because it ends with a restart.
    pub fn begin(&mut self, owner: Owner) {
        if self.finds.owner == Some(Owner::Person) {
            return;
        }
        if owner == Owner::Person {
            self.switch(true);
        }
        self.finds.owner = Some(owner);
    }

    /// While the device turns off, the switch is still on and nothing goes out any more: then what was kept stays.
    pub fn end(&mut self, comes_back: bool) {
        self.finds.owner = None;
        if !comes_back {
            self.switch(false);
        }
    }

    pub fn replace(&mut self, tag: Tag, keys: u32, card: u32) {
        (self.finds.tag, self.finds.keys, self.turn) = (Some(tag), keys.max(1), None);
        self.is_new = true;
        self.agrees(card);
    }

    pub fn agrees(&mut self, card: u32) {
        self.is_new |= self.finds.is_ahead || self.finds.card != Some(card);
        (self.finds.is_ahead, self.finds.card) = (false, Some(card));
    }

    pub fn keep_keys(store: &dyn Store, keys: &[PublicKey]) -> Result<(), Unkept> {
        let mut bytes = [KEYS_VERSION].into_iter().chain(keys.iter().flat_map(|key| key.0));
        store.keep(Self::KEYS_NAME, &mut |room| fill(room, &mut bytes))
    }

    /// Of a tag with several keys, goes on to the one whose turn it is. When the store does not have that one, it goes
    /// round those that it has, and says where the card has the right one.
    pub fn go_on(&mut self, store: &dyn Store, date: Stamp) -> Option<OnCard> {
        let turn = turn_of(date).checked_rem(self.finds.keys).filter(|_| self.finds.keys > 1)?;
        if self.turn == Some(turn) {
            return None;
        }
        let (mut kept, first, mut key) = kept_key(store, turn);
        let is_on_card = turn >= kept;
        if is_on_card && kept > 0 {
            (kept, _, key) = kept_key(store, turn % kept);
        }
        if kept > 0 {
            self.finds.tag = Some(Tag::of_key(&key));
        }
        self.turn = Some(turn);
        is_on_card.then(|| OnCard { at: u64::from(turn) * KeyRecord::LENGTH as u64, first })
    }

    /// What the card has there. When it is of another file, it changes nothing.
    pub fn take(&mut self, place: OnCard, record: &[u8; KeyRecord::LENGTH]) {
        if let Some(key) = KeyRecord::key(record, &place.first) {
            self.finds.tag = Some(Tag::of_key(&key));
        }
    }

    /// Writes it when something changed. After an error the next call tries again.
    pub fn keep(&mut self, store: &dyn Store) -> Result<(), Unkept> {
        if self.is_new {
            let mut bytes = bytes(&self.finds);
            store.keep(Self::NAME, &mut |room| fill(room, &mut bytes))?;
            self.is_new = false;
        }
        Ok(())
    }
}

fn fill(room: &mut [u8], bytes: &mut impl Iterator<Item = u8>) -> usize {
    room.iter_mut().zip(bytes).map(|(to, from)| *to = from).count()
}

/// How many keys there are, the first one, and the one after so many others.
fn kept_key(store: &dyn Store, after: u32) -> (u32, PublicKey, PublicKey) {
    let (mut first, mut key) = (PublicKey([0; KEY]), PublicKey([0; KEY]));
    let after = after as usize;
    let mut at = 0;
    store.show(LeftOn::KEYS_NAME, &mut |piece| {
        for byte in piece {
            // Before the keys comes the version. None is there of a version that is not known.
            if let Some(at) = usize::checked_sub(at, 1) {
                let to = [&mut first, &mut key].into_iter().zip([0, after]);
                for (key, _) in to.filter(|(_, after)| *after == at / KEY) {
                    key.0[at % KEY] = *byte;
                }
            } else if *byte != KEYS_VERSION {
                return;
            }
            at += 1;
        }
    });
    (u32::try_from(at / KEY).unwrap_or(0), first, key)
}

/// Which turn of a quarter of an hour it is. A day has 96 of them, and here it has 97: with 24 keys each would otherwise
/// have the same hours every day, and whoever stands on the way to work would hear the same one again and again.
fn turn_of(date: Stamp) -> u32 {
    let days = (u32::from(date.year) * 12 + u32::from(date.month)) * 31 + u32::from(date.day);
    days * 97 + u32::from(date.hour) * 4 + u32::from(date.minute / TURN_MINUTES)
}

fn bytes(finds: &Finds) -> impl Iterator<Item = u8> {
    let switches = [
        (finds.is_on, IS_ON),
        (finds.is_ahead, IS_AHEAD),
        (finds.how.shows_address, SHOWS_ADDRESS),
        (finds.card.is_some(), HAS_CARD),
    ];
    let switches = switches.into_iter().filter(|(is_so, _)| *is_so).fold(0, |all, (_, one)| all | one);
    let numbers = [finds.keys, finds.card.unwrap_or(0)].into_iter().flat_map(u32::to_le_bytes);
    let network = finds.tag.map_or(NO_TAG, |tag| tag.network() as u8);
    let address = finds.tag.map_or([0; 6], |tag| tag.address().0);
    let data = finds.tag.iter().flat_map(|tag| tag.data().iter().copied());
    [VERSION, switches, finds.how.every.get(), finds.how.strength.get()]
        .into_iter()
        .chain(numbers)
        .chain([network])
        .chain(address)
        .chain(data)
}

fn read(bytes: &[u8]) -> Option<Finds> {
    let (start, data) = bytes.split_first_chunk::<START>()?;
    let [VERSION, switches, every, strength, k0, k1, k2, k3, c0, c1, c2, c3, network, a, b, c, d, e, f] = *start else {
        return None;
    };
    let has = |switch| switches & switch != 0;
    let tag = Network::of_number(network.into())
        .and_then(|network| Tag::kept(network, Address([a, b, c, d, e, f]), data).ok());
    Some(Finds {
        tag,
        keys: u32::from_le_bytes([k0, k1, k2, k3]),
        how: How {
            every: Seconds::new(every.into()).unwrap_or_default(),
            strength: Strength::new(strength.into()).unwrap_or_default(),
            shows_address: has(SHOWS_ADDRESS),
        },
        owner: has(IS_ON).then_some(Owner::Person),
        is_on: has(IS_ON),
        card: has(HAS_CARD).then(|| u32::from_le_bytes([c0, c1, c2, c3])),
        is_ahead: has(IS_AHEAD),
    })
}
