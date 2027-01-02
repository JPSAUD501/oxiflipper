// SPDX-License-Identifier: GPL-3.0-only

//! The one who talks to a program on the cable: a command line for each that opens the port, and in it a session, whose
//! bytes go to a [`Line`](super::link::Line). The commands are carried out in `crates/device`, over what
//! `ports/device.rs` answers. Whoever has the shell asks the person what whoever types may do, and shows that they act.

use core::{
    cell::{Cell, Ref, RefCell, RefMut},
    future::{Future, poll_fn},
    mem::MaybeUninit,
    pin::Pin,
    task::Poll,
};

use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_console::{Effect, Greeting, Shell, Trust, Work};
use oxiflipper_device::BasicCommands;
use oxiflipper_link::Program;
use oxiflipper_operations::{Calls, Typed};
use oxiflipper_ports::WakerSlot;
use oxiflipper_programs::{Typist, Wants};
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_usb::{Plug, Serial};

use crate::{
    arena::Arena,
    placed::Placed,
    platform::{
        cable::{Guest, Role, Stage},
        link::{Line, Sessions},
    },
    ports::{
        device::{Asked, Files, Own},
        offer::Offer,
    },
    usb,
};

const PACKET: usize = 64;
/// How long the last answer may take before the device turns off or starts again, in milliseconds.
const LAST_WORDS: u64 = 100;
const GREETING: Greeting = Greeting { drawing: "", firmware: concat!("Oxiflipper ", env!("CARGO_PKG_VERSION")) };

type Commands = Typed<'static, Asked, &'static Files>;

/// All the buffers of a [`Console`], which are too large for a stack. A new one has nothing in it.
pub struct Memory {
    shell: MaybeUninit<Shell>,
    commands: MaybeUninit<Commands>,
    /// What came from the computer, and what it did not take yet.
    came: Way<[u8; 2 * PACKET]>,
    said: Way<[u8; 4 * PACKET]>,
}

impl Memory {
    pub const fn new() -> Self {
        Self {
            shell: MaybeUninit::uninit(),
            commands: MaybeUninit::uninit(),
            came: Way::new([0; _]),
            said: Way::new([0; _]),
        }
    }
}

/// Bytes on their way from one task to the other.
struct Way<B: ?Sized = [u8]> {
    at: Cell<usize>,
    end: Cell<usize>,
    bytes: RefCell<B>,
}

impl<B> Way<B> {
    const fn new(bytes: B) -> Self {
        Self { at: Cell::new(0), end: Cell::new(0), bytes: RefCell::new(bytes) }
    }
}

impl Way {
    fn is_empty(&self) -> bool {
        self.at.get() == self.end.get()
    }

    fn clear(&self) {
        self.at.set(self.end.get());
    }

    fn has_room_for(&self, count: usize) -> bool {
        self.bytes.borrow().len() - (self.end.get() - self.at.get()) >= count
    }

    fn left(&self) -> Ref<'_, [u8]> {
        Ref::map(self.bytes.borrow(), |bytes| &bytes[self.at.get()..self.end.get()])
    }

    /// So many of those that were left are gone.
    fn went(&self, count: usize) {
        self.at.set(self.at.get() + count);
    }

    fn room(&self) -> RefMut<'_, [u8]> {
        let mut bytes = self.bytes.borrow_mut();
        let (at, end) = (self.at.take(), self.end.get());
        bytes.copy_within(at..end, 0);
        self.end.set(end - at);
        RefMut::map(bytes, |bytes| &mut bytes[end - at..])
    }

    /// So many are in the room.
    fn came(&self, count: usize) {
        self.end.set(self.end.get() + count);
    }
}

/// What the commands ask, each with the owner of what it needs.
pub struct Doors {
    pub own: &'static Own,
    pub files: &'static Files,
    /// It asks the person about a package itself, and [`Console::allow`] is no answer to that.
    pub offer: &'static Offer,
    /// The commands that are on the card.
    pub calls: &'static Calls,
}

