// SPDX-License-Identifier: GPL-3.0-only

//! Between the [`Link`], which knows who may do what, and the [`Shell`], which has the screens and the work.
//!
//! Whoever has the shell makes a [`turn`](Programs::turn) after every key, every tick and everything that came on a link.
//! It does what the programs want, has the person asked, and answers. Nothing in it waits: what takes a while is a job, or
//! it is an old message that [`World::old`] takes, such as one about files.
//!
//! ```text
//! bytes -> Link -> turn -> Shell -> order -> whoever does the work
//!                    Link <- tell <- what the work says
//! ```

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_area_connection::{Coming, list, question};
use oxiflipper_area_settings as settings;
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_led::{Led, Step};
use oxiflipper_link::{
    Asked, Decision, End, Link, NotSaid, Order as Wanted, PICTURE, Program, Question, SessionId, Ticket, Token, Who,
    problem,
};
use oxiflipper_ports::Links;
use oxiflipper_protocol::{
    Knows, Operations, Written,
    gui::{InputKey, ScreenFrame, ScreenOrientation},
    oxi::{
        ActorWay, CardFormat, ConnectionForget, JobFound, LoginResult, Operation, ProblemCode, Reply, Request,
        ScreenImageResult, ScreenImageResultTurn, ScreenPressKey, StatusResult,
    },
    pb::{CommandStatus, HeardMainContent, SaidMainContent},
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App, Ending, Order, Programs as Marks, Reply as Said, Shell, Told, Yes};

mod known;

pub use known::Known;
pub use oxiflipper_area_settings::{Answers, Ringer};

/// How often the display hears that a program still acts, in milliseconds. It says so for longer than this.
const SAYS_AGAIN: u64 = 1_000;
/// The numbers of what goes on beside the job in front begin here. The link never gets this far.
const BESIDE: u32 = 1 << 31;

/// What only the device has.
pub trait World {
    /// What it is and how it is. What the link knows better is filled in there.
    fn status(&self) -> StatusResult<'_>;

    /// A new secret, out of the hardware's source of chance. There is none yet just after the start, and then the program
    /// waits a little longer.
    fn token(&mut self) -> Option<Token>;

    fn now(&self) -> Stamp;

    /// Everybody whom the person let in.
    fn links(&self) -> &dyn Links;

    /// An old message that is not for the screens. What it carries is gone afterwards, unless it is kept.
    fn old(&mut self, ticket: Ticket, asked: &HeardMainContent<'_>, has_more: bool) -> Taken;

    /// Nobody waits for this one of [`World::old`] any more.
    fn abandon(&mut self, ticket: Ticket);

    /// A program held this key, and is gone.
    fn release(&mut self, key: InputKey);

    /// Gives what is on the display, in the order of its memory, and how the device is held. It gives nothing while it is
    /// drawn.
    fn picture(&self, give: &mut dyn FnMut(&[u8; PICTURE], Turn));

    /// Forgets all that the person set and starts again, once whoever asked for it has all of its answers. They said yes.
    fn reset(&mut self);

    /// Everything that was said in this session was taken, and it is over.
    fn close(&mut self, session: SessionId);

    /// The one that rings the alarms of this device.
    fn ringer(&mut self) -> &mut Ringer;

    /// Whoever types commands at the cable, which is no session. Nobody knows who that is.
    fn typist(&self) -> Typist;

    /// What the person said about them.
    fn allow_typist(&mut self, is_allowed: bool);

    fn stop_typist(&mut self);

    /// Whether the device is locked for them, on every turn. They hear only what it is then.
    fn lock_typist(&mut self, is_locked: bool);
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Typist {
    /// They wait for this yes, until [`World::allow_typist`] was heard.
    pub asks: Option<Wants>,
    /// One of their commands does more than read.
    pub acts: bool,
}

/// What somebody who cannot say who they are wants to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wants {
    /// To act, until the cable is out.
    Act,
    /// This, once.
    Once(Operation),
}

/// What came of an old message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// It is answered from what the link keeps of it: see [`Link::keep`].
    Kept,
    /// It was read, and is answered later.
    Read,
    /// Nobody here knows it.
    Not,
}

