// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, Ref, RefCell, RefMut},
    convert::Infallible,
    future::{Future, poll_fn},
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use oxiflipper_calls::{Bad, LONGEST_TOLD, REQUEST, Request, Writer, put_answer, put_news, read_pulses, read_strokes};
use oxiflipper_design::Line;
use oxiflipper_kit::{Leaves, Led, MADE, News, Part, Refusal, Rights, STROKES, Stroke, Trouble, signal::Pulse};
use oxiflipper_ports::WakerSlot;

use crate::{
    drivers::Can,
    guard::{Guard, Press},
};

/// Between an app and the drivers of the radios, the readers, the cable and the pins. On one side is [`Guest`](crate::Guest),
/// which passes on what the app wants as the bytes that it is, and on the other whoever [serves](crate::serve) it, reads
/// them, and decides with what is known here whether the app may. So a firmware only has the code for it while somebody
/// serves, and may [bring](Self::lacks) it when an app asks for the first of it.
///
/// Each side waits in one task. The person may do something from any.
pub struct Window {
    turn: Cell<Turn>,
    /// What somebody serves now, and what somebody would bring.
    there: Cell<Can>,
    brings: Cell<Can>,
    /// Whose turn it is with what the app wants, after the one who has it.
    left: Cell<Can>,
    /// What the app asked for last, or what it hears, and what goes back.
    request: RefCell<[u8; LONGEST_TOLD]>,
    length: Cell<usize>,
    reply: RefCell<[u8; REQUEST]>,
    /// A file as the app names it, and then where that is.
    file: RefCell<Line>,
    guard: RefCell<Guard>,
    person: Cell<Person>,
    guest: WakerSlot,
    drivers: WakerSlot,
}

/// Who goes on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// The app is at work, and wants nothing from here.
    Works,
    /// The app has nothing to do, and hears of whatever comes.
    Waits,
    /// It wants something of one of these, which nobody serves yet.
    Lacks(Can),
    /// It wants something of one of these.
    Asks(Can),
    /// A driver does it.
    Serves,
    /// The driver wants to know something before it goes on.
    Wonders(Wonders),
    Knows(Knows),
    /// It is done, and the answer is this long. Otherwise what the app said made no sense.
    Done(Result<usize, Bad>),
    /// Something came for the app.
    Comes(Comes),
    /// What the app gave for that.
    Gives,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wonders {
    /// What the key does that the app hears of.
    Press,
    /// Where a file of the app is.
    Place { is_written: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Knows {
    Press(Press),
    Place(Result<(), Trouble>),
}

/// What comes of the hardware for the app.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comes {
    News {
        /// A program that leads the app pressed something, as the person let it.
        is_key: bool,
    },
    Pulses {
        part: Part,
        most: u8,
    },
    Strokes {
        from: u32,
        most: u8,
    },
}

/// What a guest hears of what the app asked for.
pub(crate) enum Hears {
    Wonders(Wonders),
    Done(Result<usize, Bad>),
}

/// What the person did since the app opened. Whoever has drivers looks for itself what is new of it.
#[derive(Clone, Copy)]
struct Person {
    is_locked: bool,
    /// How often, and how the last time.
    left: (u8, Leaves),
    keys: (u8, bool),
}

impl Person {
    const NEW: Self = Self { is_locked: false, left: (0, Leaves::Back), keys: (0, false) };
}

/// What the person did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// They went away from what the app sends, with Back, or because something else is on the display.
    Leaves(Leaves),
    Locks(bool),
    /// The key went down, or came up, that the app last heard of.
    Key(bool),
}

impl Window {
    /// `named` are the rights that the package names, and `given` those that the person gave.
    pub const fn new(named: Rights, given: Rights) -> Self {
        Self {
            turn: Cell::new(Turn::Works),
            there: Cell::new(Can::NOTHING),
            brings: Cell::new(Can::NOTHING),
            left: Cell::new(Can::NOTHING),
            request: RefCell::new([0; _]),
            length: Cell::new(0),
            reply: RefCell::new([0; _]),
            file: RefCell::new(Line::EMPTY),
            guard: RefCell::new(Guard::new(named, given)),
            person: Cell::new(Person::NEW),
            guest: WakerSlot::new(),
            drivers: WakerSlot::new(),
        }
    }

