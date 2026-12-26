// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_ports::{self as ports, Deed, LinkTrouble, Peer, Permit, Stack, StackKind, StackVersion, Which};

/// Who was let in, what programs did, and the Bluetooth of the second core. Nobody is let in at first.
#[derive(Clone)]
pub struct Links(Rc<Inside>);

struct Inside {
    peers: RefCell<Vec<Peer>>,
    /// The last one first.
    deeds: RefCell<Vec<Deed>>,
    stack: Cell<Stack>,
    change: Cell<u32>,
    waiting: RefCell<Vec<Waker>>,
    freed: RefCell<Vec<String>>,
    asked_again: Cell<usize>,
    fails: Cell<bool>,
    hangs: Cell<bool>,
}

impl Links {
    pub(crate) fn new() -> Self {
        let version = StackVersion { major: 1, minor: 20, patch: 0, kind: StackKind::Light };
        Self(Rc::new(Inside {
            peers: RefCell::default(),
            deeds: RefCell::default(),
            stack: Cell::new(Stack { found: Some(version), needed: version, is_fit: true }),
            change: Cell::new(1),
            waiting: RefCell::default(),
            freed: RefCell::default(),
            asked_again: Cell::new(0),
            fails: Cell::new(false),
            hangs: Cell::new(false),
        }))
    }

    /// Lets in, sends away or changes any of them.
    pub fn change(&self, change: impl FnOnce(&mut Vec<Peer>)) {
        change(&mut self.0.peers.borrow_mut());
        self.changed();
    }

    /// A program did something.
    pub fn did(&self, deed: Deed) {
        self.0.deeds.borrow_mut().insert(0, deed);
    }

    /// There is no program on the second core.
    pub fn lose_stack(&self) {
        self.0.stack.set(Stack { found: None, is_fit: false, ..self.0.stack.get() });
        self.changed();
    }

    /// Who was stopped, as something of theirs was wanted.
    pub fn freed(&self) -> Vec<String> {
        self.0.freed.borrow().clone()
    }

    /// How often whoever heard a no was let to ask once more.
    pub fn asked_again(&self) -> usize {
        self.0.asked_again.get()
    }

    /// Whether the second core does not do what it is told from now on.
    pub fn fail(&self, fails: bool) {
        self.0.fails.set(fails);
    }

    /// Whether it takes longer than anybody waits.
    pub fn hang(&self, hangs: bool) {
        self.0.hangs.set(hangs);
        self.wake();
    }

    fn changed(&self) {
        self.0.change.update(|change| change + 1);
        self.wake();
    }

    fn wake(&self) {
        self.0.waiting.take().into_iter().for_each(Waker::wake);
    }

    fn wait(&self, cx: &Context<'_>) {
        self.0.waiting.borrow_mut().push(cx.waker().clone());
    }
}

impl ports::Links for Links {
    fn stack(&self) -> Stack {
        self.0.stack.get()
    }

    fn peer(&self, at: usize) -> Option<Peer> {
        self.0.peers.borrow().get(at).cloned()
    }

    fn poll_changed(&self, cx: &mut Context<'_>, seen: u32) -> Poll<u32> {
        let now = self.0.change.get();
        if now == seen {
            self.wait(cx);
            return Poll::Pending;
        }
        Poll::Ready(now)
    }

    fn ask_again(&self) {
        self.0.asked_again.update(|times| times + 1);
    }

    fn poll_deed(&self, _: &mut Context<'_>, of: Option<&str>, at: usize, show: &mut dyn FnMut(Deed)) -> Poll<usize> {
        let deeds = self.0.deeds.borrow();
        let of = || deeds.iter().filter(|deed| of.is_none_or(|name| deed.who.as_str() == name));
        if let Some(deed) = of().nth(at) {
            show(deed.clone());
        }
        Poll::Ready(of().count())
    }

    fn poll_forget(&self, cx: &mut Context<'_>, which: Which, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        if self.0.hangs.get() {
            self.wait(cx);
            return Poll::Pending;
        }
        if self.0.fails.get() {
            return Poll::Ready(Err(LinkTrouble::Failed));
        }
        let before = self.0.peers.borrow().len();
        self.change(|peers| peers.retain(|peer| which != Which::All && which != Which::One(peer.id)));
        let is_gone = which == Which::All || self.0.peers.borrow().len() < before;
        Poll::Ready(if is_gone { Ok(()) } else { Err(LinkTrouble::NotFound) })
    }

    fn poll_free(&self, _: &mut Context<'_>, who: &str, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        self.0.freed.borrow_mut().push(who.to_owned());
        Poll::Ready(Ok(()))
    }
}
