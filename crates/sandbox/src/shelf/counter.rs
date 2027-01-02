// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Ref, RefCell},
    future::poll_fn,
    mem::replace,
    ops::ControlFlow,
    task::{Context, Poll},
};

use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    Stop, WakerSlot,
    mods::{About, Among, Answer, Ask, Delete, Key, Kin, Listed, Right, Shelf, Trouble, Which, is_for},
};

use super::record::Record;

/// Where one asker puts a question and gets what comes of it, a thing at a time. The one who answers is a task of its own,
/// so nothing of the asker crosses but this.
pub struct Counter {
    /// It is there from when it is asked until [`finish`](Self::finish), and nobody writes there meanwhile.
    question: RefCell<Question>,
    inner: RefCell<Inner>,
    /// The asker went away, and the keeper does not know it yet.
    gone: Stop,
    asker: WakerSlot,
    keeper: WakerSlot,
}

/// Where the mods are asked for.
pub struct Counters {
    /// The work of the screen that is on, which comes first.
    pub front: Counter,
    /// What an operation without a screen does.
    pub asked: Counter,
}

struct Inner {
    state: State,
    item: Option<Item>,
    reply: Option<Reply>,
    /// What is known of the answer until it is [done](State::Done).
    answer: Answer,
    /// For a list: how many were among those that are wanted, and whether the asker has enough of them.
    count: u16,
    has_enough: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Free,
    Asked,
    Served,
    Done(Result<(), Trouble>),
}

/// What an [`Ask`] is without what is the asker's own.
pub(super) struct Question {
    pub what: What,
    /// The mod that it is about, and the file of it or for it. Either is only there when there is one.
    pub wanted: Wanted,
}

pub(super) enum What {
    Folders,
    List {
        is_first: bool,
    },
    Open,
    Explain(Protocol),
    /// By its file, when there is one.
    About,
    Trust(Kin),
    Allow(Right, bool),
    Install {
        folder: Text<32>,
        is_unsigned: bool,
    },
    Delete(Delete),
}

/// A mod, and the file that the person opens it with, which is empty when there is none.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Wanted {
    pub key: Key,
    pub file: Line,
}

impl Wanted {
    pub const NOTHING: Self = Self { key: Key::Mod(Text::EMPTY), file: Line::EMPTY };

    pub fn file(&self) -> Option<&str> {
        Some(self.file.as_str()).filter(|file| !file.is_empty())
    }
}

#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the texts in")]
pub(super) enum Item {
    Folder(Text<32>),
    /// One of all of them. The asker says whether it is among those that it wants.
    Row(Record),
    Listed(Listed),
    About(About),
    Fact {
        name: Text<64>,
        value: Line,
    },
    Progress(u32, u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reply {
    Goes,
    /// It wants to know all of this one.
    Wants,
}

impl Question {
    /// None is that a name is longer than any can be.
    fn put(&mut self, ask: &Ask<'_>) -> Option<()> {
        let (what, key, file) = match *ask {
            Ask::Folders(_) => (What::Folders, None, ""),
            Ask::List { from, .. } => (What::List { is_first: from == 0 }, None, ""),
            Ask::About { which: Which::Key(key), .. } => (What::About, Some(key), ""),
            Ask::About { which: Which::Path(path), .. } => (What::About, None, path),
            Ask::Trust { key, kin } => (What::Trust(kin), Some(key), ""),
            Ask::Allow { key, right, is_allowed } => (What::Allow(right, is_allowed), Some(key), ""),
            Ask::Open { key, file } => (What::Open, Some(key), file.unwrap_or_default()),
            Ask::Explain { protocol, file, .. } => (What::Explain(protocol), None, file),
            Ask::Install { from, folder, is_unsigned, .. } => {
                (What::Install { folder: Text::whole(folder)?, is_unsigned }, None, from)
            }
            Ask::Delete { key, how, .. } => (What::Delete(how), Some(key), ""),
        };
        (self.what, self.wanted.file) = (what, Line::whole(file)?);
        if let Some(key) = key {
            self.wanted.key = key.clone();
        }
        Some(())
    }
}

impl Inner {
    fn take(&mut self, ask: &mut Ask<'_>, item: Item) -> Reply {
        match (ask, item) {
            (Ask::Folders(each), Item::Folder(folder)) => each(folder.as_str()),
            (Ask::List { of, from, .. }, Item::Row(record)) if is_among(of, &record) => {
                self.count = self.count.saturating_add(1);
                return if self.count > *from && !self.has_enough { Reply::Wants } else { Reply::Goes };
            }
            (Ask::List { each, .. }, Item::Listed(listed)) => self.has_enough = each(listed) == ControlFlow::Break(()),
            (Ask::About { show, .. }, Item::About(about)) => show(about),
            (Ask::Explain { tell, .. }, Item::Fact { name, value }) => tell(Fact::new(name.as_str(), value.as_str())),
            (Ask::Install { progress, .. } | Ask::Delete { progress, .. }, Item::Progress(done, total)) => {
                progress(done, total);
            }
            _ => {}
        }
        Reply::Goes
    }
}

fn is_among(of: &Among<'_>, record: &Record) -> bool {
    match of {
        Among::All => true,
        Among::Folders(folders) => folders.iter().any(|folder| folder.eq_ignore_ascii_case(record.group())),
        Among::With(word) => has_word(record.name.as_str(), word) || has_word(record.purpose.as_str(), word),
        Among::Keys(keys) => record.key().is_some_and(|key| keys.contains(&key)),
        Among::Opening(path) => record.opens.as_str().lines().any(|files| is_for(files, path)),
    }
}

/// Whatever the capitals of both.
fn has_word(text: &str, word: &str) -> bool {
    let small = |text: &str, at: usize| {
        let mut letters = text[at..].chars().flat_map(char::to_lowercase);
        word.chars().flat_map(char::to_lowercase).all(|letter| letters.next() == Some(letter))
    };
    text.char_indices().map(|(at, _)| at).chain([text.len()]).any(|at| small(text, at))
}

impl Default for Counter {
    fn default() -> Self {
        Self::new()
    }
}

impl Counter {
    pub const fn new() -> Self {
        let (item, reply, answer) = (None, None, Answer::Done);
        Self {
            question: RefCell::new(Question { what: What::Folders, wanted: Wanted::NOTHING }),
            inner: RefCell::new(Inner { state: State::Free, item, reply, answer, count: 0, has_enough: false }),
            gone: Stop::new(),
            asker: WakerSlot::new(),
            keeper: WakerSlot::new(),
        }
    }

    /// Gives something to the asker, and waits until it has it. One who went away has it at once.
    pub(super) async fn offer(&self, item: Item) -> Reply {
        self.show(item);
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let reply = self.inner.borrow_mut().reply.take();
            match reply.or(self.gone.is_stopped().then_some(Reply::Goes)) {
                Some(reply) => Poll::Ready(reply),
                None => Poll::Pending,
            }
        })
        .await
    }

