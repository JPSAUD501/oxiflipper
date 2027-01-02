// SPDX-License-Identifier: GPL-3.0-only

//! What is in the memory that open areas share, and what of theirs is on the card: which code stays, what makes room,
//! and what has to come or go before somebody gets what they asked for. docs/architecture/modules.md says why it is so.

use core::alloc::Layout;
use core::cell::{Cell, RefCell};
use core::ptr;
use core::task::{Context, Poll, Waker};

use oxiflipper_hash::Sha256;

use crate::load::{adds, fill};
use crate::{Beside, Listed, Manifest, Refusal, Source, read};

/// The code of so many parts is kept, while there is memory for it.
const CODES: usize = 8;
/// So many areas can make room at once. The shell has one less, for one that is still being written when nobody wants it
/// any more.
const ROOMS: usize = 3;
/// How much of an area goes to the card at once, in bytes. It is a few blocks, and most cards take no longer for them than
/// for one.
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
    /// Every byte of the part with this name is there, and is the right one.
    fn begin(&self, part: &'static Listed, name: &'static str, block: Self::Block) -> Self::Code;
    /// Whether there is any other clone of it.
    fn is_used(code: &Self::Code) -> bool;
}

/// The card, for plain code that has it for as long as it works with it.
pub trait Files {
    type Error;

    /// The file of the part with this name, from its first byte on.
    fn part(&mut self, name: &str) -> Result<impl Source<Error = Self::Error>, Self::Error>;

    /// The same of what the area with this number knows.
    fn area(&mut self, area: usize) -> Result<impl Source<Error = Self::Error>, Self::Error>;

    /// Writes bytes of an area, as [`Source::read`] reads them. Those at 0 come first, and then the file has nothing else.
    fn write(&mut self, area: usize, at: usize, bytes: &[u8], beside: Beside<'_>) -> Result<(), Self::Error>;

    /// Nobody needs what is there about that area any more.
    fn forget(&mut self, area: usize);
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

/// It answers at once. What takes the card is a [`Task`], and there is one of these at a time.
pub struct Store<G: Ground, E> {
    pub ground: G,
    manifest: &'static Manifest,
    inside: RefCell<Inside<G, E>>,
    wish: Cell<Wish>,
}

/// Whether anybody waits for what comes from the card now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wish {
    Wanted,
    Unwanted,
    /// Nobody did, so it was left where it was. Who wants it again waits for it to begin anew.
    Left,
}

struct Inside<G: Ground, E> {
    /// The one that was used last comes first.
    codes: [Option<(&'static Listed, G::Code)>; CODES],
    /// What comes next. There is one of these: what was asked for last.
    wants: Option<What>,
    /// The memory for that: one block for code, and both for an area.
    place: [Option<G::Block>; 2],
    /// What comes from the card at this moment.
    comes: Option<What>,
    rooms: [Room<G>; ROOMS],
    /// Somebody was told to wait, and did not hear anything since.
    is_awaited: bool,
    news: Option<Result<(), Trouble<E>>>,
    worker: Option<Waker>,
    listener: Option<Waker>,
}

#[derive(Clone, Copy)]
enum What {
    Code(&'static Listed),
    Room(usize),
}

impl PartialEq for What {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Code(one), Self::Code(other)) => ptr::eq(*one, *other),
            (Self::Room(one), Self::Room(other)) => one == other,
            _ => false,
        }
    }
}

/// The place of an area that made room.
struct Room<G: Ground> {
    is: Is,
    /// It has bytes on the card, needed or not. After a start they may be there from the time before.
    has_file: bool,
    /// What it knows, for as long as that is in memory and not at work with the card.
    both: Option<Both<G>>,
    /// Of the bytes of both together, once they are on the card.
    hash: [u8; 32],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    Nobodys,
    Here,
    /// Somebody needs its memory, so it goes to the card next.
    Leaves,
    /// It is being written, and is still in memory too.
    Goes,
    /// The person went back to it before all of it was written.
    Stays,
    /// It is being written, and nobody wants it any more.
    Forgotten,
    OnCard,
}

/// What there is to do with the card. [`Store::does`] does it.
pub struct Task<G: Ground> {
    what: Does,
    place: [Option<G::Block>; 2],
}

enum Does {
    Load(&'static Listed),
    Fetch(usize),
    Save(usize),
    Forget(usize),
}

impl<G: Ground, E> Inside<G, E> {
    /// Something else is asked for, or the same once more. Nobody waits any more for what was on its way until then.
    fn asks(&mut self, wish: &Cell<Wish>) {
        (self.wants, self.place, self.news, self.is_awaited) = (None, [None, None], None, false);
        if wish.get() == Wish::Wanted {
            wish.set(Wish::Unwanted);
        }
    }

