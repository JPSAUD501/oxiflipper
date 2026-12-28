// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::ops::{ControlFlow, DerefMut, Range};
use core::pin::pin;
use core::str;
use core::task::{Context, Poll};

use oxiflipper_storage::{Blocks, Entry, Error, File, Info, Place, Save, Stamp, Storage};

use crate::{Answer, Ask, Card, Clock, Listed, Path, WakerSlot};

/// How much goes over a desk at once: a block of the card.
pub const ROOM: usize = 512;

/// Where a job leaves a question for the card and finds the answer. Each one who asks needs a desk of its own, and
/// [`serve`] answers all of them.
pub struct Desk {
    step: Cell<Step>,
    /// Since when the question waits, once [`refuse_late`] saw it.
    waits_since: Cell<Option<u64>>,
    /// How many parts of the question are done.
    parts: Cell<u16>,
    /// Nobody waits for what is being done, or finishes what is being saved.
    is_given_up: Cell<bool>,
    is_saving: Cell<bool>,
    /// While a question is [`Step::Taken`], only the one who answers looks at this.
    paper: RefCell<Paper>,
    asker: WakerSlot,
    server: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Free,
    Asked,
    Taken,
    Answered,
}

struct Paper {
    wish: Wish,
    answer: Result<Answer, Error>,
    /// How much of the bytes is the path, and the second path after it.
    paths: [usize; 2],
    /// How much of the bytes is what to write or what was read, or where a list ends.
    length: usize,
    bytes: [u8; ROOM],
}

/// A question, with nothing borrowed.
enum Wish {
    Nothing,
    Open,
    Create,
    Stat,
    List(Place),
    Read { file: File, at: u64 },
    Write { file: File, at: u64 },
    Shorten { file: File, size: u64 },
    Lengthen { file: File, size: u64 },
    MakeFolder,
    Delete,
    Rename,
    Replace,
    Save,
    Append,
    Copy { file: File, range: Range<u64> },
    Keep,
    Finish,
    Mount,
    Unmount,
    Space,
}

impl Default for Desk {
    fn default() -> Self {
        Self::new()
    }
}

impl Desk {
    pub const fn new() -> Self {
        Self {
            step: Cell::new(Step::Free),
            waits_since: Cell::new(None),
            parts: Cell::new(0),
            is_given_up: Cell::new(false),
            is_saving: Cell::new(false),
            paper: RefCell::new(Paper {
                wish: Wish::Nothing,
                answer: Ok(Answer::Done),
                paths: [0; 2],
                length: 0,
                bytes: [0; ROOM],
            }),
            asker: WakerSlot::new(),
            server: WakerSlot::new(),
        }
    }

    /// Does what was asked, unless nobody waits for it anymore.
    async fn unless_given_up<F: Future>(&self, work: impl FnOnce() -> F) -> Option<F::Output> {
        let mut work = pin!(work());
        poll_fn(|cx| {
            if self.is_given_up.get() {
                return Poll::Ready(None);
            }
            self.server.register(cx.waker());
            work.as_mut().poll(cx).map(Some)
        })
        .await
    }

    /// Leaves the question on the desk, for its next part. Others have their turn before that.
    fn ask_again(&self) {
        self.parts.set(self.parts.get().saturating_add(1));
        self.waits_since.set(None);
        self.step.set(Step::Asked);
        self.server.wake();
    }

    /// Lets go of the question, with an answer if somebody waits for it.
    fn answer(&self, answer: Option<Result<Answer, Error>>) {
        self.is_given_up.set(false);
        self.step.set(match answer {
            Some(answer) => {
                self.paper.borrow_mut().answer = answer;
                Step::Answered
            }
            None => Step::Free,
        });
        self.asker.wake();
    }

    #[expect(clippy::await_holding_refcell_ref, reason = "nobody else looks at the paper of a question that is taken")]
    async fn serve<B: Blocks>(&self, storage: &mut Storage<B>) {
        self.step.set(Step::Taken);
        let mut paper = self.paper.borrow_mut();
        if let Wish::Save = paper.wish {
            // The bytes are for what goes into the file.
            let mut path = [0; Path::LONGEST];
            let length = paper.paths[0].min(path.len());
            path[..length].copy_from_slice(&paper.bytes[..length]);
            drop(paper);
            return self.save(storage, str::from_utf8(&path[..length])).await;
        }
        let answer = self.unless_given_up(|| paper.answer(storage)).await;
        drop(paper);
        match answer {
            Some(Err(Error::Unfinished)) => self.ask_again(),
            answer => self.answer(answer),
        }
    }

