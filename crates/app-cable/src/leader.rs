// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    ops::Deref,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use oxiflipper_kit::{Button, By, Leader, Led, MESSAGE, Missing, Mistake, News, Refusal};

use crate::{NEWS, ring::Ring};

/// Two of the longest messages, each with its length in front of it.
const ROOM: usize = 2 * (MESSAGE + 2);

/// Between the app that a program opened and the link by which that program leads it.
pub struct LeadDesk {
    table: RefCell<Table>,
}

struct Table {
    wish: Wish,
    /// The text or the bytes of the wish, and then the sentence of the answer.
    text: [u8; NEWS],
    length: usize,
    said: Ring<u8, ROOM>,
    is_led: bool,
    is_open: bool,
    app: WakerRegistration,
    asker: WakerRegistration,
    listener: WakerRegistration,
}

#[derive(Clone, Copy)]
enum Wish {
    None,
    Waits(Kind),
    /// The app has it.
    Told,
    /// With the code of what went wrong.
    Answered(Option<u32>),
}

/// A [`Led`], without its text.
#[derive(Clone, Copy)]
enum Kind {
    Open,
    PressNamed,
    PressAt(u32),
    Release,
    TapNamed,
    TapAt(u32),
    Bytes,
}

/// Why the app does not get to hear it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unheard {
    /// It did not answer the last one yet.
    Busy,
    /// It is longer than [`NEWS`].
    TooLong,
    /// The app closed.
    Closed,
}

impl Default for LeadDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl LeadDesk {
    pub const fn new() -> Self {
        let table = Table {
            wish: Wish::None,
            text: [0; _],
            length: 0,
            said: Ring::new(0),
            is_led: true,
            is_open: true,
            app: WakerRegistration::new(),
            asker: WakerRegistration::new(),
            listener: WakerRegistration::new(),
        };
        Self { table: RefCell::new(table) }
    }

    /// The program wants this. [`answer`](Self::answer) says how it went.
    pub fn ask(&self, led: Led<'_>) -> Result<(), Unheard> {
        let table = &mut *self.table.borrow_mut();
        if !table.is_open {
            return Err(Unheard::Closed);
        }
        if !matches!(table.wish, Wish::None) {
            return Err(Unheard::Busy);
        }
        let (kind, text): (_, &[u8]) = match led {
            Led::Open(file) => (Kind::Open, file.as_bytes()),
            Led::Press(Button::Named(name)) => (Kind::PressNamed, name.as_bytes()),
            Led::Press(Button::At(at)) => (Kind::PressAt(at), &[]),
            Led::Release => (Kind::Release, &[]),
            Led::Tap(Button::Named(name)) => (Kind::TapNamed, name.as_bytes()),
            Led::Tap(Button::At(at)) => (Kind::TapAt(at), &[]),
            Led::Bytes(bytes) => (Kind::Bytes, bytes),
        };
        table.text.get_mut(..text.len()).ok_or(Unheard::TooLong)?.copy_from_slice(text);
        (table.wish, table.length) = (Wish::Waits(kind), text.len());
        table.app.wake();
        Ok(())
    }

    /// Waits for as long as the app takes, and gives its answer to `read`. None is that it closed. It can be dropped where
    /// it waits, and then the answer is there for the next time.
    pub async fn answer<R>(&self, read: impl FnOnce(Result<(), Mistake<'_>>) -> R) -> Option<R> {
        let mut read = Some(read);
        poll_fn(|cx| {
            let table = &mut *self.table.borrow_mut();
            table.asker.register(cx.waker());
            let Wish::Answered(code) = table.wish else {
                return if table.is_open { Poll::Pending } else { Poll::Ready(None) };
            };
            table.wish = Wish::None;
            let text = str::from_utf8(&table.text[..table.length]).unwrap_or_default();
            let answer = code.map_or(Ok(()), |code| Err(Mistake { code, text }));
            Poll::Ready(read.take().map(|read| read(answer)))
        })
        .await
    }

    /// Waits for the next message of the app to the program. None is that it closed.
    pub async fn message<'b>(&self, into: &'b mut [u8; MESSAGE]) -> Option<&'b [u8]> {
        let length = poll_fn(|cx| {
            let table = &mut *self.table.borrow_mut();
            table.listener.register(cx.waker());
            let mut length = [0; 2];
            if table.said.take(&mut length) == length.len() {
                let length = usize::from(u16::from_le_bytes(length)).min(MESSAGE);
                table.said.take(&mut into[..length]);
                return Poll::Ready(Some(length));
            }
            if table.is_open { Poll::Pending } else { Poll::Ready(None) }
        })
        .await?;
        into.get(..length)
    }

    /// The program is gone, or the person ended it with Back. What the app says after this reaches nobody.
    pub fn leave(&self) {
        let table = &mut *self.table.borrow_mut();
        (table.is_led, table.wish) = (false, Wish::None);
        table.said.clear();
    }
}

