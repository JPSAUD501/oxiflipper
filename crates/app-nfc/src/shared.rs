// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, task::Waker};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    waitqueue::AtomicWaker,
};
use oxiflipper_calls::{Crosses as _, NfcNews, Reader, Told, Writer, put_news};
use oxiflipper_kit::{
    CardId, Ending, LONGEST_COMMAND, News, Part, Refusal, Role,
    nfc::{Card as _, Cycles, Frame, Front, Prepared, Reply, blocks::Message, frame::LONGEST_FRAME},
};
use oxiflipper_nfc::Bytes;

/// What one piece of news takes at most: a frame with a parity of its own, and a few bytes that say what it is.
const LONGEST_NEWS: usize = LONGEST_FRAME + LONGEST_FRAME / 8 + 12;
const _: () = assert!(LONGEST_NEWS > LONGEST_COMMAND + 12);

/// Where one piece of news is while the app hears it.
pub struct Room {
    bytes: [u8; LONGEST_NEWS],
    frame: Frame,
}

impl Default for Room {
    fn default() -> Self {
        Self::new()
    }
}

impl Room {
    pub const fn new() -> Self {
        Self { bytes: [0; LONGEST_NEWS], frame: Frame::new() }
    }
}

/// Of the news that wait for the app.
const ROOM: usize = 1024;
/// How long each of them is, in front of it.
const LENGTH: usize = 2;

/// How a use of the radio ended. It is told after all that came before it, and there is always room for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum End {
    Ended(Ending),
    Lost(Refusal),
}

/// What the card that the device is needs in the middle of a conversation.
#[expect(clippy::large_enum_variant, reason = "there is one of it")]
enum Side {
    /// It knows all by itself, or there is none.
    Nothing,
    Frames(Prepared),
    Program(Answer),
    /// It is to be made of this. The worker takes it as soon as it can.
    Ntag(CardId, Bytes<{ Role::LONGEST_MEMORY }>),
}

/// What such a card begins with.
pub(crate) enum Start<'a> {
    Nothing,
    Frames(Front),
    Program,
    /// At most [`Role::LONGEST_MEMORY`] bytes.
    Ntag(CardId, &'a [u8]),
}

#[expect(clippy::large_enum_variant, reason = "there is one of it")]
pub(crate) enum Answer {
    Nobody,
    /// The app works on it.
    Waits,
    Ready(Message),
}

/// What the interrupt of a card and the tasks both have.
pub(crate) struct Shared {
    inner: Mutex<CriticalSectionRawMutex, RefCell<Inner>>,
    told: AtomicWaker,
    taken: AtomicWaker,
}

struct Inner {
    bytes: [u8; ROOM],
    start: usize,
    end: usize,
    /// Only the last one counts.
    progress: Option<u8>,
    ending: Option<End>,
    side: Side,
    /// How many commands are among the news. An answer is to the last one that the app heard, so it is too late when there
    /// is another one.
    asks: u8,
}

impl Inner {
    fn put(&mut self, news: News<'_>) -> bool {
        if !self.try_to_put(news) {
            if self.start == 0 {
                return false;
            }
            self.bytes.copy_within(self.start..self.end, 0);
            (self.start, self.end) = (0, self.end - self.start);
            if !self.try_to_put(news) {
                return false;
            }
        }
        self.asks += u8::from(matches!(news, News::Asked(_)));
        true
    }

    fn try_to_put(&mut self, news: News<'_>) -> bool {
        let Some((length, rest)) = self.bytes[self.end..].split_first_chunk_mut::<LENGTH>() else { return false };
        let mut to = Writer::new(rest);
        let does_cross = put_news(&news, &mut to);
        let Some(count) = to.finish().filter(|_| does_cross) else { return false };
        *length = (count as u16).to_le_bytes();
        self.end += LENGTH + count;
        true
    }

    fn take(&mut self, room: &mut [u8; LONGEST_NEWS]) -> Option<usize> {
        let (length, rest) = self.bytes[self.start..self.end].split_first_chunk::<LENGTH>()?;
        let count = usize::from(u16::from_le_bytes(*length));
        room.get_mut(..count)?.copy_from_slice(rest.get(..count)?);
        self.start += LENGTH + count;
        Some(count)
    }
}