    /// Stays with whoever saves, until the file is finished or given up. The others wait, as nobody else can use the
    /// card meanwhile.
    #[expect(clippy::await_holding_refcell_ref, reason = "nobody else looks at the paper of a question that is taken")]
    async fn save<B: Blocks>(&self, storage: &mut Storage<B>, path: Result<&str, str::Utf8Error>) {
        let Ok(path) = path else { return self.answer(Some(Err(Error::BadName))) };
        let mut save = match self.unless_given_up(|| storage.save(path)).await {
            Some(Ok(save)) => save,
            Some(Err(Error::Unfinished)) => return self.ask_again(),
            other => return self.answer(other.map(|result| result.map(|_| Answer::Done))),
        };
        self.is_saving.set(true);
        self.answer(Some(Ok(Answer::Done)));
        while self.next().await {
            self.step.set(Step::Taken);
            let mut paper = self.paper.borrow_mut();
            let answer = match paper.wish {
                Wish::Finish => {
                    drop(paper);
                    let answer = self.unless_given_up(|| save.finish()).await;
                    self.is_saving.set(false);
                    return self.answer(answer.map(|result| result.map(|()| Answer::Done)));
                }
                Wish::Keep => {
                    drop(paper);
                    match self.unless_given_up(|| save.keep()).await {
                        Some(Ok(kept)) => {
                            save = kept;
                            Some(Ok(Answer::Done))
                        }
                        other => {
                            self.is_saving.set(false);
                            return self.answer(other.map(|result| result.map(|_| Answer::Done)));
                        }
                    }
                }
                _ => {
                    let answer = self.unless_given_up(|| paper.add_to(&mut save)).await;
                    drop(paper);
                    answer
                }
            };
            let is_over = answer.is_none();
            self.answer(answer);
            if is_over {
                break;
            }
        }
        self.is_saving.set(false);
        self.is_given_up.set(false);
    }

    /// Waits for the next question of whoever saves. There is none when it gave up.
    async fn next(&self) -> bool {
        poll_fn(|cx| {
            self.server.register(cx.waker());
            match self.step.get() {
                _ if self.is_given_up.get() => Poll::Ready(false),
                Step::Asked => Poll::Ready(true),
                _ => Poll::Pending,
            }
        })
        .await
    }
}

impl Card for Desk {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Error>> {
        match self.step.get() {
            Step::Free => {
                self.paper.borrow_mut().put(ask);
                self.step.set(Step::Asked);
                self.waits_since.set(None);
                self.parts.set(0);
                self.server.wake();
            }
            // Also when it still is about a question that was given up.
            Step::Asked | Step::Taken => {}
            Step::Answered => {
                self.step.set(Step::Free);
                return Poll::Ready(self.paper.borrow_mut().give(ask));
            }
        }
        self.asker.register(cx.waker());
        Poll::Pending
    }

    fn give_up(&self) {
        let is_taken = self.step.get() == Step::Taken;
        if is_taken || self.is_saving.get() {
            self.is_given_up.set(true);
            self.server.wake();
        }
        if !is_taken {
            self.step.set(Step::Free);
        }
    }
}