/// The [`Leader`] of the app that is open.
pub struct AppLeader<D: Deref<Target = LeadDesk>> {
    desk: Option<D>,
}

impl<D: Deref<Target = LeadDesk>> AppLeader<D> {
    /// With no desk when it was the person who opened the app.
    pub const fn new(desk: Option<D>) -> Self {
        Self { desk }
    }

    /// What the app hears next. Its text is in `into`.
    ///
    /// A [`Led::Press`] and a [`Led::Tap`] count as a key that sends for as long as the app hears of them, and with
    /// [`Led::Release`] and after a [`Led::Tap`] what lasts while a key is held ends.
    pub fn poll_news<'b>(&mut self, cx: &mut Context<'_>, into: &'b mut [u8; NEWS]) -> Poll<News<'b>> {
        let Some(desk) = &self.desk else { return Poll::Pending };
        let table = &mut *desk.table.borrow_mut();
        table.app.register(cx.waker());
        let Wish::Waits(kind) = table.wish else { return Poll::Pending };
        table.wish = Wish::Told;
        let bytes = &mut into[..table.length];
        bytes.copy_from_slice(&table.text[..table.length]);
        let bytes = &*bytes;
        let text = str::from_utf8(bytes).unwrap_or_default();
        Poll::Ready(News::Led(match kind {
            Kind::Open => Led::Open(text),
            Kind::PressNamed => Led::Press(Button::Named(text)),
            Kind::PressAt(at) => Led::Press(Button::At(at)),
            Kind::Release => Led::Release,
            Kind::TapNamed => Led::Tap(Button::Named(text)),
            Kind::TapAt(at) => Led::Tap(Button::At(at)),
            Kind::Bytes => Led::Bytes(bytes),
        }))
    }

    fn desk(&self) -> Result<&LeadDesk, Refusal> {
        const NOBODY: Refusal = Refusal::Missing(Missing::Computer);
        self.desk.as_deref().filter(|desk| desk.table.borrow().is_led).ok_or(NOBODY)
    }
}

impl<D: Deref<Target = LeadDesk>> Leader for AppLeader<D> {
    /// A sentence that is too long loses its end.
    fn answer(&mut self, answer: Result<(), Mistake<'_>>) -> Result<(), Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        let Wish::Told = table.wish else { return Err(Refusal::NotPossible) };
        let text = answer.err().map_or("", |mistake| mistake.text);
        let text = &text.as_bytes()[..text.floor_char_boundary(table.text.len())];
        table.text[..text.len()].copy_from_slice(text);
        table.length = text.len();
        table.wish = Wish::Answered(answer.err().map(|mistake| mistake.code));
        table.asker.wake();
        Ok(())
    }

    /// While the program is too slow for what the app says, this is [`InUse`](Refusal::InUse).
    fn send(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        let length = u16::try_from(bytes.len()).ok().filter(|_| bytes.len() <= MESSAGE).ok_or(Refusal::NotPossible)?;
        if table.said.room() < 2 + bytes.len() {
            return Err(Refusal::InUse(By::Other));
        }
        table.said.put(&length.to_le_bytes());
        table.said.put(bytes);
        table.listener.wake();
        Ok(())
    }
}

impl<D: Deref<Target = LeadDesk>> Drop for AppLeader<D> {
    fn drop(&mut self) {
        if let Some(desk) = &self.desk {
            let table = &mut *desk.table.borrow_mut();
            table.is_open = false;
            table.asker.wake();
            table.listener.wake();
        }
    }
}