impl Shared {
    pub const fn new() -> Self {
        Self {
            inner: Mutex::new(RefCell::new(Inner {
                bytes: [0; ROOM],
                start: 0,
                end: 0,
                progress: None,
                ending: None,
                side: Side::Nothing,
                asks: 0,
            })),
            told: AtomicWaker::new(),
            taken: AtomicWaker::new(),
        }
    }

    fn with<T>(&self, then: impl FnOnce(&mut Inner) -> T) -> T {
        self.inner.lock(|inner| then(&mut inner.borrow_mut()))
    }

    /// Whether there was room for it. Frames that nobody takes are lost, and whoever cannot lose one waits for
    /// [room](Self::has_room) before.
    pub fn tell(&self, news: News<'_>) -> bool {
        let has_fit = self.with(|inner| inner.put(news));
        self.wake();
        has_fit
    }

    pub fn progress(&self, percent: u8) {
        self.with(|inner| inner.progress = Some(percent));
        self.wake();
    }

    pub fn forget_progress(&self) {
        self.with(|inner| inner.progress = None);
    }

    pub fn end(&self, end: End) {
        self.with(|inner| inner.ending = Some(end));
        self.wake();
    }

    /// An end that the app did not hear yet was not a good one.
    pub fn spoil(&self, ending: Ending) {
        self.with(|inner| {
            if let Some(End::Ended(before)) = &mut inner.ending {
                *before = ending;
            }
        });
    }

    pub fn wake(&self) {
        self.told.wake();
    }

    /// Another use of the radio begins, or none. What the one before did not tell is of no use any more, and neither is how
    /// it ended.
    #[inline(never)] // The large ones go over the stack.
    pub fn start(&self, start: &Start<'_>) {
        self.with(|inner| {
            (inner.start, inner.end, inner.asks) = (0, 0, 0);
            inner.progress = None;
            inner.ending = None;
            inner.side = match start {
                Start::Nothing => Side::Nothing,
                Start::Frames(front) => Side::Frames(Prepared::new(*front)),
                Start::Program => Side::Program(Answer::Nobody),
                Start::Ntag(id, memory) => {
                    let mut bytes = Bytes::new();
                    bytes.extend(memory);
                    Side::Ntag(*id, bytes)
                }
            };
        });
        self.taken.wake();
    }

    /// Whether [`next`](Self::next) has something. `only_ends` is for an app that hears nothing else now, and `keeps_end`
    /// for one that still has to wait for that.
    pub fn has_next(&self, waker: &Waker, only_ends: bool, keeps_end: bool) -> bool {
        self.told.register(waker);
        self.with(|inner| {
            let has_news = inner.start != inner.end || inner.progress.is_some();
            has_news && !only_ends || inner.ending.is_some() && !keeps_end
        })
    }