    /// Whether this is on its way, so that whoever asks only has to wait.
    fn is_coming(&mut self, what: What, wish: &Cell<Wish>) -> bool {
        if self.wants == Some(what) {
            return true;
        }
        self.asks(wish);
        let comes = self.comes == Some(what);
        if comes && wish.get() == Wish::Unwanted {
            wish.set(Wish::Wanted);
        }
        comes
    }

    fn waits(&mut self) -> Lack {
        self.is_awaited = true;
        wake(&mut self.worker);
        Lack::Waits
    }

    fn tell(&mut self, news: Result<(), Trouble<E>>) {
        if self.is_awaited {
            (self.is_awaited, self.news) = (false, Some(news));
            wake(&mut self.listener);
        }
    }

    fn forget_codes(&mut self) {
        for code in &mut self.codes {
            code.take_if(|(_, code)| !G::is_used(code));
        }
    }

    /// Code that nobody uses goes, that of the longest ago first, until there is a gap. When that is not enough, whoever
    /// asks waits for what is about to go, and else for an area that made room, which goes to the card then.
    fn take(&mut self, gap: &mut dyn FnMut() -> bool) -> Result<(), Lack> {
        loop {
            if gap() {
                return Ok(());
            }
            let is_unused = |code: &Option<(_, G::Code)>| code.as_ref().is_some_and(|(_, code)| !G::is_used(code));
            let Some(unused) = self.codes.iter().rposition(is_unused) else { break };
            self.codes[unused..].rotate_left(1);
            self.codes[CODES - 1] = None;
        }
        let mut goes = self.comes.is_some();
        for room in &mut self.rooms {
            if room.is == Is::Stays {
                room.is = Is::Goes;
            }
            goes |= matches!(room.is, Is::Leaves | Is::Goes | Is::Forgotten);
        }
        if !goes {
            let here = self.rooms.iter_mut().find(|room| room.is == Is::Here);
            here.ok_or(Lack::NoRoom)?.is = Is::Leaves;
        }
        Err(self.waits())
    }

    fn next(&mut self) -> Option<Task<G>> {
        if let Some(what) = self.wants.take() {
            let place = [self.place[0].take(), self.place[1].take()];
            let what = match what {
                What::Code(part) => Some(Does::Load(part)),
                What::Room(at) => (self.rooms[at].is == Is::OnCard).then_some(Does::Fetch(at)),
            };
            if let Some(what) = what {
                self.comes = Some(match what {
                    Does::Load(part) => What::Code(part),
                    Does::Fetch(at) | Does::Save(at) | Does::Forget(at) => What::Room(at),
                });
                return Some(Task { what, place });
            }
        }
        if let Some(at) = self.rooms.iter().position(|room| room.is == Is::Leaves) {
            let room = &mut self.rooms[at];
            (room.is, room.has_file) = (Is::Goes, true);
            let place = room.both.take().map_or([None, None], |both| both.map(Some));
            return Some(Task { what: Does::Save(at), place });
        }
        // Whoever waited for memory finds more of it now.
        self.tell(Ok(()));
        let at = self.rooms.iter().position(|room| room.has_file && room.is != Is::OnCard)?;
        self.rooms[at].has_file = false;
        Some(Task { what: Does::Forget(at), place: [None, None] })
    }

