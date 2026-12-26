// SPDX-License-Identifier: GPL-3.0-only

//! What the device usually is on the cable, and who talks to a program there: a command line for each that opens the port, and in it the messages that
//! every Flipper knows. The commands and the messages are carried out in `crates/device`, over what `ports/device.rs`
//! answers. The owner of the cable plays it, as any [`Role`]. Whoever draws the screens asks the person what a program may do, and shows that it acts.

use core::{
    cell::Cell,
    future::pending,
    mem::{self, MaybeUninit},
};

use embassy_futures::{
    join::join,
    select::{Either, Either3, Either4, select, select3, select4},
    yield_now,
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, pipe::Pipe, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_card::State;
use oxiflipper_console::{Effect, Greeting, Shell, Trust, Work};
use oxiflipper_device::{
    AboutCommands, DeviceCommands, End, FileCommands, Messages, bluetooth::BluetoothCommands, secrets::SecretCommands,
    updates::UpdateCommands,
};
use oxiflipper_link::{
    Area, Areas, Asked as What, Decision, End as JobEnd, Link, MOST_PAIRINGS, Manners, Order, Pairing, Program, Room,
    SessionId, Ticket, Who,
};
use oxiflipper_ports::Permit;
use oxiflipper_protocol::{
    gui::{ScreenFrame, ScreenOrientation},
    oxi::{ActorWay, JobFound, Problem, ProblemCode, Reply, Request, StatusResult},
    pb::{CommandStatus, SaidMainContent},
};
use oxiflipper_usb::Plug;
use oxiflipper_whole::{End as Ending, Next};

use super::{
    cable::{Guest, Role, Stage},
    ending,
};
use crate::{
    arena::Arena,
    calendar, display,
    placed::Placed,
    ports::{
        device::{Asked, Files, NAME, Own, VERSION},
        tester::Tester,
        updating::Updating,
        vault::Vault,
    },
    power,
    random::Random,
    usb::{self, Serial},
};

const PACKET: usize = 64;
/// How long the last answer may take before the device turns off or starts again.
const LAST_WORDS: Duration = Duration::from_millis(100);
const GREETING: Greeting = Greeting { drawing: "", firmware: concat!("Oxiflipper ", env!("CARGO_PKG_VERSION")) };

/// All that is answered here. What is not in it, a program is told that it is not there.
const AREAS: Areas = Areas::NONE
    .with(Area::Device)
    .with(Area::Clock)
    .with(Area::Power)
    .with(Area::Alert)
    .with(Area::Storage)
    .with(Area::Keys)
    .with(Area::Mirror);

/// What the person is asked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// Whether whoever is at the other end of the cable may do this, and all that comes after it.
    Command(Effect),
    /// Whether this program may do what a person does.
    Program(oxiflipper_link::Question),
    /// Whether the package of [`Updating::look`] is installed, whoever was trusted before. [`Console::install`] is the yes.
    Install,
}

/// Someone acts on the device, or did so a moment ago.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Acting {
    /// None for whoever types commands.
    pub who: Option<Who>,
    /// Back stops them. For an old program that never said what it is, Back is a key like the others.
    pub is_for_back: bool,
}