    /// The next news, then how far it is, and at last how it ended.
    pub fn next<'r>(&self, room: &'r mut Room, only_ends: bool) -> Option<News<'r>> {
        let Room { bytes, frame } = room;
        let count = if only_ends { None } else { self.with(|inner| inner.take(bytes)) };
        let Some(count) = count else {
            return self.with(|inner| {
                let progress = inner.progress.take_if(|_| !only_ends).map(|percent| News::Progress(Part::Nfc, percent));
                progress.or_else(|| {
                    Some(match inner.ending.take()? {
                        End::Ended(ending) => News::Ended(Part::Nfc, ending),
                        End::Lost(refusal) => News::Lost(Part::Nfc, refusal),
                    })
                })
            });
        };
        self.taken.wake();
        let news = match Told::read(&mut Reader::new(&bytes[..count])).ok()? {
            Told::Field(part, field) => return Some(News::Field(part, field)),
            Told::Gone(part) => return Some(News::Gone(part)),
            Told::Nfc(news) => news.open().ok()?,
            _ => return None,
        };
        Some(match news {
            NfcNews::Card(card) => News::Card(card),
            NfcNews::ReadInPart(card, trouble) => News::ReadInPart(card, trouble),
            NfcNews::Asked(command) => {
                self.with(|inner| inner.asks = inner.asks.saturating_sub(1));
                News::Asked(command)
            }
            NfcNews::Chosen => News::Chosen,
            NfcNews::Frame(wave) => {
                wave.put_in(frame);
                News::Frame(frame)
            }
        })
    }

    /// Whether half of the room is free, so that a card and that it left both fit.
    pub fn has_room(&self, waker: &Waker) -> bool {
        self.taken.register(waker);
        self.with(|inner| inner.end - inner.start < ROOM / 2)
    }

    /// Gets an answer ready. None is that the device is no such card.
    pub fn prepare(&self, start: &[u8], answer: Option<&Frame>) -> Option<Result<(), Refusal>> {
        self.with_frames(|card| card.prepare(start, answer).map_err(|_| Refusal::NotPossible))
    }

    /// The number of the card that is to be made, and how much memory comes with it.
    pub fn ntag(&self) -> Option<(CardId, usize)> {
        self.with(|inner| match &inner.side {
            Side::Ntag(id, bytes) => Some((*id, bytes.len())),
            _ => None,
        })
    }

    /// Four bytes of that memory, and zeros after its end.
    pub fn ntag_page(&self, at: usize) -> [u8; 4] {
        self.with(|inner| {
            let mut page = [0; 4];
            if let Side::Ntag(_, bytes) = &inner.side {
                bytes.iter().skip(at * 4).zip(&mut page).for_each(|(byte, place)| *place = *byte);
            }
            page
        })
    }

    /// Does this to the card of prepared answers.
    pub fn with_frames<T>(&self, then: impl FnOnce(&mut Prepared) -> T) -> Option<T> {
        self.with(|inner| match &mut inner.side {
            Side::Frames(card) => Some(then(card)),
            _ => None,
        })
    }

    /// A reader says this to that card. The answer is copied, because the app may prepare another one meanwhile.
    pub fn hear(&self, frame: &Frame, answer: &mut Frame) -> Heard {
        let heard = self.with_frames(|card| {
            let was_chosen = card.is_chosen();
            let reply = match card.heard(frame) {
                Reply::Send { frame, after, is_last } => {
                    answer.clone_from(frame);
                    Replied::Send { after, is_last }
                }
                Reply::Silence => Replied::Silence,
                Reply::Sleep => Replied::Sleep,
            };
            Heard { was_chosen, is_chosen: card.is_chosen(), reply }
        });
        heard.unwrap_or(Heard { was_chosen: false, is_chosen: false, reply: Replied::Silence })
    }

    /// A reader says this to the card that is a program. It says whether the app hears of it.
    pub fn ask(&self, command: &[u8]) -> bool {
        let is_heard = self.with(|inner| {
            let is_heard = inner.put(News::Asked(command));
            inner.side = Side::Program(if is_heard { Answer::Waits } else { Answer::Nobody });
            is_heard
        });
        self.wake();
        is_heard
    }

    /// The app answers the last command that it heard. One that nobody waits for any more is nothing to anybody.
    pub fn answer(&self, bytes: &[u8]) {
        self.with(|inner| {
            if let Side::Program(answer @ Answer::Waits) = &mut inner.side
                && inner.asks == 0
            {
                let mut message = Message::new();
                message.extend(bytes);
                *answer = Answer::Ready(message);
            }
        });
    }

    /// Puts the answer of the app into this, when it is there.
    pub fn take_answer(&self, into: &mut Message) -> bool {
        self.with(|inner| {
            let Side::Program(answer) = &mut inner.side else { return false };
            let Answer::Ready(message) = answer else { return false };
            into.extend(message);
            *answer = Answer::Nobody;
            true
        })
    }
}

pub(crate) struct Heard {
    pub was_chosen: bool,
    pub is_chosen: bool,
    pub reply: Replied,
}

/// A [`Reply`] whose frame is somewhere else.
#[derive(Clone, Copy)]
pub(crate) enum Replied {
    Send { after: Cycles, is_last: bool },
    Silence,
    Sleep,
}

impl Replied {
    pub fn with(self, frame: &Frame) -> Reply<'_> {
        match self {
            Self::Send { after, is_last } => Reply::Send { frame, after, is_last },
            Self::Silence => Reply::Silence,
            Self::Sleep => Reply::Sleep,
        }
    }
}
