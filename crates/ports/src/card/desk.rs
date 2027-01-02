// SPDX-License-Identifier: GPL-3.0-only

//! Whose turn it is: many jobs ask for files, and one task has the card. A question waits on the desk of who asked, as a
//! flat record with nothing borrowed, and its answer comes back in the same one.

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::ops::{ControlFlow, DerefMut};
use core::pin::pin;
use core::str;
use core::task::{Context, Poll};

use oxiflipper_storage::{Act, Blocks, Entry, Error, File, Info, Place, Space, Storage, Volume};

use super::ask::{Kind, NO_PLACE, With, info_of, numbers_of};
use crate::{Ask, Card, Clock, Listed, Path, WakerSlot};

/// How much goes over a desk at once: a block of the card.
pub const ROOM: usize = 512;

/// What a question brings and what its answer has: a path, or the bytes of a file. There is one for all the desks, because
/// the card answers one of them at a time. So a desk that waits takes no room for it.
pub struct Sheet(RefCell<[u8; ROOM]>);

impl Sheet {
    pub const fn new() -> Self {
        Self(RefCell::new([0; ROOM]))
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

/// A [desk](DeskOf) that is there for as long as the device is on.
pub type Desk = DeskOf<'static>;

/// Where a job leaves a question for the card and finds the answer. Each one who asks needs a desk of its own, and
/// [`serve`] answers all of them, with the sheet that they share.
pub struct DeskOf<'s> {
    step: Cell<Step>,
    /// Nobody waits for what is being done, or finishes what is being saved.
    is_given_up: Cell<bool>,
    is_saving: Cell<bool>,
    /// How many parts of the question are done.
    parts: Cell<u16>,
    /// Since when the question waits, or 0 until [`refuse_late`] saw it.
    waits_since: Cell<u64>,
    asker: WakerSlot,
    server: WakerSlot,
    sheet: Cell<Option<&'s Sheet>>,
    /// While a question is [`Step::Taken`], only the one who answers looks at this.
    paper: RefCell<Paper>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Free,
    /// Somebody has a question, and nobody knows which.
    Asked,
    /// The sheet is here for it.
    Called,
    /// It is written down.
    Put,
    Taken,
    Answered,
}

/// A question, and then its answer.
struct Paper {
    kind: Kind,
    result: Result<(), Error>,
    /// How much of the sheet is the path, how much of that is the folder of the area, and the other path after it.
    path: u16,
    area: u16,
    to: u16,
    /// How much of it is what to write or what was read, or where a list ends.
    length: u16,
    at: u64,
    end: u64,
    /// How much there is of the file that is being saved.
    total: u64,
    file: File,
}

impl Default for DeskOf<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl DeskOf<'_> {
    pub const fn new() -> Self {
        Self {
            step: Cell::new(Step::Free),
            is_given_up: Cell::new(false),
            is_saving: Cell::new(false),
            parts: Cell::new(0),
            waits_since: Cell::new(0),
            asker: WakerSlot::new(),
            server: WakerSlot::new(),
            sheet: Cell::new(None),
            paper: RefCell::new(Paper {
                kind: Kind::Open,
                result: Ok(()),
                path: 0,
                area: 0,
                to: 0,
                length: 0,
                at: 0,
                end: 0,
                total: 0,
                file: File::NONE,
            }),
        }
    }

    fn begin(&self) {
        self.parts.set(0);
        self.ask();
    }

    fn ask(&self) {
        self.waits_since.set(0);
        self.step.set(Step::Asked);
        self.server.wake();
    }

    /// Waits for the asker to get on to another step than this one. At a `moment` this puts the question aside.
    fn poll_step(&self, cx: &mut Context<'_>, from: Step, until: Option<(&dyn Clock, u64)>) -> Poll<()> {
        self.server.register(cx.waker());
        if self.step.get() != from || self.is_given_up.get() {
            return Poll::Ready(());
        }
        let Some((clock, moment)) = until else { return Poll::Pending };
        clock.poll_until(cx, moment).map(|()| self.step.set(Step::Asked))
    }