pub struct Console {
    calls: &'static Calls,
    own: &'static Own,
    offer: &'static Offer,
    sessions: &'static Sessions,
    /// Until [`Console::run`] has it.
    talk: Cell<Option<Talk>>,
    came: &'static Way,
    said: &'static Way,
    port: Cell<Port>,
    /// It said who it is, and the one who has the port does not know yet.
    called: Cell<Option<Program>>,
    /// Nothing more comes after what is on its way. Until the computer has it.
    is_last: Cell<bool>,
    /// Good until the cable is out.
    trust: Cell<Trust>,
    /// Which time that the cable went in this is, for the session that is open or was the last one.
    plug: Cell<Option<Plug>>,
    was_unplugged: Cell<bool>,
    typist: Cell<Typist>,
    /// Whether the person is asked about a package.
    offers: Cell<bool>,
    /// What the person said about them.
    answer: Cell<Option<bool>>,
    stopped: Cell<Option<Stopped>>,
    /// Until somebody says that it is not.
    is_locked: Cell<bool>,
    /// Something of this is other than it was, for the one who talks.
    is_new: Cell<bool>,
    talker: WakerSlot,
    /// The one who has the port.
    carrier: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Port {
    /// What the program before left is not in order yet.
    Rests,
    /// Another one can come.
    Waits,
    Open,
}

/// What cuts off whatever they do.
#[derive(Clone, Copy)]
enum Stopped {
    /// The person pressed Back.
    ByBack,
    ByLock,
}

struct Talk {
    shell: &'static mut Shell,
    commands: &'static mut Commands,
    /// What comes is for a session, and no command.
    is_carrying: bool,
    program: Option<Program>,
    asks: Option<Wants>,
}

/// The session is over, wherever it was.
struct Left<'c>(&'c Console);

impl Drop for Left<'_> {
    fn drop(&mut self) {
        // At once, also when the card keeps who puts the rest in order.
        self.0.own.let_go();
        self.0.port.set(Port::Rests);
        self.0.is_new();
    }
}

impl Console {
    pub fn new(memory: &'static mut Memory, doors: Doors, sessions: &'static Sessions) -> Self {
        let Doors { own, files, offer, calls } = doors;
        let commands = Typed::new(BasicCommands::new(Asked(own), files), calls);
        let talk = Talk {
            shell: memory.shell.write(Shell::new(Commands::LIST)),
            commands: memory.commands.write(commands),
            is_carrying: false,
            program: None,
            asks: None,
        };
        Self {
            calls,
            own,
            offer,
            sessions,
            talk: Cell::new(Some(talk)),
            came: &memory.came,
            said: &memory.said,
            port: Cell::new(Port::Rests),
            called: Cell::new(None),
            is_last: Cell::new(false),
            trust: Cell::new(Trust::Asks),
            plug: Cell::new(None),
            was_unplugged: Cell::new(false),
            typist: Cell::new(Typist::default()),
            offers: Cell::new(false),
            answer: Cell::new(None),
            stopped: Cell::new(None),
            is_locked: Cell::new(true),
            is_new: Cell::new(false),
            talker: WakerSlot::new(),
            carrier: WakerSlot::new(),
        }
    }

    fn is_new(&self) {
        self.is_new.set(true);
        self.talker.wake();
    }

    /// Whoever types commands. [`Sessions::changed`] says when this is another one.
    pub fn typist(&self) -> Typist {
        self.typist.get()
    }

    /// What the person said about them. It changes nothing when nobody waits for that any more.
    pub fn allow(&self, is_allowed: bool) {
        if self.typist.get().asks.is_some() {
            self.answer.set(Some(is_allowed));
            self.is_new();
        }
    }

    /// The person pressed Back while they act.
    pub fn stop(&self) {
        self.stopped.set(Some(Stopped::ByBack));
        self.is_new();
    }

    /// Whether the device is locked.
    pub fn lock(&self, is_locked: bool) {
        if !self.is_locked.replace(is_locked) && is_locked {
            self.stopped.set(Some(Stopped::ByLock));
            self.is_new();
        }
    }

    /// Serves whoever opens the port, for as long as the device is on. The cable plays this as its usual role meanwhile.
    /// Only once.
    pub async fn run(&'static self) -> ! {
        let mut talk = defmt::unwrap!(self.talk.take());
        loop {
            self.came.clear();
            self.said.clear();
            self.is_last.set(false);
            self.called.set(None);
            self.turn(Port::Waits);
            while self.port.get() == Port::Waits {
                self.stopped.set(None);
                self.waits(None, Until::News(None)).await;
            }
            if self.was_unplugged.take() {
                self.trust.set(Trust::Asks);
                self.sessions.ask_again(ActorWay::Usb);
            }
            if self.trust.get() == Trust::Silent {
                // They may have been away.
                self.trust.set(Trust::Asks);
            }
            self.stopped.set(None);
            talk.shell.open(GREETING, self.trust.get(), millis());
            self.talk(&mut talk).await;
            self.close(&mut talk).await;
        }
    }

