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
    Answer, Decision, End, Heard, INSIDE, Link, NotSaid, PICTURE, Program, Question, SessionId, Ticket, Todo, Token,
    Who, problem, say,
};
use oxiflipper_ports::Links;
use oxiflipper_protocol::{
    Knows, Operations, Written,
    gui::{InputKey, ScreenFrame, ScreenOrientation},
    oxi::{
        ActorWay, AlarmAnswer, AlarmAnswerAnswer, AlarmDelete, AlarmSave, CardFormat, ConnectionForget, JobFound,
        LoginResult, Operation, ProblemCode, Request, ScreenImageResult, ScreenImageResultTurn, SettingsGet,
        SettingsList, SettingsSet, StatusResult,
    },
    pb::CommandStatus,
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App, Ending, Order, Programs as Marks, Reply as Said, Shell, Told};

mod known;

pub use known::Known;
pub use oxiflipper_area_settings::Ringer;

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
    fn old(&mut self, ticket: Ticket, asked: &Heard<'_>, has_more: bool) -> Taken;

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
    /// It is answered from what the link keeps of it: see [`Link::kept`].
    Kept,
    /// It was read, and is answered later.
    Read,
    /// Nobody here knows it.
    Not,
}

/// What the programs asked for and is not over yet. All that they have is in the link.
pub struct Programs<A: App> {
    led: Led,
    asking: Asking,
    /// The question whether a program may act, and its number for the shell once it is on its way there, or 0.
    question: Question,
    shown: u32,
    /// What a program may only do with a yes, until it is there.
    wish: Option<Wish>,
    /// A job that begins as soon as somebody asks what to do.
    next: Option<Order<A::Work>>,
    /// How the last work of a job ended that has another one to come: see [`Shell::is_unfinished`].
    over: Option<(u32, Ending)>,
    /// The question about the [`Typist`]. Its number is 0 once it was answered.
    typed: Option<(Wants, u32)>,
    /// What the person hears next, when the display has room for it.
    news: News,
    /// Whom that is about.
    about: Program,
    /// When the display hears next that a program acts, or 0 while none does.
    says_at: u64,
    /// The number that the screen had for the programs that follow it.
    revision: u32,
    beside: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asking {
    Nobody,
    Person,
    /// They said yes, and only the secret is missing.
    Chance,
}

/// What was asked for, as its message may not stay for so long.
struct Wish {
    shown: u32,
    /// There is none for the old message that is a [`Request::DeviceReset`]. That is answered only when it does not happen.
    job: Option<u32>,
    ticket: Ticket,
    operation: Operation,
    /// The thing to forget, or the serial number of the card.
    thing: u32,
    name: Text<32>,
    is_all: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum News {
    Nothing,
    LetIn,
    Allowed,
    NotPaired,
    NoRoom,
    Stopped,
}

/// What is read by its type, as the areas take it. All the rest is read from its numbers, or goes on to the area that knows
/// it.
struct Ours;

impl Knows for Ours {
    const KNOWN: Operations = Operations::of(&[
        Operation::SettingsList,
        Operation::SettingsGet,
        Operation::SettingsSet,
        Operation::AlarmList,
        Operation::AlarmSave,
        Operation::AlarmDelete,
        Operation::AlarmAnswer,
        Operation::DeviceOff,
    ]);
}

impl Wish {
    fn request(&self) -> Request<'_> {
        match self.operation {
            Operation::CardFormat => Request::CardFormat(CardFormat { serial: self.thing }),
            Operation::ConnectionForget => {
                let (name, all) = (self.name.as_str(), self.is_all);
                Request::ConnectionForget(ConnectionForget { thing: self.thing, name, all })
            }
            Operation::DeviceReset => Request::DeviceReset,
            Operation::DeviceWipe => Request::DeviceWipe,
            _ => Request::Unknown,
        }
    }
}

impl<A: App> Default for Programs<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: App> Programs<A> {
    pub const fn new() -> Self {
        Self {
            led: Led::new(),
            asking: Asking::Nobody,
            question: Question { number: 0, who: Who::NOBODY, code: None },
            shown: 0,
            wish: None,
            next: None,
            over: None,
            typed: None,
            news: News::Nothing,
            about: Program::EMPTY,
            says_at: 0,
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
            let Some((heard, mut answer)) = link.asks(place) else { continue };
            if let Err(code) = reply(&heard, &mut answer, shell, world) {
                answer.problem(&problem(code).with(shell.take_detail().get()));
            }
            answer.end();
            link.answered(place);
            goes_on = true;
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
        let acting = link.acting().copied();
        // An alarm, or the lock, can be over the display that a program has, and then Back is for that.
        if !shell.is_over_lent() {
            if link.stop(now) {
                // It may have done something that no screen knows of, such as writing a file.
                shell.acts();
                stopped = acting;
            }
            if world.typist().acts {
                world.stop_typist();
                shell.acts();
                (self.news, self.about) = (News::Stopped, Program::EMPTY);
            }
        }
        shell.down(Key::Back, now as u32);
        if let Some(who) = stopped {
            (self.news, self.about) = (News::Stopped, who.program);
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
        link.end(number, end, &found);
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
        loop {
            let todo = link.next(now);
            let (ticket, job) = (link.ticket(), link.number());
            match todo {
                Todo::Nothing => return,
                Todo::Do if link.heard().operation().is_some() => {}
                Todo::Do => {
                    let heard = link.heard();
                    if let Some(step) = Step::of(&heard) {
                        link.done();
                        self.led.hear(ticket, step, now, link, shell);
                        continue;
                    }
                    let status = match heard.number() {
                        say::DISPLAY_START => match shell.lends(link.who().program.as_str(), link.who().way) {
                            Ok(()) => {
                                draw(heard.bytes(INSIDE + 1), shell);
                                CommandStatus::Ok
                            }
                            Err(_) => CommandStatus::ErrorBusy,
                        },
                        say::RESET => {
                            let asked = (Operation::DeviceReset, None, ticket);
                            if self.wish.is_none() && self.wishes(asked, link, shell, world).is_ok() {
                                link.done();
                                continue;
                            }
                            CommandStatus::ErrorBusy
                        }
                        _ => match world.old(ticket, &heard, link.has_more()) {
                            Taken::Kept => continue,
                            Taken::Read => {
                                link.done();
                                continue;
                            }
                            Taken::Not => CommandStatus::ErrorNotImplemented,
                        },
                    };
                    link.done();
                    // There is room for it, or the link had not given it out.
                    let _ = link.say_status(ticket, status);
                }
                Todo::Start if self.wish.is_some() || self.next.is_some() => {
                    link.done();
                    link.end(job, End::Failed(ProblemCode::Busy), &Written::default());
                }
                Todo::Start => {
                    let begun = match link.heard().operation() {
                        None => Err(ProblemCode::Unsupported),
                        Some(operation) if operation.needs_yes() => {
                            self.wishes((operation, Some(job), ticket), link, shell, world)
                        }
                        Some(operation) => shell
                            .ask(job, operation, &link.heard().request(), None)
                            .map(|order| self.next = Some(order)),
                    };
                    link.done();
                    if let Err(code) = begun {
                        fail(job, code, link, shell);
                    }
                }
                Todo::Stop(_) => self.stop(job, now, link, shell),
                Todo::Abandon => match self.wish.take_if(|wish| wish.job.is_none() && wish.ticket == ticket) {
                    Some(wish) => shell.withdraw(wish.shown),
                    None => world.abandon(ticket),
                },
                Todo::Ask => (self.asking, self.question, self.shown) = (Asking::Person, *link.question(), 0),
                Todo::AskNoMore => {
                    shell.withdraw(self.shown);
                    if self.asking == Asking::Chance {
                        (self.news, self.about) = (News::NotPaired, self.question.who.program);
                    }
                    (self.asking, self.shown) = (Asking::Nobody, 0);
                }
                Todo::Release(key) => world.release(key),
                Todo::LeaveApp => self.led.leave(link, shell),
                Todo::Draw => {
                    draw(link.heard().bytes(1), shell);
                    link.done();
                }
                Todo::EndDisplay => shell.lent_is_over(),
                Todo::Close => world.close(link.session()),
            }
        }
    }

    /// Asks the person for what has to have their yes each time.
    fn wishes<const N: usize>(
        &mut self,
        (operation, job, ticket): (Operation, Option<u32>, Ticket),
        link: &Link<'_, N>,
        shell: &mut Shell<A>,
        world: &impl World,
    ) -> Result<(), ProblemCode> {
        let heard = link.heard();
        let name = if operation == Operation::ConnectionForget { heard.text(2) } else { "" };
        let (thing, is_all) = (heard.value(1), heard.value(3) != 0);
        let name = Text::whole(name).ok_or(ProblemCode::Unsupported)?;
        let mut wish = Wish { shown: 0, job, ticket, operation, thing, name, is_all };
        let who = link.who().program.as_str();
        wish.shown = if let Request::ConnectionForget(asked) = &wish.request() {
            shell.may_begin()?;
            shell.come(question(asked, who, world.links())?)?
        } else if job.is_some() {
            shell.come_for(operation, who, "")?
        } else {
            shell.may_begin()?;
            shell.come(settings::question(operation, who).ok_or(ProblemCode::Unsupported)?)?
        };
        self.wish = Some(wish);
        Ok(())
    }

    fn stop<const N: usize>(&mut self, job: u32, now: u64, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
        if let Some(wish) = self.wish.take_if(|wish| wish.job == Some(job)) {
            shell.withdraw(wish.shown);
            link.end(job, End::Stopped, &Written::default());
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
            shell.withdraw(shown);
            self.typed = None;
        }
        if let (None, Some(wants)) = (self.typed, asks) {
            let arrival = match wants {
                Wants::Act => Coming::Old.arrival(),
                Wants::Once(operation) => settings::question(operation, ""),
            };
            // When too many wait already, it comes after them.
            self.typed = arrival.and_then(|arrival| shell.come(arrival).ok()).map(|shown| (wants, shown));
        }
    }

    /// Asks the person, and tells what they said.
    fn ask<const N: usize>(&mut self, link: &mut Link<'_, N>, shell: &mut Shell<A>, world: &mut impl World) {
        if self.asking == Asking::Person && self.shown == 0 {
            let Question { number, who, code } = &self.question;
            let name = who.program.as_str();
            let coming = match *code {
                Some(digits) => Coming::Pair { name, digits, is_known: link.is_paired(&who.program) },
                None => Coming::Old,
            };
            match coming.arrival() {
                // When too many wait already, it comes after them. The link knows when that is too late.
                Some(arrival) => self.shown = shell.come(arrival).unwrap_or(0),
                None => {
                    self.asking = Asking::Nobody;
                    link.decide(*number, Decision::No);
                }
            }
        }
        loop {
            let wished = self.wish.as_ref().map_or(0, |wish| wish.shown);
            let typed = self.typed.map_or(0, |(_, shown)| shown);
            let all = [self.shown, wished, typed];
            let Some((number, said)) = shell.reply(|number| all.contains(&number)) else { break };
            // Only a guest with a third answer has Right, and these questions have two.
            let is_no = matches!(said, Said::No | Said::Right);
            if number == typed {
                let Some((wants, shown)) = &mut self.typed else { continue };
                *shown = 0;
                let is_yes = matches!(said, Said::Yes(_));
                // When nobody answered they hear that by themselves.
                if is_yes || is_no {
                    world.allow_typist(is_yes);
                }
                if is_yes && *wants == Wants::Act {
                    (self.news, self.about) = (News::Allowed, Program::EMPTY);
                }
            } else if number == self.shown {
                // The link counts the time too, and takes the question away when the device locks.
                if let Said::Yes(_) = said {
                    self.asking = Asking::Chance;
                } else if is_no {
                    (self.asking, self.shown) = (Asking::Nobody, 0);
                    link.decide(self.question.number, Decision::No);
                }
            } else if let Some(wish) = self.wish.take() {
                let Some(job) = wish.job else {
                    if let Said::Yes(_) = said {
                        world.reset();
                    } else {
                        // There is room for it, as nothing else of this program was heard since.
                        let _ = link.say_status(wish.ticket, CommandStatus::Error);
                    }
                    continue;
                };
                let result = match said {
                    Said::Yes(yes) => shell.ask(job, wish.operation, &wish.request(), Some(yes)),
                    Said::No | Said::Right => Err(ProblemCode::Refused),
                    Said::NotAnswered => Err(ProblemCode::NotAnswered),
                    Said::Locked => Err(ProblemCode::Locked),
                    Said::NotDone(code) => Err(code),
                };
                match result {
                    Ok(order) => self.next = Some(order),
                    Err(code) => fail(job, code, link, shell),
                }
            }
        }
        if self.asking == Asking::Chance {
            self.let_in(link, world);
        }
        let name = self.about.as_str();
        let coming = match self.news {
            News::Nothing => return,
            News::LetIn => Coming::LetIn { name },
            News::Allowed => Coming::Allowed,
            News::NotPaired => Coming::NotPaired,
            News::NoRoom => Coming::NoRoom,
            News::Stopped => Coming::Stopped { name },
        };
        if coming.arrival().is_none_or(|arrival| shell.come(arrival).is_ok()) {
            self.news = News::Nothing;
        }
    }

    /// What comes of a yes, once there is a secret for it.
    fn let_in<const N: usize>(&mut self, link: &mut Link<'_, N>, world: &mut impl World) {
        // Who says no code cannot come back by itself, so it gets none.
        let mut token = Token::default();
        if self.question.code.is_some() {
            let Some(secret) = world.token() else { return };
            token = secret;
        }
        link.decide(self.question.number, Decision::Yes(token));
        self.about = self.question.who.program;
        self.news = match self.question.code {
            None => News::Allowed,
            Some(_) if link.is_paired(&self.about) => News::LetIn,
            Some(_) => News::NoRoom,
        };
        (self.asking, self.shown) = (Asking::Nobody, 0);
    }

    /// Shows who is there, and sends the picture to whoever mirrors it.
    fn show<const N: usize>(&mut self, now: u64, link: &mut Link<'_, N>, shell: &mut Shell<A>, is_typed: bool) {
        // The display says that a program acts for as long as Back stops one.
        if link.acting().is_none() && !is_typed {
            self.says_at = 0;
        } else if now >= self.says_at {
            self.says_at = now + SAYS_AGAIN;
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

/// What there is to say of a problem beside its code comes before the end of the job.
fn explain<A: App, const N: usize>(job: u32, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
    if let Some(detail) = shell.take_detail().get() {
        link.explain(job, detail);
    }
}

fn fail<A: App, const N: usize>(job: u32, code: ProblemCode, link: &mut Link<'_, N>, shell: &mut Shell<A>) {
    explain(job, link, shell);
    link.end(job, End::Failed(code), &Written::default());
}

fn draw<A: App>(picture: &[u8], shell: &mut Shell<A>) {
    if let Ok(picture) = picture.try_into() {
        shell.draws(picture);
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
        link.show_picture(&ScreenFrame { data: picture, orientation, bg_color: behind, fg_color: dots });
    });
}

/// What is asked about the settings and the alarms, as their area takes it.
fn setting<'a>(operation: Operation, heard: &Heard<'a>) -> Result<Request<'a>, ProblemCode> {
    let (text, value) = (|field| heard.text(field), |field| heard.value(field));
    Ok(match operation {
        Operation::SettingsList => Request::SettingsList(SettingsList { page: text(1), after: value(2) }),
        Operation::SettingsGet | Operation::SettingsSet => {
            let (key, new, was) = (text(1), text(2), text(4));
            if key.len() > 48 || new.len() > 96 || was.len() > 96 {
                return Err(ProblemCode::Invalid);
            }
            if operation == Operation::SettingsGet {
                return Ok(Request::SettingsGet(SettingsGet { key }));
            }
            Request::SettingsSet(SettingsSet { key, value: new, is_first: value(3) != 0, was })
        }
        Operation::AlarmList => Request::AlarmList,
        Operation::AlarmSave => Request::AlarmSave(AlarmSave {
            number: value(1),
            hour: value(2),
            minute: value(3),
            days: text(4),
            is_off: value(5) != 0,
        }),
        Operation::AlarmDelete => Request::AlarmDelete(AlarmDelete { number: value(1) }),
        Operation::AlarmAnswer => Request::AlarmAnswer(AlarmAnswer {
            answer: if value(1) == 0 { AlarmAnswerAnswer::Stop } else { AlarmAnswerAnswer::Later },
        }),
        _ => Request::DeviceOff,
    })
}

/// Does what is over at once, and answers it.
fn reply<A: App, const N: usize>(
    heard: &Heard<'_>,
    answer: &mut Answer<'_, N>,
    shell: &mut Shell<A>,
    world: &mut impl World,
) -> Result<(), ProblemCode> {
    let operation = heard.operation().ok_or(ProblemCode::Unsupported)?;
    let mut first = 0;
    match operation {
        Operation::Status => {
            answer.status(world.status());
            return Ok(());
        }
        Operation::ScreenImage => {
            let revision = shell.revision();
            let mut result = Err(ProblemCode::Busy);
            world.picture(&mut |picture, turn| {
                let turn = match turn {
                    Turn::Landscape => ScreenImageResultTurn::Landscape,
                    Turn::LeftHanded => ScreenImageResultTurn::LandscapeFlipped,
                    Turn::Portrait => ScreenImageResultTurn::Portrait,
                };
                answer.give(&ScreenImageResult { revision, turn, picture });
                result = Ok(());
            });
            return result;
        }
        Operation::ConnectionList => {
            list(world.links(), heard.value(1), |found| answer.give(found));
            return Ok(());
        }
        Operation::ScreenLook => first = heard.value(1) as usize,
        Operation::ScreenChoose => shell.choose(heard.value(1), heard.value(2))?,
        Operation::ScreenPress => {
            const KEYS: [Key; 6] = [Key::Up, Key::Down, Key::Right, Key::Left, Key::Ok, Key::Back];
            let key = KEYS.get(heard.value(2) as usize).ok_or(ProblemCode::Invalid)?;
            shell.press_key(heard.value(1), *key, heard.value(3) != 0)?;
        }
        Operation::ScreenType => shell.type_text(heard.value(1), heard.text(2), heard.value(3) != 0)?,
        Operation::LoginOpen | Operation::LoginRead => {
            let is_opened = operation == Operation::LoginOpen;
            let request = if is_opened { Request::LoginOpen } else { Request::LoginRead };
            if is_opened {
                shell.open("login", None)?;
            }
            if shell.answer(&request, &mut |reply| answer.give_reply(&reply)) {
                return Ok(());
            }
            // When no screen for it is open, nothing goes on there.
            if is_opened {
                return Err(ProblemCode::Unsupported);
            }
            answer.give(&LoginResult::default());
            return Ok(());
        }
        operation if Ours::KNOWN.has(operation) => {
            let request = setting(operation, heard)?;
            let now = world.now();
            return settings::answer((shell, world.ringer()), &request, now, &mut |reply| {
                answer.give_reply(&reply.by::<Ours>());
            });
        }
        _ => {
            let is_answered = shell.answer(&heard.request(), &mut |reply| answer.give_reply(&reply));
            return if is_answered { Ok(()) } else { Err(ProblemCode::Unsupported) };
        }
    }
    // Whoever pressed something wants to know what came of it.
    shell.look(first).lend(|screen| answer.give(screen));
    Ok(())
}