    fn answer(&self, result: Result<(), Error>) {
        self.paper.borrow_mut().result = result;
        self.step.set(Step::Answered);
        self.asker.wake();
    }

    /// The question was given up, or the file that was being saved.
    fn let_go(&self) {
        self.is_given_up.set(false);
        self.is_saving.set(false);
        self.step.set(Step::Free);
        self.asker.wake();
    }

    /// Does what is on the paper, unless nobody waits for it anymore.
    #[expect(clippy::await_holding_refcell_ref, reason = "nobody else looks at the paper of a question that is taken")]
    async fn serve<B: Blocks>(&self, storage: &mut Storage<B>, sheet: &Sheet) {
        self.step.set(Step::Taken);
        let is_saving = self.is_saving.get();
        let result = {
            let mut paper = self.paper.borrow_mut();
            let mut bytes = sheet.0.borrow_mut();
            let mut work = |volume: &mut Volume<B>| paper.answer(&mut bytes, volume, is_saving);
            let mut work = pin!(storage.run(&mut work));
            poll_fn(|cx| {
                if self.is_given_up.get() {
                    return Poll::Ready(None);
                }
                self.server.register(cx.waker());
                work.as_mut().poll(cx).map(Some)
            })
            .await
        };
        let kind = self.paper.borrow().kind;
        match result {
            Some(Err(Error::Unfinished)) => {
                // Others have their turn before the next part.
                self.parts.set(self.parts.get().saturating_add(1));
                self.ask();
            }
            Some(result) => {
                self.is_saving.set(match kind {
                    Kind::Save | Kind::Keep => result.is_ok(),
                    Kind::Finish => false,
                    _ => is_saving,
                });
                self.answer(result);
            }
            None => self.let_go(),
        }
    }
}

impl Card for DeskOf<'_> {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Poll<Result<(), Error>> {
        match (self.step.get(), self.sheet.get()) {
            (Step::Free, _) => self.begin(),
            (Step::Called, Some(sheet)) => {
                let mut paper = self.paper.borrow_mut();
                if self.parts.get() > 0 {
                    // The part that is done may have changed the file.
                    paper.take_back(ask);
                }
                paper.put(ask, &mut sheet.0.borrow_mut());
                self.step.set(Step::Put);
                self.server.wake();
            }
            (Step::Answered, sheet) => {
                self.step.set(Step::Free);
                self.server.wake();
                let paper = self.paper.borrow_mut();
                paper.result?;
                paper.take_back(ask);
                if let Some(opened) = opened {
                    opened.clone_from(&paper.file);
                }
                if sheet.is_none_or(|sheet| paper.give(ask, &mut sheet.0.borrow_mut())) {
                    return Poll::Ready(Ok(()));
                }
                self.begin();
            }
            // Also when it still is about a question that was given up.
            _ => {}
        }
        self.asker.register(cx.waker());
        Poll::Pending
    }

    fn give_up(&self) {
        let is_taken = self.step.get() == Step::Taken;
        if is_taken || self.is_saving.get() {
            self.is_given_up.set(true);
        }
        if !is_taken {
            self.step.set(Step::Free);
        }
        self.server.wake();
    }
}

impl Paper {
    /// Writes a question down.
    fn put(&mut self, ask: &mut Ask<'_>, sheet: &mut [u8; ROOM]) {
        const { assert!(2 * Path::LONGEST <= ROOM) };
        if let Some(file) = &ask.file {
            self.file.clone_from(file);
        }
        (self.kind, self.at, self.end) = (ask.kind, ask.at, ask.end);
        let area = ask.path.folder().itself().write(sheet);
        let path = ask.path.write(sheet);
        let to = ask.to.write(&mut sheet[path..]);
        let length = match &mut ask.with {
            With::Into(into) => ROOM.min(into.len() - ask.count),
            With::From(bytes) => copy(&bytes[ask.count..], sheet),
            With::Each(each) if ask.kind != Kind::Read => each(sheet).min(ROOM),
            With::Listed(_) | With::Nothing | With::Each(_) => ROOM,
        };
        [self.area, self.path, self.to, self.length] = [area, path, to, length].map(|length| length as u16);
    }