    /// The same without waiting. One that the asker did not look at yet is not worth anything any more.
    pub(super) fn show(&self, item: Item) {
        self.inner.borrow_mut().item = Some(item);
        self.asker.wake();
    }

    /// What the answer is when it went well. It is not there yet.
    pub(super) fn tell(&self, answer: Answer) {
        self.inner.borrow_mut().answer = answer;
    }

    pub(super) fn finish(&self, end: Result<(), Trouble>) {
        let has_gone = self.gone.is_stopped();
        self.gone.again();
        self.inner.borrow_mut().state = if has_gone { State::Free } else { State::Done(end) };
        self.asker.wake();
    }

    /// Stops what nobody waits for any more.
    pub(super) const fn gone(&self) -> &Stop {
        &self.gone
    }

    /// Only for whoever answers it, until [`finish`](Self::finish).
    pub(super) fn question(&self) -> Ref<'_, Question> {
        self.question.borrow()
    }
}

impl Shelf for Counter {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        self.asker.register(cx.waker());
        let inner = &mut *self.inner.borrow_mut();
        if inner.state == State::Free {
            if self.question.borrow_mut().put(ask).is_none() {
                return Poll::Ready(Err(Trouble::NotFound));
            }
            (inner.state, inner.item, inner.reply, inner.answer) = (State::Asked, None, None, Answer::Done);
            (inner.count, inner.has_enough) = (0, false);
            self.keeper.wake();
        }
        // What is there is still of the one who went away.
        if self.gone.is_stopped() {
            return Poll::Pending;
        }
        if let Some(item) = inner.item.take() {
            inner.reply = Some(inner.take(ask, item));
            self.keeper.wake();
        }
        let State::Done(end) = inner.state else { return Poll::Pending };
        inner.state = State::Free;
        let answer = if let Ask::List { .. } = ask {
            Answer::Count(inner.count)
        } else {
            replace(&mut inner.answer, Answer::Done)
        };
        Poll::Ready(end.map(|()| answer))
    }

    fn give_up(&self) {
        let mut inner = self.inner.borrow_mut();
        match inner.state {
            State::Served => self.gone.stop(),
            _ => inner.state = State::Free,
        }
        self.keeper.wake();
    }
}

impl Default for Counters {
    fn default() -> Self {
        Self::new()
    }
}

impl Counters {
    pub const fn new() -> Self {
        Self { front: Counter::new(), asked: Counter::new() }
    }

    fn all(&self) -> [&Counter; 2] {
        [&self.front, &self.asked]
    }

    /// Comes back when somebody asks for something.
    pub async fn wanted(&self) {
        poll_fn(|cx| {
            let is_asked = self.all().into_iter().any(|counter| {
                counter.keeper.register(cx.waker());
                counter.inner.borrow().state == State::Asked
            });
            if is_asked { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// Whoever asks hears that what is open leaves no memory to answer.
    pub fn refuse(&self) {
        while let Some(counter) = self.next() {
            counter.finish(Err(Trouble::NoRoom));
        }
    }

    /// Where the next question was asked, which is served from now on.
    pub(super) fn next(&self) -> Option<&Counter> {
        self.all().into_iter().find(|counter| {
            let state = &mut counter.inner.borrow_mut().state;
            let is_asked = *state == State::Asked;
            if is_asked {
                *state = State::Served;
            }
            is_asked
        })
    }

    /// Wakes whoever waits when somebody asks, or goes away.
    pub(super) fn register(&self, cx: &Context<'_>) {
        self.all().into_iter().for_each(|counter| counter.keeper.register(cx.waker()));
    }

    pub(super) fn is_front(&self, counter: &Counter) -> bool {
        core::ptr::eq(counter, &self.front)
    }
}