    /// One for an app that has nothing to do with the hardware.
    pub const fn shut() -> Self {
        Self::new(Rights::NONE, Rights::NONE)
    }

    /// Under the lock the app gets nothing of the hardware, and what a key began is over but for the 5 V. The drivers hear of
    /// it with [`watch`](Self::watch), and end it.
    pub fn lock(&self, is_locked: bool) {
        if self.person.get().is_locked == is_locked {
            return;
        }
        self.guard.borrow_mut().lock(is_locked);
        self.acts(|person| person.is_locked = is_locked);
    }

    /// The same for what else a person does that ends what they have to watch.
    pub fn leaves(&self, how: Leaves) {
        self.guard.borrow_mut().leaves(how);
        self.acts(|person| person.left = (person.left.0.wrapping_add(1), how));
    }

    /// The key came up that the app heard of last. What goes on for as long as it is down ends.
    pub fn key_up(&self) {
        self.key(false);
    }

    /// The key that the app hears of next goes down, or it came up.
    pub(crate) fn key(&self, is_down: bool) {
        self.acts(|person| person.keys = (person.keys.0.wrapping_add(1), is_down));
    }

    fn acts(&self, act: impl FnOnce(&mut Person)) {
        let mut person = self.person.get();
        act(&mut person);
        self.person.set(person);
        self.drivers.wake();
    }

    /// It is the turn of this side.
    fn goes(&self, side: &WakerSlot, turn: Turn) {
        self.turn.set(turn);
        side.wake();
    }

    fn poll<T>(&self, side: &WakerSlot, cx: &Context<'_>, of: impl FnOnce(Turn) -> Option<T>) -> Poll<T> {
        side.register(cx.waker());
        of(self.turn.get()).map_or(Poll::Pending, Poll::Ready)
    }

    /// What one side says to the other now: what the app asks for, hears or gives.
    pub(crate) fn message(&self) -> Ref<'_, [u8]> {
        Ref::map(self.request.borrow(), |request| request.get(..self.length.get()).unwrap_or_default())
    }
}

/// The side of the app.
impl Window {
    pub(crate) fn guard(&self) -> RefMut<'_, Guard> {
        self.guard.borrow_mut()
    }

    /// Where the guest puts what the app said last.
    pub(crate) fn request(&self) -> RefMut<'_, [u8; LONGEST_TOLD]> {
        self.request.borrow_mut()
    }

    pub(crate) fn reply(&self) -> RefMut<'_, [u8; REQUEST]> {
        self.reply.borrow_mut()
    }

    pub(crate) fn file(&self) -> RefMut<'_, Line> {
        self.file.borrow_mut()
    }

    /// Ready when something came for the app, which is the first thing to do then, with [`Guest::come`](crate::Guest::come).
    /// Nobody may look at what else there is before this, or it would be lost.
    pub async fn comes(&self) {
        struct Waits<'w>(&'w Window);
        impl Drop for Waits<'_> {
            fn drop(&mut self) {
                if self.0.turn.get() == Turn::Waits {
                    self.0.goes(&self.0.drivers, Turn::Works);
                }
            }
        }
        let waits = Waits(self);
        poll_fn(|cx| {
            if self.turn.get() == Turn::Works {
                self.goes(&self.drivers, Turn::Waits);
            }
            self.poll(&self.guest, cx, |turn| matches!(turn, Turn::Comes(_)).then_some(()))
        })
        .await;
        drop(waits);
    }

    /// Takes what came. The app is at work with it from here on.
    pub(crate) fn take(&self) -> Option<Comes> {
        let Turn::Comes(comes) = self.turn.get() else { return None };
        self.turn.set(Turn::Works);
        Some(comes)
    }

    /// The app gave so many bytes for what a driver wanted of it, and they are in the place of the request.
    pub(crate) async fn give(&self, length: usize) -> Result<(), Bad> {
        self.length.set(length);
        self.goes(&self.drivers, Turn::Gives);
        let done = poll_fn(|cx| {
            self.poll(&self.guest, cx, |turn| if let Turn::Done(done) = turn { Some(done) } else { None })
        });
        let done = done.await;
        self.turn.set(Turn::Works);
        done.map(drop)
    }

    /// Passes on a request of this length. False is that nobody is there for it, and nobody would come, which nobody has to
    /// when it `is_end`.
    pub(crate) fn ask(&self, of: Can, is_end: bool, length: usize) -> bool {
        let (there, brings) = (of.and(self.there.get()), of.and(self.brings.get()));
        let turn = match (there, brings) {
            (Can::NOTHING, Can::NOTHING) => return false,
            (Can::NOTHING, _) if is_end => return false,
            (Can::NOTHING, brings) => Turn::Lacks(brings),
            (there, _) => Turn::Asks(there),
        };
        self.length.set(length);
        self.goes(&self.drivers, turn);
        true
    }

    pub(crate) fn poll_hears(&self, cx: &Context<'_>) -> Poll<Hears> {
        let hears = self.poll(&self.guest, cx, |turn| match turn {
            Turn::Wonders(what) => Some(Hears::Wonders(what)),
            Turn::Done(done) => Some(Hears::Done(done)),
            _ => None,
        });
        if let Poll::Ready(Hears::Done(_)) = hears {
            self.turn.set(Turn::Works);
        }
        hears
    }

    pub(crate) fn pressed(&self, press: Press) {
        self.goes(&self.drivers, Turn::Knows(Knows::Press(press)));
    }

    pub(crate) fn placed(&self, place: Result<Line, Trouble>) {
        let place = place.map(|place| *self.file.borrow_mut() = place);
        self.goes(&self.drivers, Turn::Knows(Knows::Place(place)));
    }
}