impl Paper {
    /// Writes a question down.
    fn put(&mut self, ask: &mut Ask<'_>) {
        self.paths = [0; 2];
        self.length = 0;
        self.wish = match ask {
            Ask::Open(path) => self.about([*path], Wish::Open),
            Ask::Create(path) => self.about([*path], Wish::Create),
            Ask::Stat(path) => self.about([*path], Wish::Stat),
            Ask::List { folder, from, .. } => self.about([*folder], Wish::List(*from)),
            Ask::MakeFolder(path) => self.about([*path], Wish::MakeFolder),
            Ask::Delete(path) => self.about([*path], Wish::Delete),
            Ask::Rename { from, to } => self.about([*from, *to], Wish::Rename),
            Ask::Replace { from, to } => self.about([*from, *to], Wish::Replace),
            Ask::Save(path) => self.about([*path], Wish::Save),
            Ask::Read { file, at, room, .. } => {
                self.length = ROOM.min(*room);
                Wish::Read { file: file.clone(), at: *at }
            }
            Ask::Write { file, at, fill } => {
                self.length = ROOM.min(fill(&mut self.bytes));
                Wish::Write { file: file.clone(), at: *at }
            }
            Ask::Append(fill) => {
                self.length = ROOM.min(fill(&mut self.bytes));
                Wish::Append
            }
            Ask::Shorten { file, size } => Wish::Shorten { file: file.clone(), size: *size },
            Ask::Lengthen { file, size } => Wish::Lengthen { file: file.clone(), size: *size },
            Ask::Copy { file, range } => Wish::Copy { file: file.clone(), range: range.clone() },
            Ask::Keep => Wish::Keep,
            Ask::Finish => Wish::Finish,
            Ask::Mount => Wish::Mount,
            Ask::Unmount => Wish::Unmount,
            Ask::Space => Wish::Space,
        };
    }