/// What the programs asked for and is not over yet. All that they have is in the link.
pub struct Programs<A: App + 'static> {
    answers: Answers<A>,
    led: Led,
    asking: Option<Asking>,
    /// What a program may only do with a yes, until it is there.
    wish: Option<Wish>,
    /// A job that begins as soon as somebody asks what to do.
    next: Option<Order<A::Work>>,
    /// How the last work of a job ended that has another one to come: see [`Shell::is_unfinished`].
    over: Option<(u32, Ending)>,
    /// The question about the [`Typist`]. It has no number any more once it was answered.
    typed: Option<(Wants, Option<u32>)>,
    /// What the person hears next, when the display has room for it.
    news: Option<(News, Program)>,
    /// When the display was last told that a program acts.
    told_at: Option<u64>,
    /// The number that the screen had for the programs that follow it.
    revision: u32,
    beside: u32,
}

/// The question whether a program may act.
struct Asking {
    question: Question,
    /// Its number for the shell, once it is on its way there.
    shown: Option<u32>,
    /// The person said yes, and only the secret is missing.
    is_yes: bool,
}

struct Wish {
    shown: u32,
    of: Of,
}

enum Of {
    Job(u32, Kept),
    /// The old message that is a [`Request::DeviceReset`]. It is answered only when that does not happen.
    OldReset(Ticket),
}

/// The requests that need a yes, without the message that they came in.
#[derive(Clone)]
enum Kept {
    Format(CardFormat),
    Forget { thing: u32, name: Text<32>, all: bool },
    Reset,
    Wipe,
}

#[derive(Clone, Copy)]
enum News {
    LetIn,
    Allowed,
    NotPaired,
    NoRoom,
    Stopped,
}

enum Begun<W> {
    Now(Order<W>),
    Asks(Wish),
}

/// What is answered here, and what the person is asked about first. All the rest goes on to the area that knows it.
struct Ours;

impl Knows for Ours {
    const KNOWN: Operations = Operations::of(&[
        Operation::Status,
        Operation::ScreenLook,
        Operation::ScreenImage,
        Operation::ScreenChoose,
        Operation::ScreenPress,
        Operation::ScreenType,
        Operation::ConnectionList,
        Operation::ConnectionLeave,
        Operation::ConnectionForget,
        Operation::AlarmAnswer,
        Operation::LoginOpen,
        Operation::LoginRead,
        Operation::DeviceOff,
        Operation::DeviceReset,
        Operation::DeviceWipe,
        Operation::CardFormat,
    ]);
}

impl Kept {
    fn of(request: &Request<'_>) -> Option<Self> {
        Some(match *request {
            Request::CardFormat(asked) => Self::Format(asked),
            Request::ConnectionForget(ConnectionForget { thing, name, all }) => {
                Self::Forget { thing, name: Text::whole(name)?, all }
            }
            Request::DeviceReset => Self::Reset,
            Request::DeviceWipe => Self::Wipe,
            _ => return None,
        })
    }

    fn request(&self) -> Request<'_> {
        match self {
            Self::Format(asked) => Request::CardFormat(*asked),
            Self::Forget { thing, name, all } => {
                Request::ConnectionForget(ConnectionForget { thing: *thing, name: name.as_str(), all: *all })
            }
            Self::Reset => Request::DeviceReset,
            Self::Wipe => Request::DeviceWipe,
        }
    }
}