    /// Gives back what a part of the question changed.
    fn take_back(&self, ask: &mut Ask<'_>) {
        if let Some(file) = &mut ask.file {
            file.clone_from(&self.file);
        }
        (ask.kind, ask.at, ask.end) = (self.kind, self.at, self.end);
    }

    /// Gives the answer to whoever asked, and whether that is all of it.
    fn give(&self, ask: &mut Ask<'_>, sheet: &mut [u8; ROOM]) -> bool {
        let length = usize::from(self.length);
        if let Some(total) = &mut ask.total {
            **total = self.total;
        }
        match &mut ask.with {
            With::Nothing => true,
            With::Into(into) => {
                ask.count += copy(&sheet[..length], &mut into[ask.count..]);
                length == 0 || ask.count == into.len()
            }
            With::From(bytes) => {
                ask.count += length;
                ask.count == bytes.len()
            }
            With::Each(each) if ask.kind == Kind::Read => length == 0 || each(&mut sheet[..length]) < length,
            With::Each(_) => length < ROOM,
            With::Listed(each) => {
                let mut entries = sheet.get(self.path.into()..length).unwrap_or_default();
                while let Some(listed) = unpack(&mut entries) {
                    if each(listed).is_break() {
                        ask.at = listed.place.number().into();
                        return true;
                    }
                }
                ask.at == NO_PLACE
            }
        }
    }

