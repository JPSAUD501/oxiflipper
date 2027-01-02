// SPDX-License-Identifier: GPL-3.0-only

//! What comes and goes, in any order, with a card that is slow and that somebody pulls out.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    alloc::Layout,
    cell::{Cell, OnceCell, RefCell},
    future::Future,
    ops::Range,
    pin::pin,
    rc::{Rc, Weak},
    task::{Context, Poll, Waker},
};

use embassy_futures::yield_now;
use oxiflipper_hash::sha256;
use oxiflipper_modules::{
    Away, Beside, Both, Build, Files, Ground, Lack, Lengths, Listed, Manifest, Refusal, Shelf, Source, Store, Trouble,
    header,
};
use oxiflipper_ports::{Here, Stand, Stop};
use oxiflipper_pretend::standing;
use proptest::prelude::*;

/// Memory of 90 bytes, where a part takes 60 and an area 10 and 10.
const ALL: usize = 90;
const PART: usize = 60;
const BUILD: Build = Build([7; 16]);

#[derive(Clone)]
struct Memory {
    shelf: Rc<RefCell<Shelf<32, 0>>>,
    store: Rc<OnceCell<Weak<Store<Self, Gone>>>>,
}

impl Memory {
    /// As the arena of the device does.
    fn find(&self, size: usize, take: impl Fn(&mut Shelf<32, 0>) -> Option<Range<usize>>) -> Option<Block> {
        loop {
            let range = take(&mut self.shelf.borrow_mut());
            if let Some(range) = range {
                return Some(Block { memory: self.clone(), range, bytes: vec![0; size] });
            }
            if !self.store.get()?.upgrade()?.let_go() {
                return None;
            }
        }
    }
}

struct Block {
    memory: Memory,
    range: Range<usize>,
    bytes: Vec<u8>,
}

impl Drop for Block {
    fn drop(&mut self) {
        self.memory.shelf.borrow_mut().give_back(&self.range);
    }
}

impl Ground for Memory {
    type Block = Block;
    type Code = Rc<Block>;

    fn block(&self, layout: Layout) -> Option<Block> {
        self.find(layout.size(), |shelf| shelf.take_last(layout.size(), layout.align()))
    }

    fn block_for(&self, part: &'static Listed) -> Option<Block> {
        self.find(part.room(), |shelf| shelf.take(part.room(), 1))
    }

    fn bytes(block: &mut Block) -> (&mut [u8], u32) {
        (&mut block.bytes, 0)
    }

    fn begin(&self, _: &'static Listed, block: Block) -> Rc<Block> {
        Rc::new(block)
    }

    fn is_used(code: &Rc<Block>) -> bool {
        Rc::strong_count(code) > 1
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Gone;

/// Each call takes a while.
#[derive(Clone, Default)]
struct Card {
    is_out: Rc<Cell<bool>>,
    areas: Rc<RefCell<[Vec<u8>; 3]>>,
    reads: Rc<Cell<u32>>,
}

/// The card for whoever stands here.
struct OnCard<'h> {
    card: Card,
    here: &'h dyn Here,
}

struct File<'f, 'h>(&'f OnCard<'h>, Vec<u8>, usize);

impl OnCard<'_> {
    fn takes_long(&self, beside: Beside<'_>) -> Result<(), Gone> {
        let stop = Stop::new();
        let (mut turns, mut has_more) = (3, true);
        while turns > 0 || has_more {
            has_more = has_more && beside();
            turns -= u32::from(turns > 0);
            Stand::new(self.here, &stop).breathe().map_err(|_| Gone)?;
        }
        if self.card.is_out.get() { Err(Gone) } else { Ok(()) }
    }
}

impl Source for File<'_, '_> {
    type Error = Gone;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Gone> {
        self.0.takes_long(beside)?;
        let count = into.len().min(self.1.len() - self.2).min(16);
        into[..count].copy_from_slice(&self.1[self.2..self.2 + count]);
        self.2 += count;
        Ok(count)
    }
}

impl Files for OnCard<'_> {
    type Error = Gone;

    fn part(&mut self, part: &'static Listed) -> Result<impl Source<Error = Gone>, Gone> {
        self.takes_long(&mut || false)?;
        self.card.reads.set(self.card.reads.get() + 1);
        Ok(File(self, file(part.name), 0))
    }

    fn area(&mut self, area: usize) -> Result<impl Source<Error = Gone>, Gone> {
        self.takes_long(&mut || false)?;
        let bytes = self.card.areas.borrow()[area].clone();
        Ok(File(self, bytes, 0))
    }

    fn write(&mut self, area: usize, at: usize, bytes: &[u8], beside: Beside<'_>) -> Result<(), Gone> {
        self.takes_long(beside)?;
        let file = &mut self.card.areas.borrow_mut()[area];
        file.truncate(at);
        file.extend(bytes);
        Ok(())
    }

    fn forget(&mut self, area: usize) {
        if self.takes_long(&mut || false).is_ok() {
            self.card.areas.borrow_mut()[area].clear();
        }
    }
}