impl<A: App + 'static> Programs<A> {
    /// `answers` has the code for what is asked about the settings.
    pub const fn new(answers: Answers<A>) -> Self {
        Self {
            answers,
            led: Led::new(),
            asking: None,
            wish: None,
            next: None,
            over: None,
            typed: None,
            news: None,
            told_at: None,
            revision: 0,
            beside: 0,
        }
    }

    /// Does all that the programs want by now. `now` is as in [`Link::next`]. True when one of them can go on at once, and
    /// then it is to be called again after the others had their turn.
    pub fn turn<const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
        world: &mut impl World,
    ) -> bool {
        let lock = &shell.settings.lock;
        for way in [ActorWay::Usb, ActorWay::Bluetooth] {
            link.lets_work_locked(way, lock.lets(way));
        }
        world.lock_typist(shell.is_locked() && !lock.lets(ActorWay::Usb));
        link.set_locked(shell.is_locked());
        self.follow(now, link, shell, world);
        self.finish(now, link, shell);
        self.ask_about_typist(shell, world.typist().asks);
        self.ask(link, shell, world);
        let mut goes_on = false;
        for place in 0..N {
            goes_on |= self.answer(place, link, shell, world);
        }
        shell.give_keys(|key, r#type| link.key(key, r#type) != Err(NotSaid::Full));
        self.show(now, link, shell, world.typist().acts);
        goes_on
    }

    /// The person pressed Back. It stops whoever acts, with all that they have, and gives the program that this was. For the
    /// shell it is a key like any other, which knows by itself whether it is spent.
    pub fn back<const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
        world: &mut impl World,
    ) -> Option<Who> {
        let mut stopped = None;
        // An alarm, or the lock, can be over the display that a program has, and then Back is for that.
        if !shell.is_over_lent() {
            let acting = link.acting();
            if link.stop(now) {
                // It may have done something that no screen knows of, such as writing a file.
                shell.acts();
                stopped = acting;
            }
            if world.typist().acts {
                world.stop_typist();
                shell.acts();
                self.news = Some((News::Stopped, Program::end_of("")));
            }
        }
        shell.down(Key::Back, now as u32);
        if let Some(who) = stopped {
            self.news = Some((News::Stopped, who.program));
        }
        stopped
    }

    /// What to begin now in front, for whoever does the work. It is [`Shell::order`] with what the programs want, and the
    /// number is the one that the link has for the job. There is none while another one is not over, which
    /// [`Programs::tell`] has to hear.
    pub fn order<const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
    ) -> Option<Order<A::Work>> {
        self.finish(now, link, shell);
        self.next.take().or_else(|| self.led.order(now, link, shell))
    }

    /// A number for what goes on beside that. The programs do not see it.
    pub fn number_beside(&mut self) -> u32 {
        self.beside = self.beside.wrapping_add(1) & (BESIDE - 1);
        BESIDE | self.beside
    }

    /// What a job says, in front or beside. The shell hears it here too.
    pub fn tell<const N: usize>(
        &mut self,
        number: u32,
        told: Told<A::Found>,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
    ) {
        match told {
            Told::Found(_) => _ = shell.tell(number, told),
            Told::Progress { done, total } => {
                shell.tell(number, told);
                link.progress(number, done, total);
                self.led.told(number, None, now, link, shell);
            }
            Told::Over(ending) => {
                shell.tell(number, told);
                self.over.take_if(|(over, _)| *over == number);
                if shell.is_unfinished(number) {
                    self.over = Some((number, ending));
                } else {
                    self.end(number, ending, now, link, shell);
                }
            }
        }
    }

    /// The rest of a job may never come, as when the person left its screen.
    fn finish<const N: usize>(&mut self, now: u64, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
        if let Some((number, ending)) = self.over.take_if(|(number, _)| !shell.is_unfinished(*number)) {
            self.end(number, ending, now, link, shell);
        }
    }

    fn end<const N: usize>(
        &mut self,
        number: u32,
        ending: Ending,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
    ) {
        explain(number, link, shell);
        let end = match ending {
            Ending::Done => End::Done,
            Ending::Stopped => End::Stopped,
            Ending::Failed(code) => End::Failed(code),
        };
        let found = match shell.found_by(number) {
            Written { message: JobFound::Unknown, .. } => shell.found(),
            found => found,
        };
        link.end(number, end, found);
        self.led.told(number, Some(ending), now, link, shell);
    }

    /// There is a new picture on the display.
    pub fn drawn<const N: usize>(&mut self, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
        link.drawn();
        if link.is_followed() {
            let revision = shell.revision();
            if core::mem::replace(&mut self.revision, revision) != revision {
                link.screen_changed(revision);
            }
        }
    }

    fn follow<const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
        world: &mut impl World,
    ) {
        while let Some(order) = link.next(now) {
            match order {
                Wanted::Do { ticket, asked: Asked::Ours(_), .. } => link.keep(ticket, false),
                Wanted::Do { ticket, who, asked: Asked::Old(asked), has_more } => {
                    if let Some(step) = Step::of(&asked) {
                        self.led.hear(ticket, step, now, link, shell);
                        continue;
                    }
                    let status = match &asked {
                        HeardMainContent::GuiStartVirtualDisplayRequest(asked) => {
                            let is_lent = shell.lends(who.program.as_str(), who.way).is_ok();
                            let first = asked.first_frame.and_then(|frame| frame.data.try_into().ok());
                            if let Some(first) = first.filter(|_| is_lent) {
                                shell.draws(first);
                            }
                            if is_lent { CommandStatus::Ok } else { CommandStatus::ErrorBusy }
                        }
                        HeardMainContent::SystemFactoryResetRequest => {
                            match self.wish.is_none().then(|| ask_for(Operation::DeviceReset, who, shell)) {
                                Some(Ok(shown)) => {
                                    self.wish = Some(Wish { shown, of: Of::OldReset(ticket) });
                                    continue;
                                }
                                _ => CommandStatus::ErrorBusy,
                            }
                        }
                        asked => match world.old(ticket, asked, has_more) {
                            Taken::Kept => {
                                link.keep(ticket, has_more);
                                continue;
                            }
                            Taken::Read => continue,
                            Taken::Not => CommandStatus::ErrorNotImplemented,
                        },
                    };
                    // There is room for it, or the link had not given it out.
                    let _ = link.say(ticket, status, SaidMainContent::Empty, false);
                }
                Wanted::Start { job, .. } if self.wish.is_some() || self.next.is_some() => {
                    link.end(job, End::Failed(ProblemCode::Busy), Written::default());
                }
                Wanted::Start { job, who, asked } => match begin(job, who, &asked, shell, world.links()) {
                    Ok(Begun::Now(order)) => self.next = Some(order),
                    Ok(Begun::Asks(wish)) => self.wish = Some(wish),
                    Err(code) => {
                        explain(job, link, shell);
                        link.end(job, End::Failed(code), Written::default());
                    }
                },
                Wanted::Stop { job, .. } => self.stop(job, now, link, shell),
                Wanted::Abandon(ticket) => {
                    match self.wish.take_if(|wish| matches!(wish.of, Of::OldReset(of) if of == ticket)) {
                        Some(wish) => shell.withdraw(wish.shown),
                        None => world.abandon(ticket),
                    }
                }
                Wanted::Ask(question) => self.asking = Some(Asking { question, shown: None, is_yes: false }),
                Wanted::AskNoMore => {
                    if let Some(Asking { question, shown, is_yes }) = self.asking.take() {
                        if let Some(shown) = shown {
                            shell.withdraw(shown);
                        }
                        if is_yes {
                            self.news = Some((News::NotPaired, question.who.program));
                        }
                    }
                }
                Wanted::Release(key) => world.release(key),
                Wanted::LeaveApp => self.led.leave(link, shell),
                Wanted::Draw(frame) => {
                    if let Ok(picture) = frame.data.try_into() {
                        shell.draws(picture);
                    }
                }
                Wanted::EndDisplay => shell.lent_is_over(),
                Wanted::Close(session) => world.close(session),
            }
        }
    }

    fn stop<const N: usize>(&mut self, job: u32, now: u64, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
        if let Some(wish) = self.wish.take_if(|wish| matches!(wish.of, Of::Job(of, _) if of == job)) {
            shell.withdraw(wish.shown);
            link.end(job, End::Stopped, Written::default());
            return;
        }
        // One that goes out whole is not stopped by this, and says itself when it is over.
        shell.stop(job);
        if let Some((_, ending)) = self.over.as_mut().filter(|(over, _)| *over == job) {
            *ending = Ending::Stopped;
        }
        if self.next.take_if(|next| next.number == job && !shell.wants(job)).is_some() {
            self.tell(job, Told::Over(Ending::Stopped), now, link, shell);
        }
    }

    fn ask_about_typist(&mut self, shell: &mut Shell<A>, asks: Option<Wants>) {
        if let Some((wants, shown)) = self.typed
            && asks != Some(wants)
        {
            if let Some(shown) = shown {
                shell.withdraw(shown);
            }
            self.typed = None;
        }
        if let (None, Some(wants)) = (self.typed, asks) {
            let arrival = match wants {
                Wants::Act => Coming::Old.arrival(),
                Wants::Once(operation) => settings::question(operation, ""),
            };
            // When too many wait already, it comes after them.
            self.typed = arrival.and_then(|arrival| shell.come(arrival).ok()).map(|shown| (wants, Some(shown)));
        }
    }

    /// Asks the person, and tells what they said.
    fn ask<const N: usize>(&mut self, link: &mut Link<'_, N>, shell: &mut Shell<A>, world: &mut impl World) {
        if let Some(asking) = self.asking.as_mut().filter(|asking| asking.shown.is_none()) {
            let Question { number, who, code } = asking.question;
            let name = who.program.as_str();
            let is_known = || link.pairings().iter().flatten().any(|pairing| pairing.program == who.program);
            let coming = match code {
                Some(digits) => Coming::Pair { name, digits, is_known: is_known() },
                None => Coming::Old,
            };
            match coming.arrival() {
                // When too many wait already, it comes after them. The link knows when that is too late.
                Some(arrival) => asking.shown = shell.come(arrival).ok(),
                None => {
                    self.asking = None;
                    link.decide(number, Decision::No);
                }
            }
        }
        let shown = self.asking.as_ref().and_then(|asking| asking.shown);
        let wished = self.wish.as_ref().map(|wish| wish.shown);
        let typed = self.typed.and_then(|(_, shown)| shown);
        while let Some((number, said)) = shell.reply(|number| [shown, wished, typed].contains(&Some(number))) {
            if let Some((wants, shown)) = &mut self.typed
                && *shown == Some(number)
            {
                *shown = None;
                match said {
                    Said::Yes(_) => {
                        world.allow_typist(true);
                        if *wants == Wants::Act {
                            self.news = Some((News::Allowed, Program::end_of("")));
                        }
                    }
                    // Only a guest with a third answer has Right, and these questions have two.
                    Said::No | Said::Right => world.allow_typist(false),
                    // They hear by themselves that nobody answered.
                    Said::NotAnswered | Said::Locked | Said::NotDone(_) => {}
                }
                continue;
            }
            if wished != Some(number) {
                if let Some(asking) = &mut self.asking {
                    match said {
                        Said::Yes(_) => asking.is_yes = true,
                        Said::No | Said::Right => {
                            let question = asking.question.number;
                            self.asking = None;
                            link.decide(question, Decision::No);
                        }
                        // The link counts the time too, and takes the question away when the device locks.
                        Said::NotAnswered | Said::Locked | Said::NotDone(_) => {}
                    }
                }
                continue;
            }
            let Some(Wish { of, .. }) = self.wish.take() else { continue };
            let (job, request) = match (of, &said) {
                (Of::Job(job, request), _) => (job, request),
                (Of::OldReset(_), Said::Yes(_)) => {
                    world.reset();
                    continue;
                }
                (Of::OldReset(ticket), _) => {
                    // There is room for it, as nothing else of this program was heard since.
                    let _ = link.say(ticket, CommandStatus::Error, SaidMainContent::Empty, false);
                    continue;
                }
            };
            let result = match said {
                Said::Yes(yes) => carry_out(job, &request, yes, shell),
                Said::No | Said::Right => Err(ProblemCode::Refused),
                Said::NotAnswered => Err(ProblemCode::NotAnswered),
                Said::Locked => Err(ProblemCode::Locked),
                Said::NotDone(code) => Err(code),
            };
            match result {
                Ok(order) => self.next = Some(order),
                Err(code) => {
                    explain(job, link, shell);
                    link.end(job, End::Failed(code), Written::default());
                }
            }
        }
        self.let_in(link, world);
        let Some((news, program)) = &self.news else { return };
        let name = program.as_str();
        let coming = match news {
            News::LetIn => Coming::LetIn { name },
            News::Allowed => Coming::Allowed,
            News::NotPaired => Coming::NotPaired,
            News::NoRoom => Coming::NoRoom,
            News::Stopped => Coming::Stopped { name },
        };
        if coming.arrival().is_none_or(|arrival| shell.come(arrival).is_ok()) {
            self.news = None;
        }
    }

    /// What comes of a yes, once there is a secret for it.
    fn let_in<const N: usize>(&mut self, link: &mut Link<'_, N>, world: &mut impl World) {
        let Some(Asking { question, is_yes: true, .. }) = self.asking else { return };
        let program = question.who.program;
        if question.code.is_none() {
            // It cannot come back by itself, so it gets none.
            link.decide(question.number, Decision::Yes(Token::default()));
            self.news = Some((News::Allowed, program));
        } else {
            let Some(token) = world.token() else { return };
            link.decide(question.number, Decision::Yes(token));
            let is_in = link.pairings().iter().flatten().any(|pairing| pairing.token == token);
            self.news = Some((if is_in { News::LetIn } else { News::NoRoom }, program));
        }
        self.asking = None;
    }

    /// Answers what the program in this place asked for in our words. True when there was something.
    fn answer<const N: usize>(
        &mut self,
        place: usize,
        link: &mut Link<'_, N>,
        shell: &mut Shell<A>,
        world: &mut impl World,
    ) -> bool {
        let code = match link.kept(place) {
            Some((_, Asked::Ours(request), _)) if is_about_settings(&request) => self.answers.code(),
            _ => Some(Err(ProblemCode::Unsupported)),
        };
        // It is asked again once the code is there, and meanwhile the request stays.
        let Some(code) = code else { return false };
        let mut leaves = None;
        let was_there = link.answer(place, |who, request, give| {
            if request.operation() == Some(Operation::ConnectionLeave) {
                leaves = Some(who.program);
                give(Reply::ConnectionLeave.by::<Ours>());
            } else if let Err(code) = reply(request, shell, world, code, give) {
                give(Reply::Problem(problem(code).with(shell.take_detail().get())).by::<Ours>());
            }
        });
        if let Some(program) = leaves {
            link.forget(&program);
        }
        was_there
    }

    /// Shows who is there, and sends the picture to whoever mirrors it.
    fn show<const N: usize>(&mut self, now: u64, link: &mut Link<'_, N>, shell: &mut Shell<A>, is_typed: bool) {
        // The display says that a program acts for as long as Back stops one.
        if link.acting().is_none() && !is_typed {
            self.told_at = None;
        } else if self.told_at.is_none_or(|at| now >= at + SAYS_AGAIN) {
            self.told_at = Some(now);
            shell.acts();
        }
        let marks = Marks {
            by_cable: link.is_connected(ActorWay::Usb) || link.is_connected(ActorWay::Simulator),
            by_module: link.is_connected(ActorWay::Header),
            is_watching: link.is_watched(),
        };
        shell.is_linked = marks.by_cable || marks.by_module || link.is_connected(ActorWay::Bluetooth);
        if let Some(condition) = &mut shell.condition {
            condition.programs = marks;
        }
    }
}