    fn about<const COUNT: usize>(&mut self, paths: [Path<'_>; COUNT], wish: Wish) -> Wish {
        const { assert!(COUNT <= 2 && 2 * Path::LONGEST <= ROOM) };
        let mut rest = &mut self.bytes[..];
        for (path, length) in paths.into_iter().zip(&mut self.paths) {
            *length = path.write(rest);
            rest = &mut rest[*length..];
        }
        wish
    }

    /// Gives the answer to whoever asked.
    fn give(&mut self, ask: &mut Ask<'_>) -> Result<Answer, Error> {
        let answer = self.answer.clone()?;
        match (&answer, ask, &self.wish) {
            (Answer::Count(count), Ask::Read { file, into, .. }, Wish::Read { file: now, .. }) => {
                file.clone_from(now);
                into(&self.bytes[..(*count).min(ROOM)]);
            }
            (_, Ask::Write { file, .. }, Wish::Write { file: now, .. })
            | (_, Ask::Shorten { file, .. }, Wish::Shorten { file: now, .. })
            | (_, Ask::Lengthen { file, .. }, Wish::Lengthen { file: now, .. })
            | (_, Ask::Copy { file, .. }, Wish::Copy { file: now, .. }) => file.clone_from(now),
            (Answer::Next(_), Ask::List { each, .. }, _) => {
                let mut entries = self.bytes.get(self.paths[0]..self.length).unwrap_or_default();
                while let Some(listed) = unpack(&mut entries) {
                    if each(listed).is_break() {
                        return Ok(Answer::Next(Some(listed.place)));
                    }
                }
            }
            _ => {}
        }
        Ok(answer)
    }

    async fn answer<B: Blocks>(&mut self, storage: &mut Storage<B>) -> Result<Answer, Error> {
        let [first, second] = self.paths;
        let (path, rest) = self.bytes.split_at_mut(first);
        let path = str::from_utf8(path).map_err(|_| Error::BadName)?;
        match &mut self.wish {
            Wish::Open => return storage.open(path).await.map(Answer::File),
            Wish::Create => return storage.create(path).await.map(Answer::File),
            Wish::Stat => return storage.stat(path).await.map(Answer::Info),
            Wish::List(from) => {
                // Up to here a name can still be a part of a path.
                let most = Path::LONGEST.saturating_sub(first + usize::from(first > 0));
                let mut end = 0;
                let next = storage
                    .list(path, *from, &mut |entry| match pack(&entry, most, &mut rest[end..]) {
                        Some(length) => {
                            end += length;
                            ControlFlow::Continue(())
                        }
                        None => ControlFlow::Break(()),
                    })
                    .await?;
                self.length = first + end;
                return Ok(Answer::Next(next));
            }
            Wish::Read { file, at } => {
                return storage.read(file, *at, &mut rest[..self.length]).await.map(Answer::Count);
            }
            Wish::Write { file, at } => {
                let mut bytes = &rest[..self.length];
                let mut at = *at;
                while !bytes.is_empty() {
                    let count = storage.write(file, at, bytes).await?;
                    at += count as u64;
                    bytes = &bytes[count..];
                }
            }
            Wish::Shorten { file, size } => storage.shorten(file, *size).await?,
            Wish::Lengthen { file, size } => _ = storage.lengthen(file, *size).await?,
            Wish::MakeFolder => storage.make_folder(path).await?,
            Wish::Delete => storage.delete(path).await?,
            wish @ (Wish::Rename | Wish::Replace) => {
                let to = str::from_utf8(&rest[..second]).map_err(|_| Error::BadName)?;
                match wish {
                    Wish::Rename => storage.rename(path, to).await?,
                    _ => storage.replace(path, to).await?,
                }
            }
            Wish::Mount => return storage.mount().await.map(Answer::System),
            Wish::Unmount => storage.unmount().await?,
            Wish::Space => return storage.space().await.map(Answer::Space),
            // They go on with a file that was given up, except the first, which does not come here.
            Wish::Save | Wish::Append | Wish::Copy { .. } | Wish::Keep | Wish::Finish | Wish::Nothing => {
                return Err(Error::Changed);
            }
        }
        Ok(Answer::Done)
    }

    async fn add_to<B: Blocks>(&mut self, save: &mut Save<'_, B>) -> Result<Answer, Error> {
        match &mut self.wish {
            Wish::Append => save.write(&self.bytes[..self.length]).await?,
            Wish::Read { file, at } => {
                return save.read(file, *at, &mut self.bytes[..self.length]).await.map(Answer::Count);
            }
            Wish::Copy { file, range } => {
                while range.start < range.end {
                    let room = usize::try_from(range.end - range.start).unwrap_or(ROOM).min(ROOM);
                    let count = save.read(file, range.start, &mut self.bytes[..room]).await?;
                    if count == 0 {
                        // The file is shorter than when somebody looked at what to copy from it.
                        return Err(Error::Changed);
                    }
                    save.write(&self.bytes[..count]).await?;
                    range.start += count as u64;
                }
            }
            // No call of `Saving` asks for anything else.
            _ => return Err(Error::Changed),
        }
        Ok(Answer::Done)
    }
}

const FOLDER: u8 = 1;
const READ_ONLY: u8 = 2;
const HIDDEN: u8 = 4;
const CUT: u8 = 8;

/// What an entry has besides its name: the flags, the size, the place, the date, and how long the name is.
const FIXED: usize = 1 + 8 + 4 + 7 + 1;

/// Writes an entry at the start of a buffer, and gives its length. None when there is no room for it. `most` is how long
/// a name can be, and a buffer that has nothing yet always fits one.
fn pack(entry: &Entry<'_>, most: usize, into: &mut [u8]) -> Option<usize> {
    const { assert!(FIXED + Path::LONGEST <= ROOM && Path::LONGEST <= u8::MAX as usize) };
    let (fixed, room) = into.split_first_chunk_mut::<FIXED>()?;
    let mut end = 0;
    let mut is_cut = false;
    for letter in entry.name.letters() {
        let next = end + letter.len_utf8();
        if next > most {
            is_cut = true;
            break;
        }
        letter.encode_utf8(room.get_mut(end..next)?);
        end = next;
    }
    let Info { is_folder, is_read_only, is_hidden, size, modified } = entry.info;
    let flag = |is_set: bool, flag: u8| if is_set { flag } else { 0 };
    let flags = flag(is_folder, FOLDER) | flag(is_read_only, READ_ONLY) | flag(is_hidden, HIDDEN) | flag(is_cut, CUT);
    let Stamp { year, month, day, hour, minute, second } = modified;
    let parts: [&[u8]; 5] = [
        &[flags],
        &size.to_le_bytes(),
        &entry.place.number().to_le_bytes(),
        &year.to_le_bytes(),
        &[month, day, hour, minute, second, end as u8],
    ];
    let mut at = 0;
    for part in parts {
        fixed[at..at + part.len()].copy_from_slice(part);
        at += part.len();
    }
    Some(FIXED + end)
}

/// Takes an entry from the start of what [`pack`] wrote.
fn unpack<'a>(entries: &mut &'a [u8]) -> Option<Listed<'a>> {
    fn take<const COUNT: usize>(bytes: &mut &[u8]) -> Option<[u8; COUNT]> {
        let (first, rest) = bytes.split_first_chunk()?;
        *bytes = rest;
        Some(*first)
    }

    let [flags] = take(entries)?;
    let size = u64::from_le_bytes(take(entries)?);
    let place = Place::at(u32::from_le_bytes(take(entries)?));
    let year = u16::from_le_bytes(take(entries)?);
    let [month, day, hour, minute, second, length] = take(entries)?;
    let (name, rest) = entries.split_at_checked(length.into())?;
    *entries = rest;
    let modified = Stamp { year, month, day, hour, minute, second };
    let has = |flag: u8| flags & flag != 0;
    Some(Listed {
        name: str::from_utf8(name).ok()?,
        is_cut: has(CUT),
        info: Info { is_folder: has(FOLDER), is_read_only: has(READ_ONLY), is_hidden: has(HIDDEN), size, modified },
        place,
    })
}