    /// A session only carries the bytes, so that what it began is ended well wherever it is dropped.
    pub async fn serve(&self, port: &mut Serial<'_>, guest: &Guest<'_>, plug: Option<Plug>) {
        self.until(|this| this.port.get() == Port::Waits).await;
        if self.plug.replace(plug) != plug {
            // Somebody else can be at the other end now.
            self.was_unplugged.set(true);
        }
        self.turn(Port::Open);
        let _left = Left(self);
        let Serial { reader, writer, .. } = port;
        // Each packet goes from one end to the other at once, because this is there for as long as the program is.
        let hear = async {
            loop {
                self.until(|this| this.came.has_room_for(PACKET)).await;
                let read = poll_fn(|cx| match self.came.room().first_chunk_mut() {
                    Some(room) => reader.poll_read(cx, room),
                    None => Poll::Ready(Ok(0)),
                });
                let Ok(count) = read.await else { return };
                self.came.came(count);
                self.is_new();
            }
        };
        let say = async {
            loop {
                self.until(|this| !this.said.is_empty() || this.is_last.get()).await;
                if let Some(program) = self.called.take() {
                    guest.is_called(program.as_str());
                }
                // After a whole packet the computer would wait for more.
                let count = self.said.left().len().min(PACKET - 1);
                let result = if count > 0 {
                    let result = poll_fn(|cx| writer.poll_write(cx, &self.said.left()[..count])).await;
                    self.said.went(count);
                    self.is_new();
                    result
                } else {
                    let result = writer.settle().await;
                    self.is_last.set(result.is_err());
                    self.is_new();
                    result
                };
                if result.is_err() {
                    return;
                }
            }
        };
        select(hear, say).await;
    }

    fn turn(&self, port: Port) {
        self.port.set(port);
        self.is_new();
        self.carrier.wake();
    }

    /// Waits, for the one who has the port, until this is so.
    fn until(&self, is_so: fn(&Self) -> bool) -> impl Future<Output = ()> {
        poll_fn(move |cx| {
            self.carrier.register(cx.waker());
            if is_so(self) { Poll::Ready(()) } else { Poll::Pending }
        })
    }

