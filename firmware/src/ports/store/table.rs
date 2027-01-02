// SPDX-License-Identifier: GPL-3.0-only

//! All that the device keeps on itself, a line for each value: its name, how its bytes are meant, and the most that there
//! can be of them. A later firmware finds a value by its number, so a line never changes that, and it gets a new version
//! when its bytes mean something else. Whoever reads it can still take older ones: "version 2 or 1".
//!
//! What lies there is not locked: whoever reads the flash of the device reads the passcode, the pairings and the
//! secret of the apps.

use oxiflipper_bluetooth::Pairings;
use oxiflipper_catalog::Options;
use oxiflipper_kept::{Key, Store};
use oxiflipper_sandbox::{Secret, Tally};
use oxiflipper_second_core::{Book, LeftOn, Roster, Shelf};

use crate::flash::KeptPages;

/// What the values that wait to be written have together, in bytes. Somebody who pairs changes a book, the list and the
/// sums at once, and that has room beside some small ones. The settings have room beside all but the books and the list,
/// and wait for those a moment.
pub const HELD: usize = 2708;
/// What a later firmware can add without that this one has no room for its own values anymore.
const LEFT_FOR_LATER: usize = 512;

/// A value that is kept.
#[derive(Clone, Copy)]
pub struct Item {
    pub key: Key,
    /// For whoever asks for it from elsewhere.
    pub name: &'static str,
    pub version: u8,
    /// The oldest version that whoever reads it takes, which can be longer than one of today.
    pub oldest: u8,
}

macro_rules! table {
    ($($(#[$about:meta])* $number:literal $item:ident: $name:expr, version $version:literal $(or $oldest:literal)?, up to $limit:expr $(, $twice:ident)?;)+) => {
        $($(#[$about])* pub const $item: Item = item($number, $name, &[$version $(, $oldest)?], $limit)$(.$twice())?;)+
        pub const ALL: [Item; [$($number),+].len()] = [$($item),+];
    };
}

table! {
    /// What the person set, one value for the shell and all areas, with a record for each that is not as usual. The alarms
    /// are in it too. Its limit is what all of them take when each has its longest value.
    1 SETTINGS: oxiflipper_choices::NAME, version 2 or 1, up to oxiflipper_choices::longest::<Options>();
    /// The passcode, how many wrong ones there were in a row, whether the device was locked, and whether everything is
    /// being deleted. Every store begins with it, so one without it lost it.
    2 LOCK: "lock", version 1, up to 32, twice;
    /// The programs that the person let in: for each of eight its name, its secret and when it was here last.
    3 PROGRAMS: "programs", version 1, up to 480;
    /// The phones that know the device, as in upstream's `.bt.keys`.
    4 PHONES: Book::Phones.name(), version 1, up to Pairings::LONGEST;
    /// Those that know it as a remote, as in upstream's `.bt_hid.keys`.
    5 REMOTE: Book::Remote.name(), version 1, up to Pairings::LONGEST;
    /// And those that scripts typed on.
    6 SCRIPTS: Book::Scripts.name(), version 1, up to Pairings::LONGEST;
    /// Who is in these three books, and when each was here last.
    7 KNOWN: Roster::NAME, version 1, up to Roster::LONGEST;
    /// By what the files of the three books on the card are known again.
    8 CARD: Shelf::SUMS, version 1, up to Shelf::LONGEST;
    /// The devices that know an app, as a device of its own, for each app by its folder.
    9 APPS: Shelf::APPS, version 1, up to Shelf::LONGEST_APPS;
    /// The beacon by which the person finds the device: its finder tag, and whether they left it on.
    10 BEACON: LeftOn::NAME, version 2, up to LeftOn::LONGEST;
    /// The first keys of the file of that tag, when it has several.
    11 BEACON_KEYS: LeftOn::KEYS_NAME, version 1, up to LeftOn::KEYS_LONGEST;
    /// How often the security key signed. A site refuses a number that it saw before.
    12 LOGINS: "logins", version 1, up to 16;
    /// What each app gets a key of its own from, and what seals the list of what the person let them do. When it changes, no
    /// app reads what it locked before.
    13 APP_SECRET: "app-secret", version 1, up to Secret::LENGTH;
    /// How often the lists of what the person let the apps do were written, so that an older one does not count.
    14 MODS: Tally::NAME, version 1, up to Tally::LENGTH;
}

impl Item {
    /// See [`Key::twice`].
    const fn twice(self) -> Self {
        Self { key: self.key.twice(), ..self }
    }
}

const fn item(number: u8, name: &'static str, versions: &[u8], limit: usize) -> Item {
    match Key::new(number, limit) {
        Some(key) => Item { key, name, version: versions[0], oldest: versions[versions.len() - 1] },
        None => panic!("no value has such a number, or is so long"),
    }
}

const _: () = assert!(held(&[PHONES, KNOWN, CARD, BEACON]) <= HELD);
/// See [`HELD`].
const _: () = assert!(
    held(&[SETTINGS, LOCK, PROGRAMS, CARD, BEACON, LOGINS, APP_SECRET, MODS]) <= HELD,
    "there are more settings than can wait to be written",
);

/// What these take while they wait, each with its version and with what comes before it.
const fn held(items: &[Item]) -> usize {
    let (mut held, mut at) = (0, 0);
    while at < items.len() {
        held += 4 + 1 + items[at].key.limit as usize;
        at += 1;
    }
    held
}

/// The numbers and the names have to differ, and everything has to fit even when each is as long as it can be, beside one
/// that is written in the place of the one before.
const _: () = {
    let (mut keys, mut longest) = ([ALL[0].key; ALL.len()], 0);
    let mut at = 0;
    while at < ALL.len() {
        keys[at] = ALL[at].key;
        assert!(held(&[ALL[at]]) <= HELD, "a value is longer than what can wait");
        if keys[at].room() > longest {
            longest = keys[at].room();
        }
        let mut before = 0;
        while before < at {
            assert!(keys[before].number != keys[at].number, "two values have one number");
            assert!(!is_same(ALL[before].name, ALL[at].name), "two values have one name");
            before += 1;
        }
        at += 1;
    }
    let all = Key::rooms(&keys) + LEFT_FOR_LATER + longest;
    assert!(all <= Store::room::<KeptPages>(), "the store has no room for all of them");
};

const fn is_same(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}