/// Answers the desks, one question after the other, for as long as it is polled. It borrows the card for each one, so
/// that whoever has it can look after it in between, and puts the date on what changes. A question that takes long is
/// done in [pieces](Storage::in_pieces), and the others are answered between them. When nobody asks, what a call left to do
/// is done, and after a while the card gets what makes its next start faster.
pub async fn serve<B, L>(lend: impl AsyncFn() -> L, desks: &[&Desk], clock: &dyn Clock) -> !
where
    B: Blocks,
    L: DerefMut<Target = Storage<B>>,
{
    /// In milliseconds. A starting point.
    const IDLE: u64 = 2000;
    /// What others do can make a part start over, so after so many a question is done in one piece. The longest that is
    /// needed, a folder on a card with clusters of 32 MB, has 4096.
    const PARTS: u16 = 5000;

    let mut turn = 0;
    let mut rests_at = None;
    let mut has_more = false;
    // Whoever comes after the one that was served last goes first.
    let next = |turn: usize| {
        let mut asking = (0..desks.len()).filter(|at| desks[*at].step.get() == Step::Asked);
        asking.clone().find(|at| *at >= turn).or_else(|| asking.next())
    };
    loop {
        let is_idle = poll_fn(|cx| {
            desks.iter().for_each(|desk| desk.server.register(cx.waker()));
            match (next(turn), rests_at) {
                (Some(_), _) => Poll::Ready(false),
                (None, _) if has_more => Poll::Ready(false),
                (None, Some(moment)) => clock.poll_until(cx, moment).map(|()| true),
                (None, None) => Poll::Pending,
            }
        })
        .await;
        let mut storage = lend().await;
        // That can take seconds, and in them a question can be given up and another one asked. So only what is on the
        // desks now counts.
        if let Some(at) = next(turn) {
            storage.set_now(clock.date());
            storage.in_pieces(desks[at].parts.get() < PARTS);
            desks[at].serve(&mut *storage).await;
            has_more = storage.has_more();
            turn = at + 1;
            rests_at = Some(clock.now().saturating_add(IDLE));
        } else if has_more {
            storage.in_pieces(true);
            // Whatever is wrong with the card, the next one who asks is told.
            has_more = storage.tidy().await.is_ok() && storage.has_more();
        } else if is_idle {
            storage.in_pieces(true);
            if storage.rest().await != Err(Error::Unfinished) {
                rests_at = None;
            }
        }
    }
}

/// Tells whoever waits too long that the card is [in use](Error::InUse), for as long as it is polled. It goes beside
/// [`serve`], in the same task. Who saves has the card until the file is whole, and nothing limits how long that is.
///
/// Nobody is told while the card is being prepared. That has an end, and what comes then is the true answer.
pub async fn refuse_late(desks: &[&Desk], clock: &dyn Clock, is_preparing: impl Fn() -> bool) -> ! {
    /// In milliseconds. A starting point: longer than any answer of a card that works, but for the first count of what is
    /// free on a large one.
    const PATIENCE: u64 = 3000;

    loop {
        poll_fn(|cx| {
            let now = clock.now();
            let mut next = None::<u64>;
            for desk in desks {
                desk.server.register(cx.waker());
                // Whoever saves has the card.
                if desk.step.get() != Step::Asked || desk.is_saving.get() {
                    continue;
                }
                let since = desk.waits_since.get().filter(|_| !is_preparing()).unwrap_or(now);
                desk.waits_since.set(Some(since));
                let end = since.saturating_add(PATIENCE);
                if now >= end {
                    desk.answer(Some(Err(Error::InUse)));
                } else {
                    next = Some(next.map_or(end, |next| next.min(end)));
                }
            }
            next.map_or(Poll::Pending, |moment| clock.poll_until(cx, moment))
        })
        .await;
    }
}