fn file(name: &str) -> Vec<u8> {
    [&header(BUILD, [1, 2, 3])[..], &[name.as_bytes()[0]; PART]].concat()
}

/// The parts "a", "b" and "c".
fn manifest() -> &'static Manifest {
    let listed = |name| Listed::new(name, &sha256(&[&file(name)]), Lengths::new(PART, 0, 0, 0).expect("it is short"));
    let modules = Box::leak(Box::new(["a", "b", "c"].map(listed)));
    Box::leak(Box::new(Manifest { build: BUILD, lent: &[], modules }))
}

struct Device {
    store: Rc<Store<Memory, Gone>>,
    card: Card,
}

impl Device {
    fn new() -> Self {
        let memory = Memory { shelf: Rc::new(RefCell::new(Shelf::new(0..ALL))), store: Rc::default() };
        let store = Rc::new(Store::new(memory, manifest()));
        store.ground.store.set(Rc::downgrade(&store)).ok().unwrap();
        Self { store, card: Card::default() }
    }

    /// Does what `person` does, with the card at work beside it.
    fn run(&self, person: impl Future<Output = ()>) {
        let card = pin!(async {
            loop {
                let task = std::future::poll_fn(|context| self.store.poll_task(context)).await;
                let (store, card) = (self.store.clone(), self.card.clone());
                standing(move |here| store.does(task, &mut OnCard { card, here })).await;
            }
        });
        let (mut card, mut person) = (card, pin!(person));
        let context = &mut Context::from_waker(Waker::noop());
        for _ in 0..200_000 {
            let Poll::<()>::Pending = card.as_mut().poll(context) else { return };
            if person.as_mut().poll(context).is_ready() {
                return;
            }
        }
        panic!("somebody waits for ever");
    }

    async fn news(&self) -> Result<(), Trouble<Gone>> {
        std::future::poll_fn(|context| self.store.poll_news(context)).await
    }

    fn part(&self, name: &str) -> &'static Listed {
        self.store.find(name).unwrap()
    }

    /// Asks until it is there, as the shell does.
    async fn code(&self, name: &str) -> Result<Rc<Block>, Trouble<Gone>> {
        loop {
            match self.store.code(self.part(name)) {
                Ok(code) => return Ok(code),
                Err(Lack::Waits) => self.news().await?,
                Err(Lack::NoRoom) => panic!("nothing makes room"),
            }
        }
    }

    async fn back(&self, away: Away) -> Result<Both<Memory>, (Away, Trouble<Gone>)> {
        let mut away = away;
        loop {
            match self.store.bring_back(away, [LAYOUT; 2]) {
                Ok(both) => return Ok(both),
                Err((still, Lack::Waits)) => away = still,
                Err((_, Lack::NoRoom)) => panic!("nothing makes room"),
            }
            if let Err(trouble) = self.news().await {
                return Err((away, trouble));
            }
        }
    }

    fn area(&self, with: u8) -> Both<Memory> {
        [with, with + 1].map(|with| {
            let mut block = self.store.block(LAYOUT).ok().unwrap();
            block.bytes.fill(with);
            block
        })
    }
}

const LAYOUT: Layout = match Layout::from_size_align(10, 1) {
    Ok(layout) => layout,
    Err(_) => panic!(),
};

fn knows(both: &Both<Memory>, with: u8) -> bool {
    both[0].bytes == [with; 10] && both[1].bytes == [with + 1; 10]
}

/// With both of them there is no gap for a part.
fn put_two_away(device: &Device) -> [Away; 2] {
    [device.area(10), device.area(20)].map(|both| device.store.put_away(both).ok().unwrap())
}

#[test]
fn an_area_goes_to_the_card_for_code_and_comes_back_as_it_was() {
    let device = Device::new();
    device.run(async {
        let [first, second] = put_two_away(&device);
        let code = device.code("a").await.unwrap();
        assert!(device.card.areas.borrow().iter().any(|file| !file.is_empty()), "nothing went to the card");
        drop(code);
        for (away, with) in [(first, 10), (second, 20)] {
            assert!(knows(&device.back(away).await.ok().unwrap(), with));
        }
    });
}

#[test]
fn what_is_asked_for_last_comes_and_nobody_hears_of_the_other() {
    let device = Device::new();
    device.run(async {
        assert_eq!(device.store.code(device.part("a")).err(), Some(Lack::Waits));
        for _ in 0..5 {
            yield_now().await;
        }
        assert_eq!(device.code("b").await.unwrap().bytes, [b'b'; PART]);
        assert!(device.store.code_here(device.part("a")).is_none(), "both have no room");
        // What came stays for the next time.
        let reads = device.card.reads.get();
        device.code("b").await.unwrap();
        assert_eq!(device.card.reads.get(), reads);
    });
}