    fn keep(&mut self, part: &'static Listed, code: G::Code) {
        self.codes.rotate_right(1);
        self.codes[0] = Some((part, code));
    }
}

fn wake(one: &mut Option<Waker>) {
    if let Some(waker) = one.take() {
        waker.wake();
    }
}

impl<G: Ground, E> Store<G, E> {
    pub const fn new(ground: G, manifest: &'static Manifest) -> Self {
        let inside = Inside {
            codes: [const { None }; CODES],
            wants: None,
            place: [None, None],
            comes: None,
            rooms: [const { Room { is: Is::Nobodys, has_file: true, both: None, hash: [0; 32] } }; ROOMS],
            is_awaited: false,
            news: None,
            worker: None,
            listener: None,
        };
        Self { ground, manifest, inside: RefCell::new(inside), wish: Cell::new(Wish::Wanted) }
    }

    /// See [`Manifest::in_group`].
    pub fn find(&self, group: &str, number: u8) -> Option<&'static Listed> {
        self.manifest.in_group(group, number)
    }

    /// The code of a part. What came is kept at least until something else needs its memory.
    pub fn code(&self, part: &'static Listed) -> Result<G::Code, Lack> {
        let inside = &mut *self.inside.borrow_mut();
        let is_it = |code: &Option<(&'static Listed, _)>| code.as_ref().is_some_and(|(other, _)| ptr::eq(*other, part));
        if let Some(at) = inside.codes.iter().position(is_it) {
            inside.asks(&self.wish);
            inside.codes[..=at].rotate_right(1);
            return inside.codes[0].as_ref().map(|(_, code)| code.clone()).ok_or(Lack::NoRoom);
        }
        if !inside.is_coming(What::Code(part), &self.wish) {
            let mut block = None;
            inside.take(&mut || {
                block = self.ground.block_for(part);
                block.is_some()
            })?;
            (inside.wants, inside.place) = (Some(What::Code(part)), [block, None]);
        }
        Err(inside.waits())
    }

    /// The code of a part that is there already, for a work that it does.
    pub fn code_here(&self, part: &'static Listed) -> Option<G::Code> {
        let inside = self.inside.borrow();
        inside.codes.iter().flatten().find(|(other, _)| ptr::eq(*other, part)).map(|(_, code)| code.clone())
    }

    /// The code of a part for whoever works beside the shell, which can ask for something else meanwhile. It takes the memory
    /// of code that nobody uses, and of nothing else: what the person has open stays. `card` waits for a turn with it.
    pub fn code_beside<F: Files<Error = E>>(
        &self,
        part: &'static Listed,
        card: impl FnOnce() -> Result<F, E>,
    ) -> Result<G::Code, Refusal<E>> {
        if let Some(code) = self.code_here(part) {
            return Ok(code);
        }
        let files = &mut card().map_err(Refusal::Unread)?;
        let block = self.now(&|| self.ground.block_for(part)).ok_or(Refusal::NoRoom)?;
        let code = self.load(part, block, files, &|| true)?;
        self.inside.borrow_mut().keep(part, code.clone());
        Ok(code)
    }

    /// Memory for what an area knows. What is on its way from the card meanwhile is for nobody.
    pub fn block(&self, layout: Layout) -> Result<G::Block, Lack> {
        let inside = &mut *self.inside.borrow_mut();
        inside.asks(&self.wish);
        let mut block = None;
        inside.take(&mut || {
            block = self.ground.block(layout);
            block.is_some()
        })?;
        block.ok_or(Lack::NoRoom)
    }

    /// Memory for a work of an area that is open. It takes that of code that nobody uses, and of nothing else, because
    /// nobody waits for a work.
    pub fn block_now(&self, layout: Layout) -> Option<G::Block> {
        self.now(&|| self.ground.block(layout))
    }

    fn now(&self, gap: &dyn Fn() -> Option<G::Block>) -> Option<G::Block> {
        gap().or_else(|| {
            self.forget_codes();
            gap()
        })
    }

    /// Keeps what an area knows until it is asked for again. It only goes to the card when somebody needs its memory. When
    /// too many are there already it gives both back.
    pub fn put_away(&self, both: Both<G>) -> Result<Away, Both<G>> {
        let inside = &mut *self.inside.borrow_mut();
        let Some(at) = inside.rooms.iter().position(|room| room.is == Is::Nobodys) else { return Err(both) };
        (inside.rooms[at].is, inside.rooms[at].both) = (Is::Here, Some(both));
        Ok(Away(at))
    }

    /// Both have the same layouts as when they were put away.
    pub fn bring_back(&self, away: Away, layouts: [Layout; 2]) -> Result<Both<G>, (Away, Lack)> {
        let inside = &mut *self.inside.borrow_mut();
        let at = away.0;
        if inside.is_coming(What::Room(at), &self.wish) {
            return Err((away, inside.waits()));
        }
        let room = &mut inside.rooms[at];
        if let Some(both) = room.both.take() {
            room.is = Is::Nobodys;
            return Ok(both);
        }
        if room.is != Is::OnCard {
            room.is = Is::Stays;
            return Err((away, inside.waits()));
        }
        let mut place = [None, None];
        let gaps = inside.take(&mut || {
            place = layouts.map(|layout| self.ground.block(layout));
            let is_whole = place.iter().all(Option::is_some);
            if !is_whole {
                place = [None, None];
            }
            is_whole
        });
        if let Err(lack) = gaps {
            return Err((away, lack));
        }
        (inside.wants, inside.place) = (Some(What::Room(at)), place);
        Err((away, inside.waits()))
    }

    /// Nobody wants it back.
    pub fn forget(&self, away: Away) {
        let inside = &mut *self.inside.borrow_mut();
        let at = away.0;
        if inside.wants == Some(What::Room(at)) {
            (inside.wants, inside.place) = (None, [None, None]);
        }
        let room = &mut inside.rooms[at];
        let is_written = matches!(room.is, Is::Goes | Is::Stays);
        (room.is, room.both) = (if is_written { Is::Forgotten } else { Is::Nobodys }, None);
        wake(&mut inside.worker);
    }

    /// Lets go of the code that nobody uses.
    pub fn forget_codes(&self) {
        self.inside.borrow_mut().forget_codes();
    }

    /// For whoever was told to wait: the moment to ask again, or why that is of no use. It says so once.
    pub fn poll_news(&self, context: &mut Context<'_>) -> Poll<Result<(), Trouble<E>>> {
        let inside = &mut *self.inside.borrow_mut();
        inside.listener = Some(context.waker().clone());
        inside.news.take().map_or(Poll::Pending, Poll::Ready)
    }

    /// What there is to do with the card. Whoever takes it gives it to [`Store::does`], before the next one.
    pub fn poll_task(&self, context: &mut Context<'_>) -> Poll<Task<G>> {
        let inside = &mut *self.inside.borrow_mut();
        inside.worker = Some(context.waker().clone());
        self.wish.set(Wish::Wanted);
        inside.next().map_or(Poll::Pending, Poll::Ready)
    }

    pub fn does(&self, task: Task<G>, files: &mut impl Files<Error = E>) {
        let Task { what, place: [first, second] } = task;
        match (what, first, second) {
            (Does::Load(part), Some(block), _) => {
                let code = self.load(part, block, files, &|| self.is_wanted());
                let inside = &mut *self.inside.borrow_mut();
                let news = match code {
                    Ok(code) => {
                        inside.keep(part, code);
                        Ok(())
                    }
                    Err(refusal) => Err(Trouble::Code(refusal)),
                };
                self.came(inside, news);
            }
            (Does::Fetch(at), Some(first), Some(second)) => {
                let mut both = [first, second];
                let hash = self.inside.borrow().rooms[at].hash;
                let done = self.fetch(at, &mut both, hash, files);
                let inside = &mut *self.inside.borrow_mut();
                let room = &mut inside.rooms[at];
                let news = done.map_err(Trouble::Room);
                if news.is_ok() && room.is == Is::OnCard {
                    (room.is, room.both) = (Is::Here, Some(both));
                }
                self.came(inside, news);
            }
            (Does::Save(at), Some(first), Some(second)) => {
                let mut both = [first, second];
                let done = self.save(at, &mut both, files);
                let inside = &mut *self.inside.borrow_mut();
                let room = &mut inside.rooms[at];
                match (room.is, done) {
                    (Is::Forgotten, _) => room.is = Is::Nobodys,
                    (Is::Goes, Ok(Some(hash))) => (room.is, room.hash) = (Is::OnCard, hash),
                    (is, done) => {
                        (room.is, room.both) = (Is::Here, Some(both));
                        if let (Is::Goes, Err(error)) = (is, done) {
                            inside.tell(Err(Trouble::Room(Refusal::Unread(error))));
                        }
                    }
                }
            }
            (Does::Forget(at), ..) => files.forget(at),
            _ => {}
        }
    }

    /// Something came, or does not come. Who did not want it any more hears nothing.
    fn came(&self, inside: &mut Inside<G, E>, news: Result<(), Trouble<E>>) {
        inside.comes = None;
        if self.wish.get() == Wish::Wanted {
            inside.tell(news);
        }
    }

    /// Whoever finds out that nobody wants it leaves it there.
    fn is_wanted(&self) -> bool {
        if self.wish.get() == Wish::Unwanted {
            self.wish.set(Wish::Left);
        }
        self.wish.get() == Wish::Wanted
    }

    // Of this and the next two only one is on the stack at a time, and it has what the others need to itself.
    #[inline(never)]
    fn load(
        &self,
        part: &'static Listed,
        block: G::Block,
        files: &mut impl Files<Error = E>,
        is_wanted: &dyn Fn() -> bool,
    ) -> Result<G::Code, Refusal<E>> {
        let (mut block, name) = (block, self.manifest.name(part));
        let file = files.part(name).map_err(Refusal::Unread)?;
        let (bytes, base) = G::bytes(&mut block);
        read(self.manifest, part, &mut Wanted { file, is_wanted }, bytes, base)?;
        Ok(self.ground.begin(part, name, block))
    }

    #[inline(never)]
    fn fetch(
        &self,
        at: usize,
        both: &mut Both<G>,
        hash: [u8; 32],
        files: &mut impl Files<Error = E>,
    ) -> Result<(), Refusal<E>> {
        let file = files.area(at).map_err(Refusal::Unread)?;
        let (mut file, mut all) = (Wanted { file, is_wanted: &|| self.is_wanted() }, Sha256::new());
        for block in both {
            fill(&mut file, G::bytes(block).0, &mut all)?;
        }
        if all.finish() == hash { Ok(()) } else { Err(Refusal::Changed) }
    }

    /// The hash of both, or none when it was needed here again, or by nobody.
    #[inline(never)]
    fn save(&self, area: usize, both: &mut Both<G>, files: &mut impl Files<Error = E>) -> Result<Option<[u8; 32]>, E> {
        let (mut at, mut all) = (0, Sha256::new());
        for block in both {
            for sheet in G::bytes(block).0.chunks(SHEET) {
                if self.inside.borrow().rooms[area].is != Is::Goes {
                    return Ok(None);
                }
                files.write(area, at, sheet, &mut adds(&mut all, sheet))?;
                at += sheet.len();
            }
        }
        Ok(Some(all.finish()))
    }
}

/// A file that ends as soon as nobody wants it. The card is never left in the middle of a command.
struct Wanted<'s, S> {
    file: S,
    is_wanted: &'s dyn Fn() -> bool,
}

impl<S: Source> Source for Wanted<'_, S> {
    type Error = S::Error;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, S::Error> {
        if (self.is_wanted)() { self.file.read(into, beside) } else { Ok(0) }
    }
}