    fn answer<B: Blocks>(
        &mut self,
        sheet: &mut [u8; ROOM],
        volume: &mut Volume<B>,
        is_saving: bool,
    ) -> Result<(), Error> {
        let (paths, rest) = sheet.split_at_mut_checked((self.path + self.to).into()).ok_or(Error::BadName)?;
        let paths = str::from_utf8(paths).map_err(|_| Error::BadName)?;
        let (path, to) = paths.split_at_checked(self.path.into()).ok_or(Error::BadName)?;
        let is_for_save = matches!(self.kind, Kind::Append | Kind::Copy | Kind::Keep | Kind::Finish);
        // They go on with a file that was given up. Nobody who saves asks for anything else, but to read.
        if is_saving != is_for_save && self.kind != Kind::Read {
            return Err(Error::Changed);
        }
        let mut is_made = false;
        loop {
            let result = self.act(path, to, rest, volume, is_saving);
            self.total = volume.saved();
            let is_new = matches!(self.kind, Kind::Create | Kind::MakeFolder | Kind::Save);
            if result != Err(Error::NotFound) || !is_new || is_made {
                return result;
            }
            // The folder of the area is made when it is missing.
            let area = usize::from(self.area);
            for end in 1..=area {
                if (end == area || path.as_bytes()[end] == b'/')
                    && let Some(folder) = path.get(..end)
                {
                    match volume.act(Act::MakeFolder(folder)) {
                        Ok(()) | Err(Error::Exists) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            is_made = true;
        }
    }

    fn act<B: Blocks>(
        &mut self,
        path: &str,
        to: &str,
        rest: &mut [u8],
        volume: &mut Volume<B>,
        is_saving: bool,
    ) -> Result<(), Error> {
        let file = &mut self.file;
        let mut count = usize::from(self.length).min(rest.len());
        match self.kind {
            Kind::Open => volume.act(Act::Open(path, file)),
            Kind::Create => {
                volume.act(Act::Create(path))?;
                // It is there, whatever stops the rest.
                self.kind = Kind::Open;
                volume.act(Act::Open(path, file))
            }
            Kind::Stat => {
                let mut info = Info::NOTHING;
                volume.act(Act::Stat(path, &mut info))?;
                [self.at, self.end] = numbers_of(&info);
                Ok(())
            }
            Kind::List => {
                // Up to here a name can still be a part of a path.
                let most = Path::LONGEST.saturating_sub(path.len() + usize::from(!path.is_empty()));
                let mut end = 0;
                let mut place = Some(Place::at(self.at as u32));
                let mut each = |entry: Entry<'_>| match pack(&entry, most, &mut rest[end..]) {
                    Some(length) => {
                        end += length;
                        ControlFlow::Continue(())
                    }
                    None => ControlFlow::Break(()),
                };
                volume.act(Act::List(path, &mut place, &mut each))?;
                self.length = self.path + end as u16;
                self.at = place.map_or(NO_PLACE, |place| place.number().into());
                Ok(())
            }
            Kind::Read => {
                let (into, at) = (&mut rest[..count], self.at);
                volume.act(match is_saving {
                    true => Act::SaveRead(file, at, into, &mut count),
                    false => Act::Read(file, at, into, &mut count),
                })?;
                self.at = at.checked_add(count as u64).ok_or(Error::TooLarge)?;
                self.length = count as u16;
                Ok(())
            }
            Kind::Write => {
                let (mut at, mut bytes) = (self.at, &rest[..count]);
                while !bytes.is_empty() {
                    volume.act(Act::Write(file, at, bytes, &mut count))?;
                    at = at.checked_add(count as u64).ok_or(Error::TooLarge)?;
                    bytes = bytes.get(count..).unwrap_or_default();
                }
                // Not before: what is asked again begins with all of these bytes.
                self.at = at;
                Ok(())
            }
            Kind::Shorten => volume.act(Act::Shorten(file, self.at)),
            Kind::Lengthen => {
                volume.act(Act::Lengthen(file, self.at))?;
                self.at = file.size();
                Ok(())
            }
            Kind::MakeFolder => volume.act(Act::MakeFolder(path)),
            // The folder of the area is not for a job to delete or to give another name.
            Kind::Delete | Kind::Rename | Kind::Replace if self.path == self.area => Err(Error::Protected),
            Kind::Delete => volume.act(Act::Delete(path)),
            Kind::Rename => volume.act(Act::Rename(path, to)),
            Kind::Replace => volume.act(Act::Replace(path, to)),
            Kind::Save => volume.act(Act::Save(path)),
            Kind::Append => volume.act(Act::SaveBytes(&rest[..count])),
            Kind::Copy => {
                while self.at < self.end {
                    let room = (self.end - self.at).min(rest.len() as u64) as usize;
                    volume.act(Act::SaveRead(file, self.at, &mut rest[..room], &mut count))?;
                    if count == 0 {
                        // The file is shorter than when somebody looked at what to copy from it.
                        return Err(Error::Changed);
                    }
                    volume.act(Act::SaveBytes(&rest[..count]))?;
                    self.at += count as u64;
                }
                Ok(())
            }
            Kind::Keep => volume.act(Act::SaveKeep),
            Kind::Finish => volume.act(Act::SaveFinish),
            Kind::Mount => {
                volume.act(Act::Mount)?;
                self.at = volume.system().map_or(0, |system| system as u64);
                Ok(())
            }
            Kind::Unmount => volume.act(Act::Unmount),
            Kind::Space => {
                let mut space = Space { total: 0, free: 0 };
                volume.act(Act::Space(&mut space))?;
                (self.at, self.end) = (space.total, space.free);
                Ok(())
            }
        }
    }
}

pub(super) fn copy(bytes: &[u8], room: &mut [u8]) -> usize {
    let count = bytes.len().min(room.len());
    room[..count].copy_from_slice(&bytes[..count]);
    count
}

/// What an entry has besides its name: the place, and the two numbers about it.
const FIXED: usize = 4 + 8 + 8;

/// Writes an entry at the start of a buffer, and gives its length. None when there is no room for it. `most` is how long
/// a name can be, and a buffer that has nothing yet always fits one.
fn pack(entry: &Entry<'_>, most: usize, into: &mut [u8]) -> Option<usize> {
    const { assert!(FIXED + Path::LONGEST <= ROOM && Path::LONGEST <= u8::MAX as usize) };
    let (fixed, room) = into.split_first_chunk_mut::<FIXED>()?;
    let (mut end, mut is_cut) = (0, false);
    for letter in entry.name.letters() {
        let next = end + letter.len_utf8();
        if next > most {
            is_cut = true;
            break;
        }
        letter.encode_utf8(room.get_mut(end..next)?);
        end = next;
    }
    let [size, rest] = numbers_of(&entry.info);
    fixed[..4].copy_from_slice(&entry.place.number().to_le_bytes());
    fixed[4..12].copy_from_slice(&size.to_le_bytes());
    fixed[12..].copy_from_slice(&rest.to_le_bytes());
    [fixed[FIXED - 2], fixed[FIXED - 1]] = [u8::from(is_cut), end as u8];
    Some(FIXED + end)
}

/// Takes an entry from the start of what [`pack`] wrote.
fn unpack<'a>(entries: &mut &'a [u8]) -> Option<Listed<'a>> {
    let (fixed, rest) = entries.split_first_chunk::<FIXED>()?;
    let (place, numbers) = fixed.split_first_chunk()?;
    let &[size, about] = numbers.as_chunks().0 else { return None };
    let (name, rest) = rest.split_at_checked(fixed[FIXED - 1].into())?;
    *entries = rest;
    Some(Listed {
        name: str::from_utf8(name).ok()?,
        is_cut: fixed[FIXED - 2] != 0,
        info: info_of([size, about].map(u64::from_le_bytes)),
        place: Place::at(u32::from_le_bytes(*place)),
    })
}