/// The side of the drivers.
impl Window {
    /// From here on somebody serves these, for as long as the app is open.
    pub(crate) fn open(&self, can: Can) {
        self.there.set(self.there.get().or(can));
        if let Turn::Lacks(of) = self.turn.get()
            && of.has(can)
        {
            self.goes(&self.drivers, Turn::Asks(of.and(can)));
        }
    }

    /// Ready when the app asks for the first of what can do this, which waits for it then. Whoever calls this has its code
    /// somewhere, and either [serves](crate::serve) the app after it, or says why that [cannot be](Self::cannot). It begins
    /// to wait before the app runs.
    pub async fn lacks(&self, can: Can) {
        self.brings.set(self.brings.get().or(can));
        poll_fn(|cx| self.poll(&self.drivers, cx, |turn| matches!(turn, Turn::Lacks(of) if of.has(can)).then_some(())))
            .await;
    }

    /// The app may ask for it again.
    pub fn cannot(&self, why: Refusal) {
        let mut to = self.reply.borrow_mut();
        let mut to = Writer::new(&mut *to);
        put_answer(&mut to, Err(why));
        self.goes(&self.guest, Turn::Done(Ok(to.length())));
    }

    pub(crate) async fn asked(&self, can: Can) {
        let of = poll_fn(|cx| {
            self.poll(&self.drivers, cx, |turn| match turn {
                Turn::Asks(of) if of.and(can) != Can::NOTHING => Some(of),
                _ => None,
            })
        });
        self.left.set(of.await.without(can));
        self.turn.set(Turn::Serves);
    }

    pub(crate) fn answers(&self, done: Result<usize, Bad>) {
        match self.left.get() {
            Can::NOTHING => self.goes(&self.guest, Turn::Done(done)),
            left => self.goes(&self.drivers, Turn::Asks(left)),
        }
    }

    async fn wonders(&self, what: Wonders) -> Knows {
        self.goes(&self.guest, Turn::Wonders(what));
        let knows = |turn| if let Turn::Knows(knows) = turn { Some(knows) } else { None };
        let knows = poll_fn(|cx| self.poll(&self.drivers, cx, knows)).await;
        self.turn.set(Turn::Serves);
        knows
    }

    pub(crate) async fn press(&self) -> Press {
        match self.wonders(Wonders::Press).await {
            Knows::Press(press) => press,
            Knows::Place(_) => Press::default(),
        }
    }

    /// Where the file is on the card for which the app has this name.
    pub(crate) async fn place(&self, name: &str, is_written: bool) -> Result<Line, Trouble> {
        *self.file.borrow_mut() = Line::whole(name).ok_or(Trouble::BadName)?;
        match self.wonders(Wonders::Place { is_written }).await {
            Knows::Place(place) => place.map(|()| self.file.borrow().clone()),
            Knows::Press(_) => Err(Trouble::Gone),
        }
    }

