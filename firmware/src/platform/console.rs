// SPDX-License-Identifier: GPL-3.0-only

//! The one who talks to a program on the cable: a command line for each that opens the port, and in it the messages that
//! every Flipper knows. The commands and the messages are carried out in `crates/device`, over what `ports/device.rs`
//! answers. Whoever draws the screens asks the person what a program may do, and shows that it acts.

use core::cell::Cell;

use embassy_futures::{
    join::join4,
    select::{Either, select, select3, select4},
    yield_now,
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex, pipe::Pipe, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_card::State;
use oxiflipper_console::{Effect, Greeting, Shell, Trust, Work};
use oxiflipper_device::{DeviceCommands, End, FileCommands, Messages};
use oxiflipper_link::{
    Area, Areas, Asked as What, Decision, End as JobEnd, Link, MOST_PAIRINGS, Manners, Order, Pairing, SessionId, Ticket, Who,
};
use oxiflipper_protocol::{
    gui::{ScreenFrame, ScreenOrientation},
    oxi::{ActorWay, JobFound, Problem, ProblemCode, Reply, Request, StatusResult},
    pb::{CommandStatus, SaidMainContent},
};
use oxiflipper_services::kept::Boot;

use crate::{
    calendar, display,
    ports::device::{Asked, Files, NAME, Own, VERSION},
    power,
    random::Random,
    restart::restart,
    usb::{self, Cable, Serial},
};

const PACKET: usize = 64;
/// What waits for the computer to take it, so that nothing that was begun is dropped with the wait for something else.
const WAITING: usize = 256;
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
}

/// Someone acts on the device, or did so a moment ago.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Acting {
    /// None for whoever types commands.
    pub who: Option<Who>,
    /// Back stops them. For an old program that never said what it is, Back is a key like the others.
    pub is_for_back: bool,
}