/// Only the code that comes for these reads them and writes their answers.
fn is_about_settings(request: &Request<'_>) -> bool {
    request.operation().is_some_and(settings::is_for_counter)
}

/// What there is to say of a problem beside its code comes before the end of the job.
fn explain<A: App, const N: usize>(job: u32, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
    if let Some(detail) = shell.take_detail().get() {
        link.explain(job, detail);
    }
}

/// Sends what is on the display to whoever mirrors it and is ready for more. `colors` are those of the display with its
/// light on, first the one behind and then the one of the dots.
pub fn mirror<const N: usize>(link: &mut Link<'_, N>, world: &impl World, (behind, dots): (u32, u32)) {
    if !link.wants_picture() {
        return;
    }
    world.picture(&mut |picture, turn| {
        let orientation = match turn {
            Turn::Landscape => ScreenOrientation::Horizontal,
            Turn::LeftHanded => ScreenOrientation::HorizontalFlip,
            Turn::Portrait => ScreenOrientation::Vertical,
        };
        link.show_picture(ScreenFrame { data: picture, orientation, bg_color: behind, fg_color: dots });
    });
}

fn begin<A: App>(
    job: u32,
    who: Who,
    request: &Request<'_>,
    shell: &mut Shell<A>,
    links: &dyn Links,
) -> Result<Begun<A::Work>, ProblemCode> {
    let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
    if !operation.needs_yes() {
        return shell.ask(job, request, None).map(Begun::Now);
    }
    let name = who.program.as_str();
    let request = &request.read_for::<Ours>().map_err(|_| ProblemCode::Invalid)?;
    let shown = match request {
        Request::ConnectionForget(asked) => {
            shell.may_begin()?;
            shell.come(question(asked, name, links)?)?
        }
        _ => shell.come_for(operation, name, "")?,
    };
    let request = Kept::of(request).ok_or(ProblemCode::Unsupported)?;
    Ok(Begun::Asks(Wish { shown, of: Of::Job(job, request) }))
}

