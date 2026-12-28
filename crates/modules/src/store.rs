// SPDX-License-Identifier: GPL-3.0-only

//! What is in the memory that open areas share, and what of theirs is on the card: which code stays, what makes room,
//! and what has to come or go before somebody gets what they asked for. docs/architecture/modules.md says why it is so.

use core::alloc::Layout;
use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::mem;
use core::ptr;
use core::task::{Context, Poll, Waker};

use oxiflipper_hash::Sha256;

use crate::load::add;
use crate::{Bytes, Listed, Manifest, Refusal, read};

/// The code of so many parts is kept, while there is memory for it.
const CODES: usize = 8;
/// So many areas can make room at once. The shell has one less, for one that is still being written when nobody wants it
/// any more.
const ROOMS: usize = 3;
/// How much of an area goes to the card or comes from there at once, in bytes. It is a few blocks, and most cards take
/// no longer for them than for one.
const SHEET: usize = 4096;

/// The memory, and what it takes to run what is there.
pub trait Ground: 'static {
    /// A piece of it. It is free again when this is dropped.
    type Block: 'static;
    /// The code of a part. Its clones are the same one, and the memory is free again when the last one is dropped.
    type Code: Clone + 'static;

    /// None when there is no gap for it.
    fn block(&self, layout: Layout) -> Option<Self::Block>;
    /// The same for the code of a part, with whatever a [`Ground::Code`] has beside it.
    fn block_for(&self, part: &'static Listed) -> Option<Self::Block>;
    /// All of a block, and the address of its first byte.
    fn bytes(block: &mut Self::Block) -> (&mut [u8], u32);
    /// Every byte of the part is there, and is the right one.
    fn begin(&self, part: &'static Listed, block: Self::Block) -> Self::Code;
    /// Whether there is any other clone of it.
    fn is_used(code: &Self::Code) -> bool;
}

/// The card, for as long as somebody has it.
pub trait Files {
    type Error;

    /// The file of a part, from its first byte on.
    fn part(
        &mut self,
        part: &'static Listed,
    ) -> impl Future<Output = Result<impl Bytes<Error = Self::Error>, Self::Error>>;

    /// Writes bytes of the area with this number. Those at 0 come first, and then the file has nothing else.
    fn write(&mut self, area: usize, at: usize, bytes: &[u8]) -> impl Future<Output = Result<(), Self::Error>>;

    /// Reads as many as there is room for, or fails.
    fn read(&mut self, area: usize, at: usize, into: &mut [u8]) -> impl Future<Output = Result<(), Self::Error>>;

    /// Nobody needs what is there about that area any more.
    fn forget(&mut self, area: usize) -> impl Future<Output = ()>;
}

/// Why something is not there at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lack {
    /// It is on its way, or its memory is. [`Store::poll_news`] says when to ask again, or why it does not come.
    Waits,
    /// Nothing more can go by itself: all that is there is in use.
    NoRoom,
}

/// Why something did not come from the card, or did not go there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble<E> {
    Code(Refusal<E>),
    /// What an area knows. It is [`Refusal::Changed`] when the bytes are not those that went there.
    Room(Refusal<E>),
}

/// An area that made room. Whoever has this gives it to [`Store::bring_back`] or [`Store::forget`] in the end.
#[must_use = "its place is taken until it is given back"]
#[derive(PartialEq, Eq, Debug)]
pub struct Away(usize);

/// What an area knows, and what its works keep.
pub type Both<G> = [<G as Ground>::Block; 2];

/// It answers at once. What takes the card is done by [`Store::run`], one thing at a time.
pub struct Store<G: Ground, E> {
    pub ground: G,
    manifest: &'static Manifest,
    inside: RefCell<Inside<G, E>>,
    /// Whether what comes from the card now is for nobody any more.
    is_unwanted: Cell<bool>,
}