    /// What comes of this while the app has nothing to do. None is that the app does something again, and then it was
    /// dropped: what there is for the app waits until then where it is.
    pub async fn idle<T>(&self, next: impl Future<Output = T>) -> Option<T> {
        poll_fn(|cx| self.poll(&self.drivers, cx, |turn| (turn == Turn::Waits).then_some(()))).await;
        let works = poll_fn(|cx| self.poll(&self.drivers, cx, |turn| (turn != Turn::Waits).then_some(())));
        match select(works, next).await {
            Either::First(()) => None,
            Either::Second(next) => Some(next),
        }
    }

    /// Gives what came to an app that [waits](Self::idle), which hears of it next. Whoever has the drivers gives only what
    /// it listens to. False is that it does not cross, and then the app hears nothing.
    pub fn tell(&self, news: &News<'_>) -> bool {
        self.guard.borrow_mut().told(news);
        let length = {
            let mut request = self.request.borrow_mut();
            let mut to = Writer::new(&mut *request);
            if put_news(news, &mut to) { to.finish() } else { None }
        };
        let Some(length) = length else { return false };
        self.length.set(length);
        let is_key = matches!(news, News::Led(Led::Press(_) | Led::Tap(_)));
        self.goes(&self.guest, Turn::Comes(Comes::News { is_key }));
        true
    }

    /// Has an app that [waits](Self::idle) make the next pulses of its signal with this part, as many as there is room
    /// for, which is at most [`MADE`]. [`Making`](oxiflipper_kit::Making) says when, and for how many. Nothing is the end of
    /// the signal. None is that what it gave made no sense, and then it is over.
    pub async fn pulses<'i>(&self, part: Part, into: &'i mut [Pulse]) -> Option<&'i [Pulse]> {
        let most = into.len().min(MADE) as u8;
        self.gives(Comes::Pulses { part, most }).await;
        let pulses = read_pulses(&self.message(), into);
        self.goes(&self.guest, Turn::Done(pulses.map(|_| 0)));
        pulses.ok()
    }

    /// The same for what is typed from this stroke on, at most [`STROKES`]. Fewer are the last ones. Whoever types them
    /// wipes each, and besides those the device keeps none.
    pub async fn strokes<'i>(&self, from: u32, into: &'i mut [Stroke]) -> Option<&'i [Stroke]> {
        let most = into.len().min(STROKES) as u8;
        self.gives(Comes::Strokes { from, most }).await;
        let strokes = read_strokes(&self.message(), into);
        // It may be a password. The compiler may not say that nobody reads this.
        core::hint::black_box(&mut *self.request.borrow_mut()).fill(0);
        self.goes(&self.guest, Turn::Done(strokes.map(|_| 0)));
        strokes.ok()
    }

    async fn gives(&self, what: Comes) {
        self.goes(&self.guest, Turn::Comes(what));
        poll_fn(|cx| self.poll(&self.drivers, cx, |turn| (turn == Turn::Gives).then_some(()))).await;
    }

    /// Says what the person does that ends something, or lets it begin, for as long as the app is open. What is over by the
    /// time that it is said is left out. It is the first thing to do, before the app is [served](crate::serve).
    pub async fn watch(&self, act: &mut dyn FnMut(Act)) -> Infallible {
        let mut seen = Person::NEW;
        poll_fn(|cx| {
            self.drivers.register(cx.waker());
            let now = self.person.get();
            if now.is_locked != seen.is_locked {
                act(Act::Locks(now.is_locked));
            }
            if now.left != seen.left {
                act(Act::Leaves(now.left.1));
            }
            if now.keys != seen.keys {
                act(Act::Key(now.keys.1));
            }
            seen = now;
            Poll::Pending
        })
        .await
    }
}

/// Who is there for a request. None is that it is not one for the hardware.
pub(crate) const fn of(request: &Request<'_>) -> Option<Can> {
    Some(match request {
        Request::Stop(part) => Can::of(*part),
        Request::KeepSending(part) => Can::of(*part).and(Can::SENDS),
        Request::OnAir(_) => Can::AIR,
        Request::Nfc(_) => Can::NFC,
        Request::Rfid(_) => Can::RFID,
        Request::ContactKey(_) => Can::CONTACT_KEY,
        Request::Wired(_) => Can::WIRED,
        Request::OneWire(_) => Can::ONE_WIRE,
        Request::Bluetooth(_) => Can::BLUETOOTH,
        Request::Computer(_) => Can::COMPUTER,
        _ => return None,
    })
}