/// The same question for a message that is no [`Request`].
fn ask_for<A: App>(operation: Operation, who: Who, shell: &mut Shell<A>) -> Result<u32, ProblemCode> {
    shell.may_begin()?;
    shell.come(settings::question(operation, who.program.as_str()).ok_or(ProblemCode::Unsupported)?)
}

fn carry_out<A: App>(job: u32, request: &Kept, yes: Yes, shell: &mut Shell<A>) -> Result<Order<A::Work>, ProblemCode> {
    shell.ask(job, &request.request(), Some(yes))
}

fn reply<A: App>(
    request: &Request<'_>,
    shell: &mut Shell<A>,
    world: &mut impl World,
    about_settings: Result<settings::Answer<A>, ProblemCode>,
    give: &mut dyn FnMut(Written<Reply<'_>>),
) -> Result<(), ProblemCode> {
    if is_about_settings(request) {
        let now = world.now();
        return about_settings?(shell, request, now, give);
    }
    let request = &request.read_for::<Ours>().map_err(|_| ProblemCode::Invalid)?;
    match request {
        Request::Status => give(Reply::Status(world.status()).by::<Ours>()),
        Request::ScreenLook(asked) => {
            shell
                .look(usize::try_from(asked.first).unwrap_or(usize::MAX))
                .lend(|screen| give(Reply::ScreenLook(*screen).by::<Ours>()));
        }
        Request::ScreenImage => {
            let revision = shell.revision();
            let mut has_one = false;
            world.picture(&mut |picture, turn| {
                let turn = match turn {
                    Turn::Landscape => ScreenImageResultTurn::Landscape,
                    Turn::LeftHanded => ScreenImageResultTurn::LandscapeFlipped,
                    Turn::Portrait => ScreenImageResultTurn::Portrait,
                };
                has_one = true;
                give(Reply::ScreenImage(ScreenImageResult { revision, turn, picture }).by::<Ours>());
            });
            return if has_one { Ok(()) } else { Err(ProblemCode::Busy) };
        }
        // Whoever pressed something wants to know what came of it.
        Request::ScreenChoose(asked) => {
            shell.choose(asked.revision, asked.node)?;
            shell.look(0).lend(|screen| give(Reply::ScreenChoose(*screen).by::<Ours>()));
        }
        Request::ScreenPress(asked) => {
            let key = match asked.key {
                ScreenPressKey::Up => Key::Up,
                ScreenPressKey::Down => Key::Down,
                ScreenPressKey::Right => Key::Right,
                ScreenPressKey::Left => Key::Left,
                ScreenPressKey::Ok => Key::Ok,
                ScreenPressKey::Back => Key::Back,
            };
            shell.press_key(asked.revision, key, asked.is_held)?;
            shell.look(0).lend(|screen| give(Reply::ScreenPress(*screen).by::<Ours>()));
        }
        Request::ScreenType(asked) => {
            shell.type_text(asked.revision, asked.text, asked.is_instead)?;
            shell.look(0).lend(|screen| give(Reply::ScreenType(*screen).by::<Ours>()));
        }
        Request::ConnectionList(asked) => {
            list(world.links(), asked.first, |found| give(Reply::ConnectionList(*found).by::<Ours>()));
        }
        Request::AlarmAnswer(_) | Request::DeviceOff => {
            let now = world.now();
            let give = &mut |reply: Reply<'_>| give(reply.by::<Ours>());
            settings::answer_at_once((shell, world.ringer()), request, now, give)?;
        }
        Request::LoginOpen => {
            shell.open("login", None)?;
            if !shell.answer(request, give) {
                return Err(ProblemCode::Unsupported);
            }
        }
        // No screen for it is open, so nothing goes on there.
        Request::LoginRead if !shell.answer(request, give) => {
            give(Reply::LoginRead(LoginResult::default()).by::<Ours>())
        }
        Request::LoginRead => {}
        _ if shell.answer(request, give) => {}
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}