/// How long somebody can take to come for the sheet, in milliseconds. A task answers in 8, so one that takes this long has
/// its question put aside, and the others would wait for nothing.
const COMES: u64 = 100;

/// What goes on from one question to the next.
pub(super) struct Round<'r, 's> {
    desks: &'r [&'r DeskOf<'s>],
    sheet: &'s Sheet,
    clock: &'r dyn Clock,
    /// Whoever comes after the one that was served last goes first.
    turn: usize,
    /// Nobody else can use the card until that one is done.
    saver: Option<usize>,
    /// When the card gets what makes its next start faster.
    rests_at: Option<u64>,
    /// An act left something to do.
    has_more: bool,
}

impl<'r, 's> Round<'r, 's> {
    pub fn new(desks: &'r [&'r DeskOf<'s>], sheet: &'s Sheet, clock: &'r dyn Clock) -> Self {
        Self { desks, sheet, clock, turn: 0, saver: None, rests_at: None, has_more: false }
    }

    /// Waits for a question, or for the moment to do something without one.
    pub async fn next(&self) -> Option<usize> {
        poll_fn(|cx| {
            let mut next = None;
            for (at, desk) in self.desks.iter().enumerate() {
                desk.server.register(cx.waker());
                let is_asking = desk.step.get() == Step::Asked || desk.is_given_up.get();
                let is_before = |other: usize| other < self.turn && at >= self.turn;
                if is_asking && self.saver.is_none_or(|saver| saver == at) && next.is_none_or(is_before) {
                    next = Some(at);
                }
            }
            if let Some(at) = next {
                return Poll::Ready(Some(at));
            }
            match self.rests_at {
                _ if self.saver.is_some() => Poll::Pending,
                _ if self.has_more => Poll::Ready(None),
                Some(moment) => self.clock.poll_until(cx, moment).map(|()| None),
                None => Poll::Pending,
            }
        })
        .await
    }

