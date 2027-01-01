// SPDX-License-Identifier: GPL-3.0-only

//! The secret of a device from its first start to the day it is given away, and who gets which key inside the chip.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll};

use oxiflipper_kit::{Block, Crypt, NoKey};
use oxiflipper_ports::{Cipher, How, Keys, NoCipher, Pool, Unkept};
use oxiflipper_pretend::run;
use oxiflipper_sandbox::{Allowed, Kept, Secret, Slots, Unmade, Vault, make_secret, own_key};

/// The memory inside the device, which writes only when the test says so.
#[derive(Default)]
struct Memory {
    written: Cell<Option<[u8; 32]>>,
    waits: Cell<Option<[u8; 32]>>,
    is_full: Cell<bool>,
}

impl Memory {
    fn write(&self) {
        self.written.set(self.waits.take().or(self.written.get()));
    }
}

impl Vault for Memory {
    fn look(&self) -> Kept {
        match (self.waits.get(), self.written.get()) {
            (Some(_), _) => Kept::Later,
            (None, Some(mut bytes)) => Kept::Safe(Secret::take(&mut bytes).expect("it is whole")),
            (None, None) => Kept::Nothing,
        }
    }

    fn keep(&self, secret: &[u8; 32]) -> Result<(), Unkept> {
        if self.is_full.get() {
            return Err(Unkept::Never);
        }
        self.waits.set(Some(*secret));
        Ok(())
    }
}

/// An app that a person allowed, by a number for this file and one for the first that they allowed.
fn app(file: u8, first: u8) -> Allowed {
    let mut bytes = [0; Allowed::LENGTH];
    bytes[..32].fill(file);
    bytes[32..64].fill(first);
    Allowed::from_bytes(&bytes).expect("no rights are rights")
}

#[test]
fn a_device_has_no_key_before_it_can_keep_a_good_one() {
    let (memory, pool, app) = (Memory::default(), Pool::new(), app(1, 1));
    pool.add(&[7; 31]);
    assert_eq!(make_secret(&memory, &pool), Err(Unmade::NoNumbers));
    assert_eq!(own_key(&memory, &app), Err(NoKey::Silent));
    pool.add(&[7; 33]);
    memory.is_full.set(true);
    assert_eq!(make_secret(&memory, &pool), Err(Unmade::NoRoom));
    assert_eq!(own_key(&memory, &app), Err(NoKey::Silent));
    memory.is_full.set(false);
    assert_eq!(make_secret(&memory, &pool), Ok(()));
    assert_eq!(own_key(&memory, &app), Err(NoKey::Silent), "a battery that comes out now takes it along");
    memory.write();
    assert!(own_key(&memory, &app).is_ok());
}

#[test]
fn a_secret_stays_until_all_is_deleted() {
    let (memory, pool, app) = (Memory::default(), Pool::new(), app(1, 1));
    let bytes: Vec<u8> = (0..128).collect();
    pool.add(&bytes);
    let mut keys = Vec::new();
    for _ in 0..2 {
        assert_eq!(make_secret(&memory, &pool), Ok(()));
        // A second one before the first is written would lose what nobody has locked yet, and after it everything.
        assert_eq!(make_secret(&memory, &pool), Ok(()));
        memory.write();
        let key = own_key(&memory, &app).expect("it is written");
        assert_eq!(make_secret(&memory, &pool), Ok(()));
        memory.write();
        assert_eq!(own_key(&memory, &app), Ok(key));
        keys.push(key);
        memory.written.set(None);
    }
    assert_ne!(keys[0], keys[1]);
}

/// Says which slots it was asked for, and has a key only in 12.
#[derive(Default)]
struct Chip(RefCell<Vec<u8>>);

impl Cipher for Chip {
    fn poll_work(&self, _: &mut Context<'_>, how: How, _: &mut [[u8; 16]]) -> Poll<Result<(), NoCipher>> {
        self.0.borrow_mut().push(how.slot.number());
        Poll::Ready(match how.slot.number() {
            12 => Ok(()),
            100 => Err(NoCipher::Silent),
            _ => Err(NoCipher::NoKey),
        })
    }

    fn give_up(&self) {}
}

#[test]
fn no_app_gets_to_the_keys_that_came_with_the_device() {
    let chip = Chip::default();
    let mut keys = Keys::new(&chip);
    let mut work = |slot| run(keys.work(slot, Crypt::Decrypt, &Block::default(), &mut [Block::default()]));
    for slot in (0..12).chain(101..=255) {
        assert_eq!(work(slot), Err(NoKey::Empty), "{slot}");
    }
    assert_eq!([12, 13, 100].map(work), [Ok(()), Err(NoKey::Empty), Err(NoKey::Silent)]);
    assert_eq!(chip.0.take(), [12, 13, 100]);
}