    /// Waits, for the one who talks, until then or until this time. What stops them always ends it, and so does a program
    /// that leaves.
    async fn waits(&self, at: Option<u64>, until: Until<'_>) {
        // A tick is no whole part of a millisecond.
        let mut time = at.map(|at| Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)));
        let port = self.port.get();
        poll_fn(|cx| {
            self.talker.register(cx.waker());
            if self.calls.turns.poll_back(cx).is_ready() {
                self.stopped.set(Some(Stopped::ByBack));
            }
            let is_over = self.stopped.get().is_some()
                || self.port.get() != port
                || match until {
                    Until::Stopped => false,
                    Until::News(line) => self.is_new.take() | line.is_some_and(|line| line.poll_stirred(cx).is_ready()),
                }
                || time.as_mut().is_some_and(|time| Pin::new(time).poll(cx).is_ready());
            if is_over { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    /// The command line and its sessions, until the program leaves, or the device is to turn off or to start again.
    async fn talk(&self, talk: &mut Talk) {
        let mut line = None;
        while self.port.get() == Port::Open {
            // A command with much to do leaves room for the others.
            yield_now().await;
            let (mut goes_on, mut wakes_at) = (true, None);
            self.look(talk);
            let mut has_moved = false;
            if let Some(open) = &line {
                has_moved = self.carry(open, talk);
                goes_on = false;
                if !has_moved && self.said.has_room_for(1) && open.is_over() {
                    line = None;
                    self.own.let_go();
                    if !self.own.is_ending() {
                        talk.is_carrying = false;
                        talk.shell.session_ended();
                        continue;
                    }
                }
            } else {
                let count = talk.shell.feed(&self.came.left());
                self.came.went(count);
                has_moved |= count > 0;
                self.show(talk);
                let work = talk.shell.work(talk.commands, millis());
                let Either::First(work) = select(work, self.waits(None, Until::Stopped)).await else { continue };
                match work {
                    Work::Again => {}
                    Work::Wait(at) => (goes_on, wakes_at) = (false, at),
                    Work::Ask(_) => talk.asks = Some(Wants::Act),
                    Work::AskFor(operation) => talk.asks = Some(Wants::Once(operation)),
                    Work::AskNoMore => talk.asks = None,
                    Work::OpenSession => {
                        line = self.sessions.open(ActorWay::Usb);
                        talk.is_carrying = line.is_some();
                        if line.is_none() {
                            talk.shell.refuse_session("the Flipper is locked");
                        }
                    }
                }
                self.trust.set(talk.shell.trust());
                self.show(talk);
                let count = talk.shell.take(&mut self.said.room());
                self.said.came(count);
                has_moved |= count > 0;
            }
            if has_moved {
                self.carrier.wake();
            } else if self.own.is_ending() && !goes_on && self.said.has_room_for(1) {
                return self.end_well().await;
            } else if !goes_on || !self.said.has_room_for(1) {
                // Nothing is dropped now, and what stopped is looked at in the next round.
                self.waits(wakes_at, Until::News(line.as_ref())).await;
            }
        }
    }

    /// Hears what the person did.
    fn look(&self, talk: &mut Talk) {
        match self.stopped.take() {
            Some(Stopped::ByBack) => talk.shell.stop(millis()),
            Some(Stopped::ByLock) => talk.shell.set_locked(true),
            None => {}
        }
        talk.shell.set_locked(self.is_locked.get());
        if let Some(is_allowed) = self.answer.take() {
            talk.shell.decide(if is_allowed { Trust::Yes } else { Trust::No });
            talk.asks = None;
        }
    }

    /// Carries some bytes of a session, and says whether there were any.
    fn carry(&self, line: &Line<'_>, talk: &mut Talk) -> bool {
        // First what was typed after the command that starts a session.
        let heard = talk.shell.left();
        let fed = line.feed(heard.left());
        heard.skip(fed);
        let mut moved = fed;
        if heard.is_empty() {
            let count = line.feed(&self.came.left());
            self.came.went(count);
            moved += count;
        }
        let count = line.take(&mut self.said.room());
        self.said.came(count);
        let program = line.program();
        if program.is_some() && program != talk.program {
            self.called.set(program);
        }
        talk.program = program;
        moved + count > 0
    }

    /// Waits until the computer has all that was said.
    async fn end_well(&self) {
        self.is_last.set(true);
        self.carrier.wake();
        let until = millis() + LAST_WORDS;
        while self.is_last.get() && self.port.get() == Port::Open && millis() < until {
            self.stopped.set(None);
            self.waits(Some(until), Until::News(None)).await;
        }
    }

    /// The program left, or the device ends. A script types its last command and leaves, and that can go on for a while. Back
    /// stops it as any other.
    async fn close(&self, talk: &mut Talk) {
        talk.shell.set_locked(self.is_locked.get());
        if talk.is_carrying {
            talk.shell.left().clear();
            talk.shell.session_ended();
            talk.is_carrying = false;
        } else {
            talk.shell.feed(&self.came.left());
        }
        let mut goes_on = true;
        while goes_on {
            self.show(talk);
            let mut acts = || self.tell(Typist { asks: None, acts: true });
            let work = talk.shell.close(talk.commands, millis(), &mut acts);
            match select(work, self.waits(None, Until::Stopped)).await {
                Either::First(None) => goes_on = false,
                Either::First(at) => self.waits(at, Until::Stopped).await,
                Either::Second(()) => {}
            }
            self.look(talk);
        }
        self.own.let_go();
        talk.asks = None;
        self.show(talk);
        self.sessions.end().await;
    }

    fn show(&self, talk: &Talk) {
        self.tell(Typist { asks: talk.asks, acts: talk.shell.acts().is_some_and(|effect| effect > Effect::Reads) });
    }

    fn tell(&self, typist: Typist) {
        let offers = self.offer.is_shown();
        // The command looks for how it ended again and again, so a package is seen soon.
        if self.typist.replace(typist) != typist || self.offers.replace(offers) != offers {
            self.sessions.is_new();
        }
        if typist.asks.is_none() {
            self.answer.set(None);
        }
    }
}

/// What the one who talks waits for, beside the end.
#[derive(Clone, Copy)]
enum Until<'l> {
    Stopped,
    /// Anything, and what is new on this line.
    News(Option<&'l Line<'l>>),
}

impl Role for Console {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let plug = stage.users.look().plug;
        let session = async move |port: &mut Serial<'_>, guest: &Guest<'_>| self.serve(port, guest, plug).await;
        Placed::lasting(arena, || async move {
            let known = self.own.on_the_cable();
            usb::command_line(stage, known.name(), session).await;
        })
    }
}

fn millis() -> u64 {
    Instant::now().as_millis()
}