    /// Answers the next question, or does what there is to do without one. Whoever saves `keeps` the card until that is done.
    pub async fn go<B: Blocks>(&mut self, storage: &mut Storage<B>, next: Option<usize>, keeps: bool) {
        /// In milliseconds. A starting point.
        const IDLE: u64 = 2000;
        /// What others do can make a part start over, so after so many a question is done in one piece. The longest that is
        /// needed, a folder on a card with clusters of 32 MB, has 4096.
        const PARTS: u16 = 5000;

        let mut next = next;
        loop {
            if let Some((at, desk)) = next.and_then(|at| Some((at, *self.desks.get(at)?))) {
                if desk.step.get() == Step::Asked {
                    desk.sheet.set(Some(self.sheet));
                    desk.step.set(Step::Called);
                    desk.asker.wake();
                }
                let end = (self.clock, self.clock.now().saturating_add(COMES));
                // Who saves has the card for as long as that takes.
                poll_fn(|cx| desk.poll_step(cx, Step::Called, self.saver.is_none().then_some(end))).await;
                let kind = desk.paper.borrow().kind;
                if desk.is_given_up.get() {
                    desk.let_go();
                } else if desk.step.get() == Step::Put {
                    storage.set_now(self.clock.date());
                    let is_whole = desk.is_saving.get() && kind != Kind::Finish;
                    storage.in_pieces(!is_whole && desk.parts.get() < PARTS);
                    desk.serve(storage, self.sheet).await;
                }
                // Only a question that changes nothing is answered again when nobody comes for the answer.
                if matches!(kind, Kind::Read | Kind::List) {
                    let end = (self.clock, self.clock.now().saturating_add(COMES));
                    poll_fn(|cx| desk.poll_step(cx, Step::Answered, Some(end))).await;
                }
                self.turn = at + 1;
                self.saver = desk.is_saving.get().then_some(at);
                self.rests_at = Some(self.clock.now().saturating_add(IDLE));
                self.has_more = storage.has_more();
            } else {
                storage.in_pieces(true);
                let result = storage.ask(if self.has_more { Act::Tidy } else { Act::Rest }).await;
                if !self.has_more && result != Err(Error::Unfinished) {
                    self.rests_at = None;
                }
                // Whatever is wrong with the card, the next one who asks is told.
                self.has_more = self.has_more && result.is_ok() && storage.has_more();
            }
            if !keeps || self.saver.is_none() {
                return;
            }
            next = self.next().await;
        }
    }

    /// There is no card for the next question.
    pub fn refuse(&mut self, next: Option<usize>, error: Error) {
        match next.and_then(|at| self.desks.get(at)) {
            Some(desk) if desk.is_given_up.get() => desk.let_go(),
            Some(desk) if desk.step.get() == Step::Asked => desk.answer(Err(error)),
            Some(_) => {}
            None => (self.rests_at, self.has_more) = (None, false),
        }
        self.saver = self.saver.filter(|at| self.desks[*at].is_saving.get());
    }
}

/// Answers the desks, one question after the other, for as long as it is polled. It borrows the card for each one, so
/// that whoever has it can look after it in between, and puts the date on what changes. It keeps the card for a file that is
/// being saved. A question that takes long is done in [pieces](Storage::in_pieces), and the others are answered between
/// them. When nobody asks, what a call left to do is done, and after a while the card gets what makes its next start faster.
///
/// The sheet goes to the desk that is next, and whoever asked there writes the question on it. Nobody but this has it.
pub async fn serve<'s, B, L>(lend: impl AsyncFn() -> L, desks: &[&DeskOf<'s>], sheet: &'s Sheet, clock: &dyn Clock) -> !
where
    B: Blocks,
    L: DerefMut<Target = Storage<B>>,
{
    let mut round = Round::new(desks, sheet, clock);
    loop {
        let next = round.next().await;
        round.go(&mut *lend().await, next, true).await;
    }
}

/// Tells whoever waits too long that the card is [in use](Error::InUse), for as long as it is polled. It goes beside
/// [`serve`], in the same task. Who saves has the card until the file is whole, and nothing limits how long that is.
///
/// Nobody is told while the card is being prepared. That has an end, and what comes then is the true answer.
pub async fn refuse_late(desks: &[&DeskOf<'_>], clock: &dyn Clock, is_preparing: &dyn Fn() -> bool) -> ! {
    /// In milliseconds. A starting point: longer than any answer of a card that works, but for the first count of what is
    /// free on a large one.
    const PATIENCE: u64 = 3000;

    loop {
        poll_fn(|cx| {
            let now = clock.now();
            let mut next = u64::MAX;
            for desk in desks {
                desk.server.register(cx.waker());
                // Whoever saves has the card.
                if !matches!(desk.step.get(), Step::Asked | Step::Put) || desk.is_saving.get() {
                    continue;
                }
                let since = match desk.waits_since.get() {
                    0 => now,
                    _ if is_preparing() => now,
                    since => since,
                };
                desk.waits_since.set(since);
                let end = since.saturating_add(PATIENCE);
                if now >= end {
                    desk.answer(Err(Error::InUse));
                } else {
                    next = next.min(end);
                }
            }
            if next == u64::MAX { Poll::Pending } else { clock.poll_until(cx, next) }
        })
        .await;
    }
}
