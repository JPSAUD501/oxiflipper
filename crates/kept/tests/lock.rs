// SPDX-License-Identifier: GPL-3.0-only

//! The record of the lock, as the firmware keeps it: the power goes at every write, and every place is damaged. A device
//! with a passcode is locked after that, or says that it was deleted.

use oxiflipper_kept::{First, Key, PAGE, Pages, Store, Unusable};
use oxiflipper_rescue::finish;
use oxiflipper_ui::{Code, Erase, Erased, LockRecord};

mod flash;

use flash::{Cut, Flash, PIECES};

/// Two halves of three pages, as the device has them.
type Chip = Flash<6>;

const SETTINGS: &str = "settings";

fn lock() -> Key<'static> {
    Key::new("lock", 32).expect("a key").twice()
}

fn settings() -> Key<'static> {
    Key::new(SETTINGS, 2048).expect("a key")
}

#[derive(Clone, Copy, Debug)]
enum Deed {
    Lock(Record),
    /// So many bytes of this.
    Settings(u8, usize),
    Reset(Erased),
}

/// What a start finds.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Found {
    lock: Result<Record, Unusable>,
    settings: Option<Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Record(LockRecord);

impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let LockRecord { code, wrong, is_locked, erase } = self.0;
        let steps = code.map(|code| code.count());
        write!(f, "{steps:?} steps, {wrong} wrong, locked: {is_locked}, erase: {erase:?}")
    }
}

const RESET: &[u8] = b"as after a reset";

impl Deed {
    /// What the store of the firmware does with each.
    fn run(self, flash: &mut Chip) {
        let new = LockRecord::default().to_bytes();
        let mut store = match Store::open(flash) {
            Some(store) => store,
            None => {
                let Ok(store) = finish(Store::begin(flash, First { key: lock(), version: 1, value: &new })) else {
                    return;
                };
                store
            }
        };
        _ = match self {
            Self::Lock(Record(record)) => finish(store.keep(flash, &lock(), 1, &record.to_bytes()[..])),
            Self::Settings(byte, length) => finish(store.keep(flash, &settings(), 1, &vec![byte; length][..])),
            Self::Reset(erased) => {
                let lock = First { key: lock(), version: 1, value: &over(erased).to_bytes() };
                let settings = First { key: settings(), version: 1, value: RESET };
                finish(store.begin_again(flash, &[lock, settings]))
            }
        };
    }

    fn on(self, before: &Found) -> Found {
        match self {
            Self::Lock(record) => Found { lock: Ok(record), ..before.clone() },
            Self::Settings(byte, length) => Found { settings: Some(vec![byte; length]), ..before.clone() },
            Self::Reset(erased) => Found { lock: Ok(Record(over(erased))), settings: Some(RESET.to_vec()) },
        }
    }
}

fn over(erased: Erased) -> LockRecord {
    LockRecord { erase: Erase::Over(erased), ..LockRecord::default() }
}

/// The device starts: it ends what a cut left, finds the record, and keeps it again.
fn start(flash: &mut Chip) -> Found {
    let new = Found { lock: Ok(Record(LockRecord::default())), settings: None };
    let Some(mut store) = Store::open(flash) else { return new };
    _ = finish(store.tidy(flash));
    let lock_found = store.insist(flash, &lock(), 1, LockRecord::SIZE).map(|value| {
        let mut bytes = [0; LockRecord::SIZE];
        value.read(flash, 0, &mut bytes).expect("it was read before");
        Record(LockRecord::from_bytes(&bytes).unwrap_or_else(|_| panic!("a record")))
    });
    let settings = store.find(flash, &settings()).map(|value| {
        let mut bytes = vec![0; value.len()];
        value.read(flash, 0, &mut bytes).expect("it was read before");
        bytes
    });
    if let Ok(Record(record)) = lock_found {
        _ = finish(store.keep(flash, &lock(), 1, &record.to_bytes()[..]));
    }
    Found { lock: lock_found, settings }
}

fn deeds() -> Vec<Deed> {
    use oxiflipper_design::Key::{Down, Left, Ok, Up};
    let code = |keys: &[_]| Code::new(keys);
    let (one, other) = (code(&[Up, Up, Left, Ok]), code(&[Down; 6]));
    let is = |code, wrong, is_locked| Deed::Lock(Record(LockRecord { code, wrong, is_locked, erase: Erase::No }));
    let mut deeds = vec![
        // Somebody else keeps something before the lock does.
        Deed::Settings(1, 40),
        is(None, 0, false),
        is(one, 0, false),
        is(one, 0, true),
        is(one, 1, true),
        is(one, 2, true),
        Deed::Reset(Erased::Settings),
        is(None, 0, false),
        is(one, 0, true),
    ];
    // Until it goes to the other half, and back.
    deeds.extend((0..14).map(|at| Deed::Settings(at, 2000 + usize::from(at))));
    deeds.extend([is(other, 0, true), is(None, 0, false), Deed::Settings(3, 9), is(other, 9, true)]);
    deeds.extend([Deed::Reset(Erased::AllButCard), Deed::Reset(Erased::All), is(one, 0, true)]);
    deeds
}