/// All that a person can type. Two that are joined are one again.
type Commands = (
    (FileCommands<&'static Files>, DeviceCommands<Asked>),
    (
        AboutCommands<Asked, &'static Files>,
        (BluetoothCommands<Tester>, (SecretCommands<Vault>, UpdateCommands<&'static Updating>)),
    ),
);

/// What the commands ask, each with the owner of what it needs.
pub struct Doors {
    pub own: &'static Own,
    pub files: &'static Files,
    pub tester: Tester,
    pub vault: Vault,
    pub updating: &'static Updating,
}

/// All the buffers of a [`Console`], which are too large for a stack. A new one has nothing in it.
pub struct Memory {
    shell: MaybeUninit<Shell<Commands>>,
    commands: MaybeUninit<Commands>,
    link: Room<1>,
    messages: MaybeUninit<Messages<1>>,
    /// What came from the computer, and what it did not take yet.
    came: Pipe<CriticalSectionRawMutex, 64>,
    said: Pipe<CriticalSectionRawMutex, 256>,
}

impl Memory {
    pub const fn new() -> Self {
        Self {
            shell: MaybeUninit::uninit(),
            commands: MaybeUninit::uninit(),
            link: Room::new(),
            messages: MaybeUninit::uninit(),
            came: Pipe::new(),
            said: Pipe::new(),
        }
    }
}

pub struct Console {
    own: &'static Own,
    files: &'static Files,
    updating: &'static Updating,
    random: &'static Random,
    /// Until [`Console::run`] has it.
    talk: Cell<Option<Talk>>,
    came: &'static Pipe<CriticalSectionRawMutex, 64>,
    said: &'static Pipe<CriticalSectionRawMutex, 256>,
    /// All that the session before left is in order, and another can begin.
    ready: Signal<CriticalSectionRawMutex, ()>,
    is_open: Cell<bool>,
    /// A program opened the port, or left.
    turned: Signal<CriticalSectionRawMutex, ()>,
    /// Nothing more comes after what is on its way, and then the computer has it.
    last: Signal<CriticalSectionRawMutex, ()>,
    sent: Signal<CriticalSectionRawMutex, ()>,
    /// Good until the cable is out.
    trust: Cell<Trust>,
    /// Which time that the cable went in this is, for the session that is open or was the last one.
    plug: Cell<Option<Plug>>,
    was_unplugged: Cell<bool>,
    /// What the program of the session calls itself.
    name: Cell<Program>,
    named: Signal<CriticalSectionRawMutex, ()>,
    question: Cell<Option<Question>>,
    answer: Cell<Option<bool>>,
    acting: Cell<Option<Acting>>,
    /// The person pressed Back.
    stopped: Signal<CriticalSectionRawMutex, ()>,
    /// Something changed for the session, and nothing came for it on the cable.
    news: Signal<CriticalSectionRawMutex, ()>,
    /// The question or who acts is another one.
    shown: Signal<CriticalSectionRawMutex, ()>,
}

struct Talk {
    shell: &'static mut Shell<Commands>,
    commands: &'static mut Commands,
    link: Link<'static, 1>,
    messages: &'static mut Messages<1>,
    own: Asked,
    files: &'static Files,
    updating: &'static Updating,
    session: Option<SessionId>,
    name: Program,
    question: Option<Question>,
    /// What was typed after the command that starts a session.
    rest: Rest,
    has_card: bool,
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

/// How one round of a session went.
struct Round {
    /// There is more to do at once.
    goes_on: bool,
    wakes_at: Option<u64>,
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
    /// `boot` is another number each time that the device starts, and `pairings` are the programs that were accepted before.
    pub fn new(
        memory: &'static mut Memory,
        doors: Doors,
        random: &'static Random,
        pairings: [Option<Pairing>; MOST_PAIRINGS],
        boot: u32,
    ) -> Self {
        let Doors { own, files, tester, vault, updating } = doors;
        let commands = (
            (FileCommands::new(files), DeviceCommands::new(Asked(own))),
            (
                AboutCommands::new(Asked(own), files),
                (BluetoothCommands::new(tester), (SecretCommands::new(vault), UpdateCommands::new(updating))),
            ),
        );
        let talk = Talk {
            shell: memory.shell.write(Shell::new()),
            commands: memory.commands.write(commands),
            link: Link::new(&mut memory.link, AREAS, pairings, boot),
            messages: memory.messages.write(Messages::new()),
            own: Asked(own),
            files,
            updating,
            session: None,
            name: Program::EMPTY,
            question: None,
            rest: Rest::EMPTY,
            has_card: false,
        };
        Self {
            own,
            files,
            updating,
            random,
            talk: Cell::new(Some(talk)),
            came: &memory.came,
            said: &memory.said,
            ready: Signal::new(),
            is_open: Cell::new(false),
            turned: Signal::new(),
            last: Signal::new(),
            sent: Signal::new(),
            trust: Cell::new(Trust::Asks),
            plug: Cell::new(None),
            was_unplugged: Cell::new(false),
            name: Cell::new(Program::EMPTY),
            named: Signal::new(),
            question: Cell::new(None),
            answer: Cell::new(None),
            acting: Cell::new(None),
            stopped: Signal::new(),
            news: Signal::new(),
            shown: Signal::new(),
        }
    }

    /// What to ask the person now. It goes away when nobody waits for the answer any more.
    pub fn question(&self) -> Option<Question> {
        self.question.get()
    }

    /// They read what speaks against the package of [`Question::Install`], and want it.
    pub fn install(&self, yes: &dyn Permit) {
        self.updating.agree(yes);
    }

    /// What the person said to [`Console::question`]. For a package only the no counts here.
    pub fn answer(&self, is_yes: bool) {
        if self.question.get() == Some(Question::Install) {
            if !is_yes {
                self.updating.refuse();
            }
        } else if self.question.get().is_some() {
            self.answer.set(Some(is_yes));
            self.news.signal(());
        }
    }

    pub fn acting(&self) -> Option<Acting> {
        self.acting.get()
    }

    /// The person pressed Back while [`Console::acting`] said that it is for this.
    pub fn stop(&self) {
        self.stopped.signal(());
    }

    /// Waits until there is another question, or none, or somebody else acts.
    pub async fn changed(&self) {
        self.shown.wait().await;
    }

    /// Answers whoever is on the cable, for as long as the device is on. Only once.
    pub async fn run(&'static self) {
        join(self.talk(defmt::unwrap!(self.talk.take())), self.follow_the_card()).await;
    }

    async fn follow_the_card(&self) {
        let mut listener = defmt::unwrap!(self.files.keeper().listen());
        loop {
            listener.next().await;
            self.files.touch();
            self.news.signal(());
        }
    }

    /// A session only carries the bytes, so that what it began is ended well wherever it is dropped.
    async fn serve(&self, port: &mut Serial<'_>, guest: &Guest<'_>, plug: Option<Plug>) {
        self.ready.wait().await;
        if self.plug.replace(plug) != plug {
            // Somebody else can be at the other end now.
            self.was_unplugged.set(true);
        }
        self.named.reset();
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
        let name = async {
            loop {
                self.named.wait().await;
                guest.is_called(self.name.get().as_str());
            }
        };
        select3(hear, say, name).await;
    }

    /// The other end of [`Console::serve`]: one session after the other.
    async fn talk(&self, mut talk: Talk) {
        loop {
            self.came.clear();
            self.said.clear();
            self.last.reset();
            self.ready.signal(());
            self.turned.wait().await;
            self.ready.reset();

            let mut chance = [0; 4];
            match self.random.fill(&mut chance).await {
                Ok(()) => self.files.take_chance(u32::from_le_bytes(chance)),
                // A card that is formatted has the time for its number then.
                Err(fault) => defmt::warn!("no chance for the number of a card: {}", fault),
            }
            if self.was_unplugged.take() {
                self.trust.set(Trust::Asks);
                talk.link.ask_again(ActorWay::Usb);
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
            select(left, self.go(&mut talk)).await;
            if talk.session.is_none() {
                // A script types its last command and leaves.
                let mut packet = [0; PACKET];
                while let Ok(count) = self.came.try_read(&mut packet) {
                    talk.shell.feed(&packet[..count]);
                }
            }
            talk.put_in_order().await;
            self.show(&talk);
            self.end().await;
        }
    }

    /// The session, until the device is to turn off or to start again.
    async fn go(&self, talk: &mut Talk) {
        let mut came = Rest::<PACKET>::EMPTY;
        let mut said = Rest::<PACKET>::EMPTY;
        loop {
            // A session with much to do leaves room for the others.
            yield_now().await;
            self.hear_the_person(talk).await;
            let mut has_moved = talk.feed(&mut came);
            self.show(talk);
            let round = match select(talk.work(), self.stopped.wait()).await {
                Either::First(round) => round,
                Either::Second(()) => {
                    talk.stop();
                    continue;
                }
            };
            self.trust.set(talk.shell.trust());
            self.show(talk);
            if said.is_empty() {
                said.fill(|room| talk.take(room));
            }
            if let Ok(count) = self.said.try_write(said.left()) {
                said.at += count;
                has_moved |= count > 0;
            }
            if self.own.is_ending() && !round.goes_on && said.is_empty() {
                self.sent.reset();
                self.last.signal(());
                select(self.sent.wait(), Timer::after(LAST_WORDS)).await;
                return;
            }
            if has_moved || round.goes_on && said.is_empty() {
                continue;
            }

            let has_room = async {
                match said.is_empty() {
                    true => pending().await,
                    false => self.said.write(said.left()).await,
                }
            };
            let more = async {
                match came.is_empty() {
                    true => self.came.read(&mut came.bytes).await,
                    false => pending().await,
                }
            };
            let time = async {
                match round.wakes_at {
                    // A tick is no whole part of a millisecond.
                    Some(at) => Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)).await,
                    None => pending().await,
                }
            };
            let drawn = async {
                match talk.session {
                    Some(_) => display::drawn().await,
                    None => pending().await,
                }
            };
            // Back has nothing to drop now, and is looked at in the next round.
            match select4(has_room, more, select3(time, self.news.wait(), self.stopped.wait()), drawn).await {
                Either4::First(count) => said.at += count,
                Either4::Second(count) => (came.at, came.end) = (0, count),
                Either4::Third(Either3::Third(())) => talk.stop(),
                Either4::Third(_) => {}
                Either4::Fourth(()) => talk.link.drawn(),
            }
        }
    }

    /// Takes the answer to the question.
    async fn hear_the_person(&self, talk: &mut Talk) {
        let Some(is_yes) = self.answer.take() else { return };
        match talk.question.take() {
            Some(Question::Command(_)) => talk.shell.decide(if is_yes { Trust::Yes } else { Trust::No }),
            Some(Question::Program(question)) => {
                let decision = if is_yes { self.accept().await } else { Decision::No };
                talk.link.decide(question.number, decision);
            }
            Some(Question::Install) | None => {}
        }
    }

    async fn accept(&self) -> Decision {
        let mut token = [0; 16];
        match self.random.fill(&mut token).await {
            Ok(()) => Decision::Yes(token),
            Err(fault) => {
                // A secret that can be guessed proves nothing.
                defmt::warn!("no program is accepted without random numbers: {}", fault);
                Decision::No
            }
        }
    }

    fn show(&self, talk: &Talk) {
        let acting = talk.acting();
        if (talk.question, acting) != (self.question.get(), self.acting.get()) {
            self.question.set(talk.question);
            self.acting.set(acting);
            self.shown.signal(());
        }
        if talk.question.is_none() {
            self.answer.set(None);
        }
        if self.name.get() != talk.name {
            self.name.set(talk.name);
            self.named.signal(());
        }
    }

    /// Turns off or starts again, when a program asked for that.
    async fn end(&self) {
        let Some(end) = self.own.take_end() else { return };
        ending::ask(Ending::then(match end {
            End::Off => Next::Off,
            End::Dfu => Next::Bootloader,
            // The last two are refused when they are asked for.
            End::Restart | End::Update | End::FactoryReset => Next::Again,
        }));
    }
}

impl Role for Console {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let plug = stage.users.look().plug;
        let session = async move |port: &mut Serial<'_>, guest: &Guest<'_>| self.serve(port, guest, plug).await;
        Placed::new(arena, || usb::command_line(stage, self.own.name(), session))
    }
}

impl Talk {
    /// Gives what came to the shell or to the session. Says whether that did something.
    fn feed(&mut self, came: &mut Rest<PACKET>) -> bool {
        let Some(id) = self.session else {
            let count = self.shell.feed(came.left());
            came.at += count;
            return count > 0;
        };
        let mut count = self.link.feed(id, self.rest.left());
        self.rest.at += count;
        if self.rest.is_empty() {
            let more = self.link.feed(id, came.left());
            came.at += more;
            count += more;
        }
        count > 0
    }

    fn take(&mut self, room: &mut [u8]) -> usize {
        match self.session {
            Some(id) => self.link.take(id, room),
            None => self.shell.take(room),
        }
    }

    /// It can be dropped where it waits, as what it waits for can.
    async fn work(&mut self) -> Round {
        if self.session.is_some() {
            return self.talk().await;
        }
        // The command looks for how it ended again and again, so this is seen soon.
        match self.question {
            None if self.updating.asks() => self.question = Some(Question::Install),
            Some(Question::Install) if !self.updating.asks() => self.question = None,
            _ => {}
        }
        let mut round = Round { goes_on: true, wakes_at: None };
        match self.shell.work(self.commands, millis()).await {
            Work::Again => {}
            Work::Wait(at) => round = Round { goes_on: false, wakes_at: at },
            Work::Ask(effect) => self.question = Some(Question::Command(effect)),
            Work::AskNoMore => self.question = None,
            Work::OpenSession => match self.link.open(ActorWay::Usb, Manners { asks: true, works_locked: false }) {
                Some(id) => {
                    self.session = Some(id);
                    self.rest.fill(|room| self.shell.left(room));
                }
                None => self.shell.refuse_session("the Flipper is locked"),
            },
        }
        round
    }

    async fn talk(&mut self) -> Round {
        let has_card = matches!(self.files.keeper().state(), State::Ready { .. });
        if mem::replace(&mut self.has_card, has_card) != has_card {
            self.link.card_changed(has_card);
        }
        let has_ended = self.follow_orders().await;
        let goes_on = self.messages.work(&mut self.link, &mut self.own, &mut self.files).await;
        if has_ended {
            self.shell.session_ended();
            self.own.0.let_go();
        } else if self.link.wants_picture() {
            let is_left_handed = calendar::system().is_left_handed();
            let orientation =
                if is_left_handed { ScreenOrientation::HorizontalFlip } else { ScreenOrientation::Horizontal };
            let picture = display::picture().await;
            self.link.show_picture(ScreenFrame { data: &*picture, orientation, bg_color: 0, fg_color: 0 });
        }
        Round { goes_on: goes_on || has_ended, wakes_at: self.link.wakes_at() }
    }

    /// Does what the link wants. True when the session is over.
    async fn follow_orders(&mut self) -> bool {
        let mut has_ended = false;
        loop {
            let Self { link, messages, own, files, question, name, .. } = self;
            let mut unknown = None;
            let mut asked_status = None;
            let mut closed = None;
            let mut nobody_does = None;
            match link.next(millis()) {
                None => return has_ended,
                Some(Order::Do { ticket, who, asked: What::Old(asked), has_more }) => {
                    *name = who.program;
                    if !messages.hear(ticket, &asked, has_more, own, files).await {
                        unknown = Some(ticket);
                    }
                }
                Some(Order::Do { ticket, who, asked: What::Ours(asked), .. }) => {
                    *name = who.program;
                    asked_status = Some((ticket, asked == Request::Status));
                }
                Some(Order::Abandon(ticket)) => messages.abandon(ticket),
                Some(Order::Ask(new)) => *question = Some(Question::Program(new)),
                Some(Order::AskNoMore) => *question = None,
                Some(Order::Release(key)) => own.0.release(key),
                Some(Order::Close(id)) => closed = Some(id),
                // None of the areas here has jobs, apps or a display of its own.
                Some(Order::Start { job, .. }) => nobody_does = Some(job),
                Some(Order::Stop { .. } | Order::LeaveApp | Order::Draw(_) | Order::EndDisplay) => {}
            }
            // There is room for the answer, or the link had not given it out. A program that is gone needs none.
            if let Some(ticket) = unknown {
                _ = link.say(ticket, CommandStatus::ErrorNotImplemented, SaidMainContent::Empty, false);
            }
            if let Some((ticket, is_status)) = asked_status {
                self.answer(ticket, is_status);
            }
            if let Some(job) = nobody_does {
                self.link.end(job, JobEnd::Failed(ProblemCode::Unsupported), JobFound::default());
            }
            if let Some(id) = closed {
                self.link.close(id);
                (self.session, self.name) = (None, Program::EMPTY);
                has_ended = true;
            }
        }
    }

    fn answer(&mut self, ticket: Ticket, is_status: bool) {
        let battery = power::known().battery;
        let reply = if is_status {
            Reply::Status(StatusResult {
                firmware: NAME,
                version: VERSION,
                battery_percent: battery.map_or(0, |(now, _)| now.level.into()),
                is_charging: battery.is_some_and(|(_, does)| does == oxiflipper_services::battery::Use::Charging),
                has_card: self.has_card,
                ..StatusResult::default()
            })
        } else {
            Reply::Problem(Problem { code: ProblemCode::Unsupported, ..Problem::default() })
        };
        _ = self.link.reply(ticket, reply);
    }

    fn acting(&self) -> Option<Acting> {
        if self.session.is_some() {
            let who = self.link.acting()?;
            return Some(Acting { who: Some(who), is_for_back: !who.program.is_empty() });
        }
        let acts = self.shell.acts().is_some_and(|effect| effect > Effect::Reads);
        acts.then_some(Acting { who: None, is_for_back: true })
    }

    fn stop(&mut self) {
        if self.session.is_some() {
            self.link.stop(millis());
        } else {
            self.shell.stop(millis());
        }
    }

    /// Call it again when it was dropped where it waits.
    async fn put_in_order(&mut self) {
        if let Some(id) = self.session {
            self.link.close(id);
        }
        self.follow_orders().await;
        while self.messages.work(&mut self.link, &mut self.own, &mut self.files).await {}
        (self.session, self.name) = (None, Program::EMPTY);
        self.rest = Rest::EMPTY;
        self.shell.session_ended();
        // A line that was typed before its program left can still turn the device off.
        self.shell.close(self.commands, millis()).await;
        self.own.0.let_go();
        self.question = None;
    }
}

fn millis() -> u64 {
    Instant::now().as_millis()
}
