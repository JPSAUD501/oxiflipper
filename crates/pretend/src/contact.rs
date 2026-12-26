// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::convert::Infallible;
use std::future::poll_fn;
use std::mem;
use std::rc::Rc;
use std::task::Poll;

use oxiflipper_ports::{self as ports, Answering, Late, Permit, WakerSlot, contact::Pull};
use oxiflipper_signal::Pulse;

use crate::{Clock, Ear};

/// The pins for a contact key, with whatever is held to them. It does one thing at a time, and each begins by ending the
/// one before. All of it takes its time.
#[derive(Clone)]
pub struct Contact {
    /// Hears the keys that talk by themselves.
    pub ear: Ear,
    clock: Clock,
    wire: Rc<RefCell<Wire>>,
}

type Key = Rc<RefCell<dyn Answering>>;
/// Asks the key that the device is. It has what pulls the wire once.
type Reader = Box<dyn FnOnce(&mut dyn FnMut(Pull) -> bool)>;

#[derive(Default)]
struct Wire {
    keys: Vec<Key>,
    leaves_after: Option<usize>,
    readers: VecDeque<Reader>,
    /// Whoever is a key now.
    being: WakerSlot,
    said: Vec<Pulse>,
    is_late_after: Option<usize>,
    /// How many microseconds are over that the clock does not know yet.
    owed: u32,
}

impl Contact {
    pub(crate) fn new(clock: Clock) -> Self {
        Self { ear: Ear::new(), clock, wire: Rc::default() }
    }

    /// These are on the wire from now on, and none of the ones before. They stay there while the device is a key itself.
    pub fn hold(&self, keys: impl IntoIterator<Item = Key>) {
        self.wire.borrow_mut().keys = keys.into_iter().collect();
    }

    pub fn is_empty(&self) -> bool {
        self.wire.borrow().keys.is_empty()
    }

    /// All of them are taken away after so many more pulls.
    pub fn leave_after(&self, pulls: usize) {
        self.wire.borrow_mut().leaves_after = Some(pulls);
    }

    /// A reader comes that asks once, as soon as the device is a key.
    pub fn ask(&self, reader: impl FnOnce(&mut dyn FnMut(Pull) -> bool) + 'static) {
        let mut wire = self.wire.borrow_mut();
        wire.readers.push_back(Box::new(reader));
        wire.being.wake();
    }

    /// What went out by itself since the last time.
    pub fn said(&self) -> Vec<Pulse> {
        mem::take(&mut self.wire.borrow_mut().said)
    }

    /// What talks by itself runs dry after so many more pulses, as if something had held up the processor.
    pub fn be_late_after(&self, pulses: usize) {
        self.wire.borrow_mut().is_late_after = Some(pulses);
    }

    /// Lets this much time pass. The clock only has whole milliseconds, so the rest is for the next one.
    async fn spend(&self, microseconds: u32) {
        let owed = self.wire.borrow().owed + microseconds;
        self.wire.borrow_mut().owed = owed % 1_000;
        if owed >= 1_000 {
            let clock: &dyn ports::Clock = &self.clock;
            clock.sleep((owed / 1_000).into()).await;
        }
    }
}

/// Pulls the wire once, with all of these on it.
fn pull(keys: &mut [&mut dyn Answering], Pull { low, look, .. }: Pull) -> bool {
    // None of them pulls it before somebody else does.
    if low == 0 {
        return true;
    }
    let is_low_for = keys.iter().filter_map(|key| key.answer()).fold(low, u32::max);
    let holds: Vec<_> = keys.iter_mut().filter_map(|key| key.rose(is_low_for)).collect();
    let from = is_low_for + holds.iter().map(|hold| hold.after).min().unwrap_or(0);
    let to = is_low_for + holds.iter().map(|hold| hold.after + hold.low).max().unwrap_or(0);
    if to > from {
        keys.iter_mut().for_each(|key| assert_eq!(key.rose(to - from), None));
    }
    let at = low + look.unwrap_or(0);
    look.is_none() || at >= is_low_for && !(from..to).contains(&at)
}

fn pull_with(keys: &[Key], device: Option<&mut dyn Answering>, now: Pull) -> bool {
    let mut keys: Vec<_> = keys.iter().map(|key| key.borrow_mut()).collect();
    let mut all: Vec<&mut dyn Answering> = Vec::new();
    all.extend(device.map(|key| key as _));
    all.extend(keys.iter_mut().map(|key| &mut **key as _));
    pull(&mut all, now)
}

impl ports::Contact for Contact {
    async fn pull(&mut self, now: Pull) -> bool {
        ports::Ear::rest(&mut self.ear);
        let is_high = {
            let mut wire = self.wire.borrow_mut();
            if wire.leaves_after == Some(0) {
                wire.keys.clear();
            }
            wire.leaves_after = wire.leaves_after.and_then(|left| left.checked_sub(1));
            pull_with(&wire.keys, None, now)
        };
        self.spend(now.low + now.look.unwrap_or(0) + now.rest).await;
        is_high
    }

    async fn be<K: Answering + Send>(&mut self, _: &impl Permit, key: &mut K) -> Infallible {
        ports::Ear::rest(&mut self.ear);
        poll_fn(|cx| {
            let mut wire = self.wire.borrow_mut();
            for reader in mem::take(&mut wire.readers) {
                reader(&mut |now| pull_with(&wire.keys, Some(key), now));
            }
            wire.being.register(cx.waker());
            Poll::Pending
        })
        .await
    }

    async fn talk(&mut self, _: &impl Permit, pulses: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        ports::Ear::rest(&mut self.ear);
        for pulse in pulses {
            {
                let mut wire = self.wire.borrow_mut();
                if wire.is_late_after == Some(0) {
                    wire.is_late_after = None;
                    return Err(Late);
                }
                wire.is_late_after = wire.is_late_after.map(|left| left - 1);
                wire.said.push(pulse);
            }
            self.spend(pulse.length()).await;
        }
        Ok(())
    }

    fn ear(&mut self) -> &mut dyn ports::Ear {
        &mut self.ear
    }
}