#[test]
fn without_a_card_nothing_is_lost() {
    let device = Device::new();
    device.run(async {
        let [first, second] = put_two_away(&device);
        device.card.is_out.set(true);
        assert_eq!(device.code("a").await.err(), Some(Trouble::Room(Refusal::Unread(Gone))));
        assert!(knows(&device.back(first).await.ok().unwrap(), 10));
        assert!(knows(&device.back(second).await.ok().unwrap(), 20));
        assert_eq!(device.code("a").await.err(), Some(Trouble::Code(Refusal::Unread(Gone))));
        device.card.is_out.set(false);
        device.code("a").await.unwrap();
    });
}

#[test]
fn another_card_has_not_what_the_area_knew() {
    let device = Device::new();
    device.run(async {
        let [first, _second] = put_two_away(&device);
        drop(device.code("a").await.unwrap());
        for file in device.card.areas.borrow_mut().iter_mut().filter(|file| !file.is_empty()) {
            file[3] ^= 1;
        }
        let (away, trouble) = device.back(first).await.err().unwrap();
        assert_eq!(trouble, Trouble::Room(Refusal::Changed));
        device.store.forget(away);
    });
}

#[derive(Clone, Debug)]
enum Does {
    /// Asks for a part, and goes on after so many turns whether it is there or not.
    Code(usize, usize),
    PutAway,
    Back(usize, usize),
    Forget(usize),
    Card(bool),
}

fn does() -> impl Strategy<Value = Does> {
    prop_oneof![
        (0..3usize, 0..60usize).prop_map(|(part, turns)| Does::Code(part, turns)),
        Just(Does::PutAway),
        (0..2usize, 0..60usize).prop_map(|(which, turns)| Does::Back(which, turns)),
        (0..2usize).prop_map(Does::Forget),
        any::<bool>().prop_map(Does::Card),
    ]
}

proptest! {
    /// Whoever leaves in the middle of anything finds every area as it was, and nobody waits for ever.
    #[test]
    fn whatever_comes_and_goes_areas_stay_what_they_were(all in prop::collection::vec(does(), 1..40)) {
        let device = Device::new();
        device.run(async {
            let mut away: Vec<(Away, u8)> = Vec::new();
            for (at, does) in all.into_iter().enumerate() {
                match does {
                    Does::Code(part, turns) => {
                        let part = ["a", "b", "c"][part];
                        let mut asks = pin!(device.code(part));
                        for _ in 0..turns {
                            if let Poll::Ready(code) = embassy_futures::poll_once(asks.as_mut()) {
                                if let Ok(code) = code {
                                    assert_eq!(code.bytes, [part.as_bytes()[0]; PART]);
                                }
                                break;
                            }
                            yield_now().await;
                        }
                    }
                    Does::PutAway if away.len() < 2 => {
                        let with = at as u8 * 2;
                        let mut both = Vec::new();
                        for with in [with, with + 1] {
                            while both.len() == usize::from(with % 2) {
                                match device.store.block(LAYOUT) {
                                    Ok(mut block) => {
                                        block.bytes.fill(with);
                                        both.push(block);
                                    }
                                    // Without a card there may be none.
                                    Err(_) if device.news().await.is_err() => break,
                                    Err(_) => {}
                                }
                            }
                        }
                        if let Ok(both) = both.try_into() {
                            away.push((device.store.put_away(both).ok().unwrap(), with));
                        }
                    }
                    Does::PutAway => {}
                    Does::Back(which, turns) if which < away.len() => {
                        let (mut one, with) = away.remove(which);
                        for _ in 0..turns {
                            match device.store.bring_back(one, [LAYOUT; 2]) {
                                Ok(both) => {
                                    assert!(knows(&both, with));
                                    one = device.store.put_away(both).ok().unwrap();
                                    break;
                                }
                                Err((still, _)) => one = still,
                            }
                            yield_now().await;
                        }
                        away.push((one, with));
                    }
                    Does::Forget(which) if which < away.len() => device.store.forget(away.remove(which).0),
                    Does::Back(..) | Does::Forget(_) => {}
                    Does::Card(is_out) => device.card.is_out.set(is_out),
                }
            }
            device.card.is_out.set(false);
            for (one, with) in away {
                assert!(knows(&device.back(one).await.ok().unwrap(), with));
            }
            drop(device.code("a").await.unwrap());
            // What nobody wants any more may still be on its way.
            for _ in 0..100 {
                yield_now().await;
            }
            device.store.forget_codes();
            assert_eq!(device.store.ground.shelf.borrow().free(), ALL);
        });
    }
}
