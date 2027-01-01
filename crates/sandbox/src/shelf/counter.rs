// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    ops::ControlFlow,
    task::{Context, Poll},
};

use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    WakerSlot,
    mods::{About, Among, Answer, Ask, Delete, Key, Kin, Listed, Right, Shelf, Trouble, Which, is_for},
};

use super::record::Record;

/// Where one asker puts a question and gets what comes of it, a thing at a time. The one who answers is a task of its own,
/// so nothing of the asker crosses but this.
pub struct Counter {
    inner: RefCell<Inner>,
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
    question: Option<Question>,
    item: Option<Item>,
    reply: Option<Reply>,
    answer: Option<Result<Answer, Trouble>>,
    /// For a list: how many were among those that are wanted, and whether the asker has enough of them.
    count: u16,
    has_enough: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Free,
    Asked,
    Served,
    /// The asker went away, and the keeper does not know it yet.
    GivenUp,
}

/// What an [`Ask`] is without what is the asker's own.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub(super) enum Question {
    Folders,
    List { is_first: bool },
    Open(Wanted),
    Explain { protocol: Protocol, file: Line },
    Deed(Deed),
}

/// What is looked up of one mod or done with it, and nothing comes after that.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub(super) enum Deed {
    About(Target),
    Trust { key: Key, kin: Kin },
    Allow { key: Key, right: Right, is_allowed: bool },
    Install { from: Line, folder: Text<32>, is_unsigned: bool },
    Delete { key: Key, how: Delete },
}

/// A mod, and the file that the person opens it with.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Wanted {
    pub key: Key,
    pub file: Option<Line>,
}

#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub(super) enum Target {
    Key(Key),
    Path(Line),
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
    fn of(ask: &Ask<'_>) -> Option<Self> {
        Some(match ask {
            Ask::Folders(_) => Self::Folders,
            Ask::List { from, .. } => Self::List { is_first: *from == 0 },
            Ask::About { which: Which::Key(key), .. } => Self::Deed(Deed::About(Target::Key((*key).clone()))),
            Ask::About { which: Which::Path(path), .. } => Self::Deed(Deed::About(Target::Path(Line::whole(path)?))),
            Ask::Trust { key, kin } => Self::Deed(Deed::Trust { key: (*key).clone(), kin: *kin }),
            Ask::Allow { key, right, is_allowed } => {
                Self::Deed(Deed::Allow { key: (*key).clone(), right: *right, is_allowed: *is_allowed })
            }
            Ask::Open { key, file } => {
                let file = match file {
                    Some(file) => Some(Line::whole(file)?),
                    None => None,
                };
                Self::Open(Wanted { key: (*key).clone(), file })
            }
            Ask::Explain { protocol, file, .. } => Self::Explain { protocol: *protocol, file: Line::whole(file)? },
            Ask::Install { from, folder, is_unsigned, .. } => Self::Deed(Deed::Install {
                from: Line::whole(from)?,
                folder: Text::whole(folder)?,
                is_unsigned: *is_unsigned,
            }),
            Ask::Delete { key, how, .. } => Self::Deed(Deed::Delete { key: (*key).clone(), how: *how }),
        })
    }
}

impl Inner {
    fn reset(&mut self) {
        (self.state, self.question, self.item, self.reply, self.answer) = (State::Free, None, None, None, None);
        (self.count, self.has_enough) = (0, false);
    }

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
        let inner = Inner {
            state: State::Free,
            question: None,
            item: None,
            reply: None,
            answer: None,
            count: 0,
            has_enough: false,
        };
        Self { inner: RefCell::new(inner), asker: WakerSlot::new(), keeper: WakerSlot::new() }
    }

    /// Gives something to the asker, and waits until it has it. One who went away has it at once.
    pub(super) async fn offer(&self, item: Item) -> Reply {
        self.inner.borrow_mut().item = Some(item);
        self.asker.wake();
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            let mut inner = self.inner.borrow_mut();
            let has_gone = inner.state != State::Served;
            match inner.reply.take().or(has_gone.then_some(Reply::Goes)) {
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

    pub(super) fn finish(&self, answer: Result<Answer, Trouble>) {
        let mut inner = self.inner.borrow_mut();
        if inner.state == State::Served {
            inner.answer = Some(answer);
        } else {
            inner.reset();
        }
        self.asker.wake();
    }

    /// Comes back when nobody waits for the answer any more.
    pub(super) async fn given_up(&self) {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            if self.inner.borrow().state == State::GivenUp { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    fn question(&self) -> Option<Question> {
        let mut inner = self.inner.borrow_mut();
        let question = inner.question.take()?;
        inner.state = State::Served;
        Some(question)
    }
}

impl Shelf for Counter {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        self.asker.register(cx.waker());
        let mut inner = self.inner.borrow_mut();
        match inner.state {
            State::Free => {
                let Some(question) = Question::of(ask) else { return Poll::Ready(Err(Trouble::NotFound)) };
                (inner.state, inner.question) = (State::Asked, Some(question));
                self.keeper.wake();
            }
            State::Served => {
                if let Some(item) = inner.item.take() {
                    inner.reply = Some(inner.take(ask, item));
                    self.keeper.wake();
                }
                if let Some(answer) = inner.answer.take() {
                    let count = inner.count;
                    inner.reset();
                    let is_list = matches!(ask, Ask::List { .. });
                    return Poll::Ready(if is_list { answer.map(|_| Answer::Count(count)) } else { answer });
                }
            }
            State::Asked | State::GivenUp => {}
        }
        Poll::Pending
    }

    fn give_up(&self) {
        let mut inner = self.inner.borrow_mut();
        match inner.state {
            State::Asked => inner.reset(),
            State::Served if inner.answer.is_some() => inner.reset(),
            State::Served => inner.state = State::GivenUp,
            State::Free | State::GivenUp => {}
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

    /// Comes back when somebody asks for something.
    pub async fn wanted(&self) {
        let counters = [&self.front, &self.asked];
        poll_fn(|cx| {
            counters.iter().for_each(|counter| counter.keeper.register(cx.waker()));
            let is_asked = counters.iter().any(|counter| counter.inner.borrow().question.is_some());
            if is_asked { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// Whoever asks hears that it did not work. It is for when there is no memory to answer.
    pub fn refuse(&self) {
        while let Some((counter, _)) = self.question() {
            counter.finish(Err(Trouble::Failed));
        }
    }

    /// The next question, and where it was asked.
    pub(super) fn question(&self) -> Option<(&Counter, Question)> {
        [&self.front, &self.asked].into_iter().find_map(|counter| Some((counter, counter.question()?)))
    }

    pub(super) async fn next(&self) -> (&Counter, Question) {
        loop {
            match self.question() {
                Some(next) => return next,
                None => self.wanted().await,
            }
        }
    }

    pub(super) fn is_front(&self, counter: &Counter) -> bool {
        core::ptr::eq(counter, &self.front)
    }
}
