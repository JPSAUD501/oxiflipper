// SPDX-License-Identifier: GPL-3.0-only

//! The one who talks to a program on the cable: a command line for each that opens the port, and in it a session, whose
//! bytes go to a [`Line`](super::link::Line). The commands are carried out in `crates/device`, over what
//! `ports/device.rs` answers. Whoever has the shell asks the person what whoever types may do, and shows that they act.

use core::{
    cell::Cell,
    future::pending,
    mem::{self, MaybeUninit},
};

use embassy_futures::{
    select::{Either, Either3, select, select3},
    yield_now,
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, pipe::Pipe, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_console::{Effect, Greeting, Shell, Trust, Work};
use oxiflipper_device::{AboutCommands, DeviceCommands, FileCommands};
use oxiflipper_link::Program;
use oxiflipper_operations::{Caller, Calls};
use oxiflipper_programs::{Typist, Wants};
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_usb::{Plug, Serial};

use crate::{
    arena::Arena,
    placed::Placed,
    platform::{
        cable::{Guest, Role, Stage},
        link::Sessions,
    },
    ports::{
        device::{Asked, Files, Own},
        offer::Offer,
    },
    usb,
};

const PACKET: usize = 64;
/// How long the last answer may take before the device turns off or starts again.
const LAST_WORDS: Duration = Duration::from_millis(100);
const GREETING: Greeting = Greeting { drawing: "", firmware: concat!("Oxiflipper ", env!("CARGO_PKG_VERSION")) };

/// All that a person can type. Two that are joined are one again.
type Commands =
    (((FileCommands<&'static Files>, DeviceCommands<Asked>), Caller<'static>), AboutCommands<Asked, &'static Files>);

/// All the buffers of a [`Console`], which are too large for a stack. A new one has nothing in it.
pub struct Memory {
    shell: MaybeUninit<Shell<Commands>>,
    commands: MaybeUninit<Commands>,
    /// What came from the computer, and what it did not take yet.
    came: Pipe<NoopRawMutex, 64>,
    said: Pipe<NoopRawMutex, 256>,
}

impl Memory {
    pub const fn new() -> Self {
        Self { shell: MaybeUninit::uninit(), commands: MaybeUninit::uninit(), came: Pipe::new(), said: Pipe::new() }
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
    came: &'static Pipe<NoopRawMutex, 64>,
    said: &'static Pipe<NoopRawMutex, 256>,
    /// All that the session before left is in order, and another can begin.
    ready: Signal<NoopRawMutex, ()>,
    is_open: Cell<bool>,
    /// A program opened the port, or left.
    turned: Signal<NoopRawMutex, ()>,
    /// It said who it is.
    called: Signal<NoopRawMutex, Program>,
    /// Nothing more comes after what is on its way, and then the computer has it.
    last: Signal<NoopRawMutex, ()>,
    sent: Signal<NoopRawMutex, ()>,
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
    stopped: Signal<NoopRawMutex, Stopped>,
    /// Until somebody says that it is not.
    is_locked: Cell<bool>,
    answered: Signal<NoopRawMutex, ()>,
}

/// What cuts off whatever they do.
#[derive(Clone, Copy)]
enum Stopped {
    /// The person pressed Back.
    ByBack,
    ByLock,
}

/// What a command line keeps from one program to the next.
pub struct Talk {
    shell: &'static mut Shell<Commands>,
    commands: &'static mut Commands,
    own: &'static Own,
    /// What was typed after the command that starts a session.
    rest: Rest,
    /// What came since then. It is not in [`Console::go`], which is dropped when the program leaves.
    came: Rest<PACKET>,
    /// What comes is for a session, and no command.
    is_carrying: bool,
    asks: Option<Wants>,
}

/// Bytes on their way, of which some may have gone.
struct Rest<const SIZE: usize = { 2 * PACKET }> {
    bytes: [u8; SIZE],
    at: usize,
    end: usize,
}

impl<const SIZE: usize> Rest<SIZE> {
    const EMPTY: Self = Self { bytes: [0; SIZE], at: 0, end: 0 };

    fn left(&self) -> &[u8] {
        &self.bytes[self.at..self.end]
    }

    fn is_empty(&self) -> bool {
        self.at == self.end
    }

    fn fill(&mut self, write: impl FnOnce(&mut [u8; SIZE]) -> usize) {
        (self.at, self.end) = (0, write(&mut self.bytes));
    }
}

/// The session is over, wherever it was.
struct Left<'c>(&'c Console);

impl Drop for Left<'_> {
    fn drop(&mut self) {
        // At once, also when the card keeps who puts the rest in order.
        self.0.own.let_go();
        self.0.is_open.set(false);
        self.0.turned.signal(());
    }
}

impl Console {
    pub fn new(memory: &'static mut Memory, doors: Doors, sessions: &'static Sessions) -> Self {
        let Doors { own, files, offer, calls } = doors;
        let commands = (
            ((FileCommands::new(files), DeviceCommands::new(Asked(own))), Caller::new(calls)),
            AboutCommands::new(Asked(own), files),
        );
        let talk = Talk {
            shell: memory.shell.write(Shell::new()),
            commands: memory.commands.write(commands),
            own,
            rest: Rest::EMPTY,
            came: Rest::EMPTY,
            is_carrying: false,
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
            ready: Signal::new(),
            is_open: Cell::new(false),
            turned: Signal::new(),
            called: Signal::new(),
            last: Signal::new(),
            sent: Signal::new(),
            trust: Cell::new(Trust::Asks),
            plug: Cell::new(None),
            was_unplugged: Cell::new(false),
            typist: Cell::new(Typist::default()),
            offers: Cell::new(false),
            answer: Cell::new(None),
            stopped: Signal::new(),
            is_locked: Cell::new(true),
            answered: Signal::new(),
        }
    }

    /// Whoever types commands. [`Sessions::changed`] says when this is another one.
    pub fn typist(&self) -> Typist {
        self.typist.get()
    }

    /// What the person said about them. It changes nothing when nobody waits for that any more.
    pub fn allow(&self, is_allowed: bool) {
        if self.typist.get().asks.is_some() {
            self.answer.set(Some(is_allowed));
            self.answered.signal(());
        }
    }

    /// The person pressed Back while they act.
    pub fn stop(&self) {
        self.stopped.signal(Stopped::ByBack);
    }

    async fn stops(&self) -> Stopped {
        match select(self.stopped.wait(), self.calls.turns.back()).await {
            Either::First(stopped) => stopped,
            Either::Second(()) => Stopped::ByBack,
        }
    }

    /// Whether the device is locked.
    pub fn lock(&self, is_locked: bool) {
        if !self.is_locked.replace(is_locked) && is_locked {
            self.stopped.signal(Stopped::ByLock);
        }
    }

    /// Serves whoever opens the port, for as long as the device is on. The cable plays this as its usual role meanwhile.
    /// Only once.
    pub async fn run(&'static self) -> ! {
        let mut talk = self.begin();
        loop {
            self.opened().await;
            self.talk(&mut talk).await;
        }
    }

    /// Only once.
    pub fn begin(&self) -> Talk {
        defmt::unwrap!(self.talk.take())
    }

    /// A session only carries the bytes, so that what it began is ended well wherever it is dropped.
    pub async fn serve(&self, port: &mut Serial<'_>, guest: &Guest<'_>, plug: Option<Plug>) {
        self.ready.wait().await;
        if self.plug.replace(plug) != plug {
            // Somebody else can be at the other end now.
            self.was_unplugged.set(true);
        }
        self.is_open.set(true);
        self.turned.signal(());
        let _left = Left(self);
        let Serial { reader, writer, .. } = port;
        let hear = async {
            let mut packet = [0; PACKET];
            while let Ok(count) = reader.read(&mut packet).await {
                self.came.write_all(&packet[..count]).await;
            }
        };
        let say = async {
            let mut packet = [0; PACKET];
            loop {
                let result = match select(self.said.read(&mut packet), self.last.wait()).await {
                    Either::First(count) => writer.write(&packet[..count]).await,
                    Either::Second(()) => writer.settle().await.inspect(|()| self.sent.signal(())),
                };
                if result.is_err() {
                    return;
                }
            }
        };
        let call = async {
            loop {
                guest.is_called(self.called.wait().await.as_str());
            }
        };
        select3(hear, say, call).await;
    }

    /// Waits until a program opens the port.
    pub async fn opened(&self) {
        self.came.clear();
        self.said.clear();
        self.last.reset();
        self.called.reset();
        self.ready.signal(());
        self.turned.wait().await;
        self.ready.reset();
    }

    /// In the place of a command line that did not come: why, until the program leaves. Nobody reads what it says.
    pub async fn says_only(&self, why: &str) {
        let left = async {
            while self.is_open.get() {
                self.turned.wait().await;
            }
        };
        let say = async {
            for text in ["\r\n", why, "\r\n"] {
                self.said.write_all(text.as_bytes()).await;
            }
            loop {
                self.came.read(&mut [0; PACKET]).await;
            }
        };
        select(left, say).await;
    }

    /// The other end of [`Console::serve`], for the program that has the port now.
    pub async fn talk(&self, talk: &mut Talk) {
        if self.was_unplugged.take() {
            self.trust.set(Trust::Asks);
            self.sessions.ask_again(ActorWay::Usb);
        }
        if self.trust.get() == Trust::Silent {
            // They may have been away.
            self.trust.set(Trust::Asks);
        }
        self.stopped.reset();
        talk.shell.open(GREETING, self.trust.get(), millis());
        let left = async {
            while self.is_open.get() {
                self.turned.wait().await;
            }
        };
        select(left, self.go(talk)).await;
        talk.shell.set_locked(self.is_locked.get());
        if !talk.is_carrying {
            // A script types its last command and leaves.
            talk.shell.feed(talk.came.left());
            let mut packet = [0; PACKET];
            while let Ok(count) = self.came.try_read(&mut packet) {
                talk.shell.feed(&packet[..count]);
            }
        }
        talk.end_session();
        // The last command can go on for a while, and Back stops it as any other.
        let mut acts = || self.tell(Typist { asks: None, acts: true });
        loop {
            self.show(talk);
            let goes_on = async {
                match talk.close(&mut acts).await {
                    Some(at) => reaches(at).await,
                    None => return false,
                }
                true
            };
            match select(goes_on, self.stops()).await {
                Either::First(true) => {}
                Either::First(false) => break,
                Either::Second(stopped) => talk.stop(stopped),
            }
        }
        self.show(talk);
        self.sessions.end().await;
    }

    /// The command line, until the device is to turn off or to start again.
    async fn go(&self, talk: &mut Talk) {
        let mut said = Rest::<PACKET>::EMPTY;
        loop {
            // A command with much to do leaves room for the others.
            yield_now().await;
            talk.shell.set_locked(self.is_locked.get());
            if let Some(is_allowed) = self.answer.take() {
                talk.shell.decide(if is_allowed { Trust::Yes } else { Trust::No });
                talk.asks = None;
            }
            let count = talk.shell.feed(talk.came.left());
            talk.came.at += count;
            let mut has_moved = count > 0;
            self.show(talk);
            let (mut goes_on, mut wakes_at) = (true, None);
            match select(talk.shell.work(talk.commands, millis()), self.stops()).await {
                Either::First(Work::Again) => {}
                Either::First(Work::Wait(at)) => (goes_on, wakes_at) = (false, at),
                Either::First(Work::Ask(_)) => talk.asks = Some(Wants::Act),
                Either::First(Work::AskFor(operation)) => talk.asks = Some(Wants::Once(operation)),
                Either::First(Work::AskNoMore) => talk.asks = None,
                Either::First(Work::OpenSession) => {
                    self.said.write_all(said.left()).await;
                    said = Rest::EMPTY;
                    self.show(talk);
                    self.carry(talk).await;
                    if self.own.is_ending() {
                        return self.end_well().await;
                    }
                }
                Either::Second(stopped) => {
                    talk.stop(stopped);
                    continue;
                }
            }
            self.trust.set(talk.shell.trust());
            self.show(talk);
            if said.is_empty() {
                said.fill(|room| talk.shell.take(room));
            }
            if let Ok(count) = self.said.try_write(said.left()) {
                said.at += count;
                has_moved |= count > 0;
            }
            if self.own.is_ending() && !goes_on && said.is_empty() {
                return self.end_well().await;
            }
            if has_moved || goes_on && said.is_empty() {
                continue;
            }

            let has_room = async {
                match said.is_empty() {
                    true => pending().await,
                    false => self.said.write(said.left()).await,
                }
            };
            let more = async {
                match talk.came.is_empty() {
                    true => self.came.read(&mut talk.came.bytes).await,
                    false => pending().await,
                }
            };
            let time = async {
                match wakes_at {
                    Some(at) => reaches(at).await,
                    None => pending().await,
                }
            };
            // Nothing is dropped now, and what stopped is looked at in the next round.
            match select3(has_room, more, select3(time, self.answered.wait(), self.stops())).await {
                Either3::First(count) => said.at += count,
                Either3::Second(count) => (talk.came.at, talk.came.end) = (0, count),
                Either3::Third(Either3::Third(stopped)) => talk.stop(stopped),
                Either3::Third(_) => {}
            }
        }
    }

    /// The bytes of a session, until its program ends it. When this is dropped, the session is over too.
    async fn carry(&self, talk: &mut Talk) {
        let Some(line) = self.sessions.open(ActorWay::Usb) else {
            talk.shell.refuse_session("the Flipper is locked");
            return;
        };
        talk.is_carrying = true;
        talk.rest.fill(|room| talk.shell.left(room));
        let Talk { rest, came, .. } = talk;
        let hear = async {
            loop {
                while !rest.is_empty() {
                    rest.at += line.feed(rest.left()).await;
                }
                while !came.is_empty() {
                    came.at += line.feed(came.left()).await;
                }
                let count = self.came.read(&mut came.bytes).await;
                (came.at, came.end) = (0, count);
            }
        };
        let say = async {
            let (mut packet, mut called) = ([0; PACKET], None);
            while let Some(count) = line.take(&mut packet).await {
                self.said.write_all(&packet[..count]).await;
                let program = line.program();
                if mem::replace(&mut called, program) != program
                    && let Some(program) = program
                {
                    self.called.signal(program);
                }
            }
        };
        select(hear, say).await;
        drop(line);
        self.own.let_go();
        talk.rest = Rest::EMPTY;
        if !self.own.is_ending() {
            talk.is_carrying = false;
            talk.shell.session_ended();
        }
    }

    /// Waits until the computer has all that was said.
    async fn end_well(&self) {
        self.sent.reset();
        self.last.signal(());
        select(self.sent.wait(), Timer::after(LAST_WORDS)).await;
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

impl Role for Console {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let plug = stage.users.look().plug;
        let session = async move |port: &mut Serial<'_>, guest: &Guest<'_>| self.serve(port, guest, plug).await;
        Placed::new(arena, || async move {
            let known = self.own.on_the_cable();
            usb::command_line(stage, known.name(), session).await;
        })
    }
}

impl Talk {
    fn stop(&mut self, stopped: Stopped) {
        match stopped {
            Stopped::ByBack => self.shell.stop(millis()),
            Stopped::ByLock => self.shell.set_locked(true),
        }
    }

    fn end_session(&mut self) {
        (self.rest, self.came, self.is_carrying) = (Rest::EMPTY, Rest::EMPTY, false);
        self.shell.session_ended();
    }

    /// Ends the command line, or says when to call this again: what was typed before its program left can still be done.
    async fn close(&mut self, acts: &mut dyn FnMut()) -> Option<u64> {
        let goes_on = self.shell.close(self.commands, millis(), acts).await;
        if goes_on.is_none() {
            self.own.let_go();
            self.asks = None;
        }
        goes_on
    }
}

async fn reaches(at: u64) {
    // A tick is no whole part of a millisecond.
    Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)).await;
}

fn millis() -> u64 {
    Instant::now().as_millis()
}