struct Inside<G: Ground, E> {
    /// The one that was used last comes first.
    codes: [Option<(&'static Listed, G::Code)>; CODES],
    wants: Option<Wants<G>>,
    /// What comes from the card at this moment.
    comes: Option<Comes>,
    rooms: [Option<Room<G>>; ROOMS],
    /// Which of them have bytes on the card, needed or not. After a start they may be there from the time before.
    has_file: [bool; ROOMS],
    /// Somebody was told to wait, and did not hear anything since.
    is_awaited: bool,
    news: Option<Result<(), Trouble<E>>>,
    worker: Option<Waker>,
    listener: Option<Waker>,
}

/// What comes next, with the memory for it. There is one of these: what was asked for last.
enum Wants<G: Ground> {
    Code(&'static Listed, G::Block),
    Room(usize, Both<G>),
}

#[derive(Clone, Copy)]
enum Comes {
    Code(&'static Listed),
    Room(usize),
}

enum Room<G: Ground> {
    Here(Both<G>),
    /// Somebody needs its memory, so it goes to the card next.
    Leaves(Both<G>),
    /// It is being written, and is still in memory too.
    Goes(Then),
    /// The bytes of both together have this hash.
    OnCard([u8; 32]),
}

/// What becomes of an area that is being written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Leaves,
    /// The person went back to it before all of it was written.
    Stays,
    Forgotten,
}

/// What there is to do with the card.
enum Task<G: Ground> {
    Load(&'static Listed, G::Block),
    Fetch(usize, Both<G>, [u8; 32]),
    Save(usize, Both<G>),
    Forget(usize),
}

/// A file that ends as soon as nobody wants it. The card is never left in the middle of a command.
struct Wanted<'s, F> {
    file: F,
    is_unwanted: &'s Cell<bool>,
}

/// Why something did not come to its end.
enum Cut<E> {
    Unwanted,
    Refused(Refusal<E>),
}

impl<E> From<Refusal<Cut<E>>> for Cut<E> {
    fn from(refusal: Refusal<Self>) -> Self {
        Self::Refused(match refusal {
            Refusal::Unread(cut) => return cut,
            Refusal::Unknown => Refusal::Unknown,
            Refusal::NoRoom => Refusal::NoRoom,
            Refusal::OtherBuild(version) => Refusal::OtherBuild(version),
            Refusal::Cut => Refusal::Cut,
            Refusal::Changed => Refusal::Changed,
        })
    }
}

fn unread<E>(error: E) -> Cut<E> {
    Cut::Refused(Refusal::Unread(error))
}

impl<F: Bytes> Bytes for Wanted<'_, F> {
    type Error = Cut<F::Error>;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Self::Error> {
        if self.is_unwanted.get() {
            return Err(Cut::Unwanted);
        }
        self.file.read(into).await.map_err(unread)
    }
}

impl<G: Ground, E> Inside<G, E> {
    /// Something else is asked for, or the same once more. Nobody waits any more for what was on its way until then.
    fn asks(&mut self, is_unwanted: &Cell<bool>) {
        (self.wants, self.news, self.is_awaited) = (None, None, false);
        is_unwanted.set(true);
    }

    fn waits(&mut self) -> Lack {
        self.is_awaited = true;
        self.worker.take().into_iter().for_each(Waker::wake);
        Lack::Waits
    }

    fn tell(&mut self, news: Result<(), Trouble<E>>) {
        if mem::take(&mut self.is_awaited) {
            self.news = Some(news);
            self.listener.take().into_iter().for_each(Waker::wake);
        }
    }

    /// Code that nobody uses goes, that of the longest ago first, until there is a gap. When that is not enough, whoever
    /// asks waits for what is about to go, and else for an area that made room, which goes to the card then.
    fn take<T>(&mut self, gap: impl Fn() -> Option<T>) -> Result<T, Lack> {
        loop {
            if let Some(found) = gap() {
                return Ok(found);
            }
            let is_unused = |code: &Option<(_, G::Code)>| code.as_ref().is_some_and(|(_, code)| !G::is_used(code));
            let Some(unused) = self.codes.iter().rposition(is_unused) else { break };
            self.codes[unused..].rotate_left(1);
            self.codes[CODES - 1] = None;
        }
        let mut goes = self.comes.is_some();
        for room in self.rooms.iter_mut().flatten() {
            if let Room::Goes(then @ Then::Stays) = room {
                *then = Then::Leaves;
            }
            goes |= matches!(room, Room::Goes(_) | Room::Leaves(_));
        }
        if goes {
            return Err(self.waits());
        }
        let Some(here) = self.rooms.iter_mut().find(|room| matches!(room, Some(Room::Here(_)))) else {
            return Err(Lack::NoRoom);
        };
        if let Some(Room::Here(both)) = here.take() {
            *here = Some(Room::Leaves(both));
        }
        Err(self.waits())
    }

    fn next(&mut self) -> Option<Task<G>> {
        match self.wants.take() {
            Some(Wants::Code(part, block)) => {
                self.comes = Some(Comes::Code(part));
                return Some(Task::Load(part, block));
            }
            Some(Wants::Room(at, both)) => {
                if let Some(Room::OnCard(hash)) = self.rooms[at] {
                    self.comes = Some(Comes::Room(at));
                    return Some(Task::Fetch(at, both, hash));
                }
            }
            None => {}
        }
        if let Some(at) = self.rooms.iter().position(|room| matches!(room, Some(Room::Leaves(_))))
            && let Some(Room::Leaves(both)) = self.rooms[at].replace(Room::Goes(Then::Leaves))
        {
            self.has_file[at] = true;
            return Some(Task::Save(at, both));
        }
        // Whoever waited for memory finds more of it now.
        self.tell(Ok(()));
        let is_needed = |at: usize| matches!(self.rooms[at], Some(Room::OnCard(_)));
        let forgotten = (0..ROOMS).find(|at| self.has_file[*at] && !is_needed(*at))?;
        self.has_file[forgotten] = false;
        Some(Task::Forget(forgotten))
    }

    fn keep(&mut self, part: &'static Listed, code: G::Code) {
        self.codes.rotate_right(1);
        self.codes[0] = Some((part, code));
    }

    fn loaded(&mut self, part: &'static Listed, code: Result<G::Code, Cut<E>>, is_unwanted: bool) {
        self.comes = None;
        let news = match code {
            Ok(code) => {
                self.keep(part, code);
                Ok(())
            }
            Err(Cut::Refused(refusal)) => Err(Trouble::Code(refusal)),
            Err(Cut::Unwanted) => return,
        };
        if !is_unwanted {
            self.tell(news);
        }
    }

    fn fetched(&mut self, at: usize, both: Both<G>, done: Result<(), Cut<E>>, is_unwanted: bool) {
        self.comes = None;
        let news = match done {
            Ok(()) if matches!(self.rooms[at], Some(Room::OnCard(_))) => {
                self.rooms[at] = Some(Room::Here(both));
                Ok(())
            }
            Err(Cut::Refused(refusal)) => Err(Trouble::Room(refusal)),
            Ok(()) | Err(Cut::Unwanted) => return,
        };
        if !is_unwanted {
            self.tell(news);
        }
    }

    fn saved(&mut self, at: usize, both: Both<G>, done: Result<[u8; 32], Cut<E>>) {
        let Some(Room::Goes(then)) = self.rooms[at] else { return };
        self.rooms[at] = match (then, done) {
            (Then::Forgotten, _) => None,
            (Then::Leaves, Ok(hash)) => Some(Room::OnCard(hash)),
            (Then::Leaves, Err(cut)) => {
                if let Cut::Refused(refusal) = cut {
                    self.tell(Err(Trouble::Room(refusal)));
                }
                Some(Room::Here(both))
            }
            (Then::Stays, _) => Some(Room::Here(both)),
        };
    }
}

impl<G: Ground, E> Store<G, E> {
    pub const fn new(ground: G, manifest: &'static Manifest) -> Self {
        let inside = Inside {
            codes: [const { None }; CODES],
            wants: None,
            comes: None,
            rooms: [const { None }; ROOMS],
            has_file: [true; ROOMS],
            is_awaited: false,
            news: None,
            worker: None,
            listener: None,
        };
        Self { ground, manifest, inside: RefCell::new(inside), is_unwanted: Cell::new(false) }
    }

    pub fn find(&self, name: &str) -> Option<&'static Listed> {
        self.manifest.find(name)
    }

    /// The code of a part. What came is kept at least until something else needs its memory.
    pub fn code(&self, part: &'static Listed) -> Result<G::Code, Lack> {
        let inside = &mut *self.inside.borrow_mut();
        let is_it = |other: &'static Listed| ptr::eq(other, part);
        if let Some(at) = inside.codes.iter().position(|code| code.as_ref().is_some_and(|(other, _)| is_it(other))) {
            inside.asks(&self.is_unwanted);
            inside.codes[..=at].rotate_right(1);
            return inside.codes[0].as_ref().map(|(_, code)| code.clone()).ok_or(Lack::NoRoom);
        }
        if matches!(&inside.wants, Some(Wants::Code(other, _)) if is_it(other)) {
            return Err(inside.waits());
        }
        inside.asks(&self.is_unwanted);
        if matches!(inside.comes, Some(Comes::Code(other)) if is_it(other)) {
            self.is_unwanted.set(false);
            return Err(inside.waits());
        }
        let block = inside.take(|| self.ground.block_for(part))?;
        inside.wants = Some(Wants::Code(part, block));
        Err(inside.waits())
    }

    /// The code of a part that is there already, for a work that it does.
    pub fn code_here(&self, part: &'static Listed) -> Option<G::Code> {
        let inside = self.inside.borrow();
        inside.codes.iter().flatten().find(|(other, _)| ptr::eq(*other, part)).map(|(_, code)| code.clone())
    }

    /// The code of a part for whoever works beside the shell, which can ask for something else meanwhile. It takes the memory
    /// of code that nobody uses, and of nothing else: what the person has open stays. `card` waits for a turn with it.
    pub async fn code_beside<F: Files<Error = E>>(
        &self,
        part: &'static Listed,
        card: impl AsyncFnOnce() -> Result<F, E>,
    ) -> Result<G::Code, Refusal<E>> {
        if let Some(code) = self.code_here(part) {
            return Ok(code);
        }
        let mut files = card().await.map_err(Refusal::Unread)?;
        let block = self.ground.block_for(part).or_else(|| {
            self.forget_codes();
            self.ground.block_for(part)
        });
        let mut block = block.ok_or(Refusal::NoRoom)?;
        let mut file = files.part(part).await.map_err(Refusal::Unread)?;
        let (bytes, base) = G::bytes(&mut block);
        read(part, self.manifest.build, &mut file, bytes, base).await?;
        let code = self.ground.begin(part, block);
        self.inside.borrow_mut().keep(part, code.clone());
        Ok(code)
    }

    /// Memory for what an area knows. What is on its way from the card meanwhile is for nobody.
    pub fn block(&self, layout: Layout) -> Result<G::Block, Lack> {
        let inside = &mut *self.inside.borrow_mut();
        inside.asks(&self.is_unwanted);
        inside.take(|| self.ground.block(layout))
    }

    /// Memory for a work of an area that is open. It takes that of code that nobody uses, and of nothing else, because
    /// nobody waits for a work.
    pub fn block_now(&self, layout: Layout) -> Option<G::Block> {
        self.ground.block(layout).or_else(|| {
            self.forget_codes();
            self.ground.block(layout)
        })
    }

    /// Keeps what an area knows until it is asked for again. It only goes to the card when somebody needs its memory. When
    /// too many are there already it gives both back.
    pub fn put_away(&self, both: Both<G>) -> Result<Away, Both<G>> {
        let inside = &mut *self.inside.borrow_mut();
        let Some(at) = inside.rooms.iter().position(Option::is_none) else { return Err(both) };
        inside.rooms[at] = Some(Room::Here(both));
        Ok(Away(at))
    }

    /// Both have the same layouts as when they were put away.
    pub fn bring_back(&self, away: Away, layouts: [Layout; 2]) -> Result<Both<G>, (Away, Lack)> {
        let inside = &mut *self.inside.borrow_mut();
        let at = away.0;
        if matches!(inside.wants, Some(Wants::Room(other, _)) if other == at) {
            return Err((away, inside.waits()));
        }
        inside.asks(&self.is_unwanted);
        match inside.rooms[at].take() {
            Some(Room::Here(both) | Room::Leaves(both)) => return Ok(both),
            Some(Room::Goes(_)) => {
                inside.rooms[at] = Some(Room::Goes(Then::Stays));
                return Err((away, inside.waits()));
            }
            on_card => inside.rooms[at] = on_card,
        }
        if matches!(inside.comes, Some(Comes::Room(other)) if other == at) {
            self.is_unwanted.set(false);
            return Err((away, inside.waits()));
        }
        let [first, second] = layouts;
        match inside.take(|| Some([self.ground.block(first)?, self.ground.block(second)?])) {
            Ok(both) => inside.wants = Some(Wants::Room(at, both)),
            Err(lack) => return Err((away, lack)),
        }
        Err((away, inside.waits()))
    }

    /// Nobody wants it back.
    pub fn forget(&self, away: Away) {
        let inside = &mut *self.inside.borrow_mut();
        let at = away.0;
        if matches!(inside.wants, Some(Wants::Room(other, _)) if other == at) {
            inside.wants = None;
        }
        inside.rooms[at] = match inside.rooms[at].take() {
            Some(Room::Goes(_)) => Some(Room::Goes(Then::Forgotten)),
            _ => None,
        };
        inside.worker.take().into_iter().for_each(Waker::wake);
    }

    /// Lets go of the code that nobody uses.
    pub fn forget_codes(&self) {
        for code in &mut self.inside.borrow_mut().codes {
            code.take_if(|(_, code)| !G::is_used(code));
        }
    }

    /// For whoever was told to wait: the moment to ask again, or why that is of no use. It says so once.
    pub fn poll_news(&self, context: &mut Context<'_>) -> Poll<Result<(), Trouble<E>>> {
        let inside = &mut *self.inside.borrow_mut();
        inside.listener = Some(context.waker().clone());
        inside.news.take().map_or(Poll::Pending, Poll::Ready)
    }

    /// Does what has to do with the card. `card` waits for a turn with it.
    pub async fn run<F: Files<Error = E>>(&self, mut card: impl AsyncFnMut() -> F) -> ! {
        loop {
            let task = poll_fn(|context| {
                let inside = &mut *self.inside.borrow_mut();
                inside.worker = Some(context.waker().clone());
                self.is_unwanted.set(false);
                inside.next().map_or(Poll::Pending, Poll::Ready)
            })
            .await;
            let files = &mut card().await;
            match task {
                Task::Load(part, block) => {
                    let code = self.load(part, block, files).await;
                    self.inside.borrow_mut().loaded(part, code, self.is_unwanted.get());
                }
                Task::Fetch(at, mut both, hash) => {
                    let done = self.fetch(at, &mut both, hash, files).await;
                    self.inside.borrow_mut().fetched(at, both, done, self.is_unwanted.get());
                }
                Task::Save(at, mut both) => {
                    let done = self.save(at, &mut both, files).await;
                    self.inside.borrow_mut().saved(at, both, done);
                }
                Task::Forget(at) => files.forget(at).await,
            }
        }
    }

    async fn load(
        &self,
        part: &'static Listed,
        mut block: G::Block,
        files: &mut impl Files<Error = E>,
    ) -> Result<G::Code, Cut<E>> {
        let file = files.part(part).await.map_err(unread)?;
        let file = &mut Wanted { file, is_unwanted: &self.is_unwanted };
        let (bytes, base) = G::bytes(&mut block);
        read(part, self.manifest.build, file, bytes, base).await?;
        Ok(self.ground.begin(part, block))
    }

    async fn fetch(
        &self,
        area: usize,
        both: &mut Both<G>,
        hash: [u8; 32],
        files: &mut impl Files<Error = E>,
    ) -> Result<(), Cut<E>> {
        let (mut at, mut all) = (0, Sha256::new());
        for block in both {
            for sheet in G::bytes(block).0.chunks_mut(SHEET) {
                if self.is_unwanted.get() {
                    return Err(Cut::Unwanted);
                }
                files.read(area, at, sheet).await.map_err(unread)?;
                add(&mut all, sheet).await;
                at += sheet.len();
            }
        }
        if all.finish() == hash { Ok(()) } else { Err(Cut::Refused(Refusal::Changed)) }
    }

    async fn save(
        &self,
        area: usize,
        both: &mut Both<G>,
        files: &mut impl Files<Error = E>,
    ) -> Result<[u8; 32], Cut<E>> {
        let (mut at, mut all) = (0, Sha256::new());
        for block in both {
            for sheet in G::bytes(block).0.chunks(SHEET) {
                if !matches!(self.inside.borrow().rooms[area], Some(Room::Goes(Then::Leaves))) {
                    return Err(Cut::Unwanted);
                }
                files.write(area, at, sheet).await.map_err(unread)?;
                add(&mut all, sheet).await;
                at += sheet.len();
            }
        }
        Ok(all.finish())
    }
}