#[test]
fn a_cut_leaves_the_device_as_it_was_or_deleted_and_never_locked_for_good() {
    let mut flash = Chip::new();
    let mut before = start(&mut flash);
    for (at, deed) in deeds().into_iter().enumerate() {
        let after = deed.on(&before);
        let mut whole = flash.clone();
        (whole.writes, whole.erased) = (0, [0; Chip::COUNT]);
        deed.run(&mut whole);
        // Most of the long ones only fill the half, and those that go to the other one take long enough with one cut.
        let is_long = whole.writes > 100;
        if is_long && whole.erased == [0; Chip::COUNT] {
            (flash, before) = (whole, after);
            continue;
        }
        for (cut, writes) in Cut::ALL.into_iter().flat_map(|cut| (0..whole.writes).map(move |writes| (cut, writes))) {
            let place = format!("{at} {deed:?}, {cut:?} at {writes}");
            let mut other = flash.clone();
            (other.left, other.cut) = (Some(writes), cut);
            deed.run(&mut other);
            assert!(other.is_gone, "{place}");
            other.restart();
            let is_new = Store::open(&other).is_none();

            // It goes again at any moment of the start after that. Before a store began, a new device is all there is.
            let mut later = other.clone();
            later.writes = 0;
            let found = start(&mut later);
            assert!(found == before || found == after, "{place}: {found:?}");
            assert!(!is_new || before.settings.is_none(), "{place}");
            let moments = if is_long { 0 } else { later.writes };
            for (again, moment) in Cut::ALL.into_iter().flat_map(|cut| (0..moments).map(move |at| (cut, at))) {
                let mut other = other.clone();
                (other.left, other.cut) = (Some(moment), again);
                start(&mut other);
                other.restart();
                let there = start(&mut other);
                assert!(there == before || there == after, "{place}, then {again:?} at {moment}: {there:?}");
                other.fade();
                let there = start(&mut other);
                assert!(there == before || there == after, "{place}, then {again:?} at {moment}, and later: {there:?}");
            }
            later.fade();
            let there = start(&mut later);
            assert!(there == before || there == after, "{place}, and later: {there:?}");
            // The start keeps the record of the lock again. The settings are as they were, at worst.
            assert_eq!(there.lock, found.lock, "{place}, and later");
            deed.run(&mut later);
            assert_eq!(start(&mut later), after, "{place}, and once more");
        }
        flash = whole;
        assert_eq!(start(&mut flash), after, "{at} {deed:?}");
        before = after;
    }
}

/// A place that was right and is not anymore.
#[test]
fn a_store_that_is_damaged_never_opens_a_locked_device() {
    let mut flash = Chip::new();
    start(&mut flash);
    for (at, deed) in deeds().into_iter().enumerate() {
        deed.run(&mut flash);
        let there = start(&mut flash);
        let (Deed::Lock(_), Ok(Record(LockRecord { code: Some(code), .. }))) = (deed, there.lock) else { continue };
        let is_written = |piece: &usize| flash.bytes[piece * 8..piece * 8 + 8] != [0xff; 8];
        let written = (0..PIECES * Chip::COUNT).filter(is_written);
        // Behind the long ones it is the same, a thousand times.
        if written.clone().count() > 200 {
            continue;
        }
        // One after the other, and both numbers of a half at once.
        let both = [0, Chip::COUNT / 2 * PIECES].map(|first| vec![first, first + 1]);
        let is_alone = (0..2).filter(|half| {
            let from = half * Chip::COUNT / 2 * PAGE;
            flash.bytes[from..from + Chip::COUNT / 2 * PAGE].iter().any(|byte| *byte != 0xff)
        });
        let both = both.into_iter().filter(|_| is_alone.clone().count() == 1);
        for places in written.map(|piece| vec![piece]).chain(both) {
            for is_torn in [true, false] {
                let mut other = flash.clone();
                for piece in &places {
                    if is_torn {
                        other.torn.insert(*piece);
                    } else {
                        other.bytes[piece * 8 + 5] ^= 4;
                    }
                }
                for _ in 0..2 {
                    let found = start(&mut other).lock;
                    let is_right = match found {
                        Ok(Record(record)) => record.code == Some(code),
                        Err(why) => why == Unusable::Lost,
                    };
                    assert!(is_right, "{at} {deed:?}, {places:?} torn: {is_torn}: {found:?}");
                }
            }
        }
    }
}

/// What the person had is not in the flash anymore, wherever the power went on the way.
#[test]
fn nothing_is_left_of_what_was_deleted() {
    let mut flash = Chip::new();
    Deed::Settings(0xa7, 900).run(&mut flash);
    for cut in Cut::ALL {
        for writes in 0.. {
            let mut other = flash.clone();
            (other.left, other.cut) = (Some(writes), cut);
            Deed::Reset(Erased::All).run(&mut other);
            let is_over = !other.is_gone;
            other.restart();
            if start(&mut other).settings.as_deref() == Some(RESET) {
                let left = other.bytes.windows(8).any(|bytes| bytes == [0xa7; 8]);
                assert!(!left, "{cut:?} at {writes}");
            }
            if is_over {
                break;
            }
        }
    }
}