type Commands = (FileCommands<&'static Files>, DeviceCommands<Asked>);

/// Make it once, where it stays: it has all the buffers.
pub struct Console {
    own: &'static Own,
    files: &'static Files,
    random: &'static Random,
    talk: Mutex<CriticalSectionRawMutex, Talk>,
    /// Good until the cable is out.
    trust: Cell<Trust>,
    was_unplugged: Cell<bool>,
    question: Cell<Option<Question>>,
    answer: Cell<Option<bool>>,
    acting: Cell<Option<Acting>>,
    /// The person pressed Back.
    stopped: Signal<CriticalSectionRawMutex, ()>,
    /// Something changed for the session, and nothing came for it on the cable.
    news: Signal<CriticalSectionRawMutex, ()>,
    /// The question or who acts is another one.
    shown: Signal<CriticalSectionRawMutex, ()>,
    /// A session ended.
    left: Signal<CriticalSectionRawMutex, ()>,
}

struct Talk {
    shell: Shell<Commands>,
    commands: Commands,
    link: Link<1>,
    messages: Messages<1>,
    own: Asked,
    files: &'static Files,
    session: Option<SessionId>,
    question: Option<Question>,
    /// What was typed after the command that starts a session.
    rest: Rest,
    has_card: bool,
    /// There was a session since this was put in order.
    is_used: bool,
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
struct Left(&'static Console);

impl Drop for Left {
    fn drop(&mut self) {
        // At once, also when the card keeps who puts the rest in order.
        self.0.own.let_go();
        self.0.left.signal(());
    }
}

impl Console {
    /// `boot` is another number each time that the device starts, and `pairings` are the programs that were accepted before.
    pub fn new(
        own: &'static Own,
        files: &'static Files,
        random: &'static Random,
        pairings: [Option<Pairing>; MOST_PAIRINGS],
        boot: u32,
    ) -> Self {
        let talk = Talk {
            shell: Shell::new(),
            commands: (FileCommands::new(files), DeviceCommands::new(Asked(own))),
            link: Link::new(AREAS, pairings, boot),
            messages: Messages::new(),
            own: Asked(own),
            files,
            session: None,
            question: None,
            rest: Rest::EMPTY,
            has_card: false,
            is_used: false,
        };
        Self {
            own,
            files,
            random,
            talk: Mutex::new(talk),
            trust: Cell::new(Trust::Asks),
            was_unplugged: Cell::new(false),
            question: Cell::new(None),
            answer: Cell::new(None),
            acting: Cell::new(None),
            stopped: Signal::new(),
            news: Signal::new(),
            shown: Signal::new(),
            left: Signal::new(),
        }
    }

    /// What to ask the person now. It goes away when nobody waits for the answer any more.
    pub fn question(&self) -> Option<Question> {
        self.question.get()
    }

    /// What the person said to [`Console::question`].
    pub fn answer(&self, is_yes: bool) {
        if self.question.get().is_some() {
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

    /// Serves the cable for as long as the device is on. Nothing else may wait in the same place.
    pub async fn run(&'static self, cable: &Cable, name: Option<&str>) -> ! {
        let session = async |port: &mut Serial<'_>| self.serve(port).await;
        join4(
            usb::command_line(cable, name, session),
            self.put_in_order(),
            self.follow_the_cable(),
            self.follow_the_card(),
        )
        .await
        .0
    }

    async fn follow_the_cable(&self) {
        loop {
            power::cable(true).await;
            power::cable(false).await;
            // Somebody else can be at the other end next time.
            self.was_unplugged.set(true);
            self.news.signal(());
        }
    }

    async fn follow_the_card(&self) {
        let mut listener = defmt::unwrap!(self.files.keeper().listen());
        loop {
            listener.next().await;
            self.files.touch();
            self.news.signal(());
        }
    }

    /// Ends what a session left halfway, right after it.
    async fn put_in_order(&self) {
        loop {
            self.left.wait().await;
            let mut talk = self.talk.lock().await;
            if talk.is_used {
                talk.put_in_order().await;
            }
            self.show(&talk);
            drop(talk);
            self.end().await;
        }
    }

    async fn serve(&'static self, port: &mut Serial<'_>) {
        let mut chance = [0; 4];
        self.random.fill(&mut chance).await;
        self.files.take_chance(u32::from_le_bytes(chance));
        let mut guard = self.talk.lock().await;
        let talk = &mut *guard;
        if talk.is_used {
            talk.put_in_order().await;
        }
        talk.is_used = true;
        let _left = Left(self);
        if self.trust.get() == Trust::Silent {
            // They may have been away.
            self.trust.set(Trust::Asks);
        }
        self.stopped.reset();
        talk.shell.open(GREETING, self.trust.get(), millis());

        let waiting = Pipe::<CriticalSectionRawMutex, WAITING>::new();
        let is_sending = Cell::new(false);
        let Serial { reader, writer, .. } = port;
        let send = async {
            let mut packet = [0; PACKET];
            loop {
                let count = waiting.read(&mut packet).await;
                is_sending.set(true);
                if writer.write(&packet[..count]).await.is_err() {
                    return;
                }
                is_sending.set(false);
            }
        };
        let is_ending = match select(self.go(talk, reader, &waiting, &is_sending), send).await {
            Either::First(is_ending) => is_ending,
            Either::Second(()) => false,
        };
        if is_ending {
            select(writer.settle(), Timer::after(LAST_WORDS)).await;
        }
    }

    /// The session, until its program is gone, or true when the device is to turn off or to start again.
    async fn go(
        &self,
        talk: &mut Talk,
        reader: &mut usb::Reader<'_>,
        waiting: &Pipe<CriticalSectionRawMutex, WAITING>,
        is_sending: &Cell<bool>,
    ) -> bool {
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
            if let Ok(count) = waiting.try_write(said.left()) {
                said.at += count;
                has_moved |= count > 0;
            }
            if self.own.is_ending() && !round.goes_on && said.is_empty() {
                let is_sent = async {
                    while !waiting.is_empty() || is_sending.get() {
                        Timer::after_millis(1).await;
                    }
                };
                select(is_sent, Timer::after(LAST_WORDS)).await;
                return true;
            }
            if has_moved || round.goes_on && said.is_empty() {
                continue;
            }

            let has_room = async {
                match said.is_empty() {
                    true => core::future::pending().await,
                    false => waiting.write(said.left()).await,
                }
            };
            let more = async {
                match came.is_empty() {
                    true => reader.read(&mut came.bytes).await,
                    false => core::future::pending().await,
                }
            };
            let time = async {
                match round.wakes_at {
                    // A tick is no whole part of a millisecond.
                    Some(at) => Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)).await,
                    None => core::future::pending().await,
                }
            };
            let drawn = async {
                match talk.session {
                    Some(_) => display::drawn().await,
                    None => core::future::pending().await,
                }
            };
            // Back has nothing to drop now, and is looked at in the next round.
            match select4(has_room, more, select3(time, self.news.wait(), self.stopped.wait()), drawn).await {
                embassy_futures::select::Either4::First(count) => said.at += count,
                embassy_futures::select::Either4::Second(Ok(count)) => (came.at, came.end) = (0, count),
                embassy_futures::select::Either4::Second(Err(_)) => return false,
                embassy_futures::select::Either4::Third(embassy_futures::select::Either3::Third(())) => talk.stop(),
                embassy_futures::select::Either4::Third(_) => {}
                embassy_futures::select::Either4::Fourth(()) => talk.link.drawn(),
            }
        }
    }

    /// Takes the answer to the question, and what happened to the cable.
    async fn hear_the_person(&self, talk: &mut Talk) {
        if self.was_unplugged.take() {
            self.trust.set(Trust::Asks);
            talk.shell.decide(Trust::Asks);
            talk.link.ask_again(ActorWay::Usb);
        }
        let Some(is_yes) = self.answer.take() else { return };
        match talk.question.take() {
            Some(Question::Command(_)) => talk.shell.decide(if is_yes { Trust::Yes } else { Trust::No }),
            Some(Question::Program(question)) => {
                let mut token = [0; 16];
                self.random.fill(&mut token).await;
                talk.link.decide(question.number, if is_yes { Decision::Yes(token) } else { Decision::No });
            }
            None => {}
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
    }

    /// Turns off or starts again, when a program asked for that.
    async fn end(&self) {
        let Some(end) = self.own.take_end() else { return };
        // A card that is not there, or that cannot be written, keeps nobody from turning the device off.
        _ = self.files.keeper().release().await;
        match end {
            End::Restart => restart(Boot::Firmware),
            End::Dfu => restart(Boot::Bootloader),
            End::Off | End::Update | End::FactoryReset => power::turn_off(),
        }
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
        let mut round = Round { goes_on: true, wakes_at: None };
        match self.shell.work(&mut self.commands, millis()).await {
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
        if core::mem::replace(&mut self.has_card, has_card) != has_card {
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
            let Self { link, messages, own, files, question, .. } = self;
            let mut unknown = None;
            let mut asked_status = None;
            let mut closed = None;
            let mut nobody_does = None;
            match link.next(millis()) {
                None => return has_ended,
                Some(Order::Do { ticket, asked: What::Old(asked), has_more, .. }) => {
                    if !messages.hear(ticket, &asked, has_more, own, files).await {
                        unknown = Some(ticket);
                    }
                }
                Some(Order::Do { ticket, asked: What::Ours(asked), .. }) => {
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
                self.session = None;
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
        self.session = None;
        self.rest = Rest::EMPTY;
        self.shell.session_ended();
        // A line that was typed before its program left can still turn the device off.
        self.shell.close(&mut self.commands, millis()).await;
        self.own.0.let_go();
        self.question = None;
        self.is_used = false;
    }
}

fn millis() -> u64 {
    Instant::now().as_millis()
}
