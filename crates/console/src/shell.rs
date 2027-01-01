// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_protocol::REFUSED_FOR;

use oxiflipper_terminal::{Arguments, Keys, trim};

use crate::{
    Effect, Operation,
    console::{Console, EVERY, RED, RESET},
    heard::Heard,
    table::{Around, Command, Commands, Ends, Hears, List, Next, Wrong, sooner},
};

/// Nothing is said before this. qFlipper opens the port and closes it at once, and then opens it again.
const QUIET_FOR: u64 = 100;
/// How long a person has to answer, as in `oxiflipper-link`.
const ANSWER_WITHIN: u64 = 60_000;
/// Who sends the content of a file does not pause for this long.
const SENT_WITHIN: u64 = 500;
const CTRL_C: u8 = 0x03;
/// A script that reads only an error would try again.
const STOPPED: &str = "the person pressed Back on the Flipper, so ask them before you go on";
const LOCKED: &str = "the Flipper is locked";

const HINT: &str = "Run `help` or `?` to list the commands, and Ctrl+C to stop one.\r\n\
    The Flipper may ask you before the first that reads or changes something.\r\n";

const BUILT_IN: List = List::These(&[
    HELP,
    HELP.within(EVERY),
    MARK,
    MARK.within(EVERY),
    Command::new("start_rpc_session", "", "Hands the cable to a program, such as qFlipper"),
    Command::new("exit", "", "Goes back to the command line before this one").within(EVERY),
]);
const HELP: Command = Command::new("help", "[command]", "Lists the commands, or says more about one");
const MARK: Command = Command::new("?", "[command]", "The same as help");

/// What is shown first.
#[derive(Clone, Copy, Debug, Default)]
pub struct Greeting {
    /// Lines that end with `\r\n`.
    pub drawing: &'static str,
    /// The name and the version of the firmware.
    pub firmware: &'static str,
}

/// What the person said about whoever is at the other end of the cable. It is good until the cable is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Nothing yet.
    Asks,
    Yes,
    No,
    /// They were asked, and did not answer.
    Silent,
}

/// What [`Shell::work`] wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Send what [`Shell::take`] has, and then work again.
    Again,
    /// Work again when something came, or at this time.
    Wait(Option<u64>),
    /// Ask the person if whoever is at the other end may do this and all that comes after it, and tell the answer with
    /// [`Shell::decide`].
    Ask(Effect),
    /// The same for this one command. The answer says nothing of any other.
    AskFor(Operation),
    /// Take the question away.
    AskNoMore,
    /// The bytes are for a session of `oxiflipper-link` from here on, and the first of them are in [`Shell::left`]. If
    /// there can be none, say why with [`Shell::refuse_session`].
    OpenSession,
}

enum Now<R> {
    Closed,
    Greets {
        until: u64,
        greeting: Greeting,
    },
    Types,
    /// The arguments of this command are read, which can take a moment. They are still in the console.
    Starts {
        command: &'static Command,
        /// The arguments begin with what was typed as the name, because no command has that.
        has_name: bool,
    },
    /// Lists the commands, after the last one that is listed.
    Helps {
        last: &'static str,
    },
    Asks {
        run: R,
        is_shown: bool,
        until: u64,
    },
    Runs(R),
    /// A command that took every byte was stopped, and who sends them does not know it yet. What still comes was for the
    /// command, and is no line, until nothing came up to this time. `None` when something just came.
    Drops {
        until: Option<u64>,
    },
    /// What comes from here on is for the session, which starts once the echo of its command is out.
    Opens,
    Talks,
}

/// The command line, with the commands `C`.
pub struct Shell<C: Commands> {
    console: Console,
    keys: Keys,
    heard: Heard,
    now: Now<C::Run>,
    /// What the command that runs waits for.
    next: Next,
    trust: Trust,
    /// What they said to [`Work::AskFor`].
    once: Trust,
    /// Ctrl+C, or Back on the device.
    is_stopping: bool,
    /// What whoever sent the command hears about that, when it was not them.
    why: Option<&'static str>,
    is_locked: bool,
    /// When the person last pressed Back.
    stopped_at: Option<u64>,
    /// The question is gone, and the display does not know it yet.
    is_withdrawn: bool,
    /// What the last command left on, by the strongest thing that it can do.
    kept: Option<Effect>,
    /// It has to go off now.
    is_releasing: bool,
    has_app: bool,
}

impl<C: Commands> Default for Shell<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Commands> Shell<C> {
    const ALL: &'static List = &List::Both(&BUILT_IN, C::LIST);

    pub const fn new() -> Self {
        Self {
            console: Console::new(),
            keys: Keys::new(),
            heard: Heard::new(),
            now: Now::Closed,
            next: Next::More,
            trust: Trust::Asks,
            once: Trust::Asks,
            is_stopping: false,
            why: None,
            is_locked: false,
            stopped_at: None,
            is_withdrawn: false,
            kept: None,
            is_releasing: false,
            has_app: false,
        }
    }

    /// Whether there is a command with this name, wherever it can be typed.
    pub fn knows(name: &str) -> bool {
        let mut knows = false;
        Self::ALL.each(&mut |command| knows |= command.name == name);
        knows
    }

    /// Someone opened the port. `now` is in milliseconds, and only goes up. `trust` is what the person said since the
    /// cable is in, or [`Trust::Yes`] when they chose never to be asked.
    pub fn open(&mut self, greeting: Greeting, trust: Trust, now: u64) {
        self.console.clear();
        self.heard.clear();
        self.keys = Keys::new();
        self.trust = trust;
        self.why = None;
        self.now = Now::Greets { until: now + QUIET_FOR, greeting };
    }

    /// The port is closed, or the device is locked. What runs [ends with that](Ends), or goes on to its end, and so does
    /// each line that came before and was not read yet: a script can send `power reboot` and leave. The lines that were
    /// typed stay for the next time.
    ///
    /// It calls `acts` before it does more than read, because the person still has to see that. Call it again at the time
    /// that it gives, when what goes on waits for that, and until it gives none. For the Back of the person, drop it where
    /// it waits, and call it again after [`Shell::stop`].
    pub async fn close(&mut self, commands: &mut C, now: u64, acts: &mut dyn FnMut()) -> Option<u64> {
        // Whether what runs would wait for somebody who left.
        let mut is_in_vain = false;
        loop {
            // Nobody reads it.
            self.console.drop_output();
            match &mut self.now {
                Now::Types if !self.heard.is_empty() => {}
                Now::Starts { .. } => {}
                Now::Helps { .. } => {
                    self.done();
                    continue;
                }
                Now::Runs(run) => {
                    let takes_all = C::hears(run) == Hears::All;
                    let goes_on = match C::ends(run) {
                        _ if is_in_vain => false,
                        Ends::ByItself => true,
                        Ends::WhenTold => !self.is_stopping,
                        // It is done as far as it needs nobody. What it takes may be there already, such as the yes to
                        // its question or the end of a text.
                        Ends::WithPort => {
                            let has_more = self.next == Next::More || takes_all && !self.heard.is_empty();
                            !self.is_stopping && has_more && C::effect(run) > Effect::Reads
                        }
                    };
                    if !goes_on {
                        commands.stop(run).await;
                        if takes_all {
                            self.heard.clear();
                        }
                        self.done();
                        is_in_vain = false;
                        continue;
                    }
                    if C::effect(run) > Effect::Reads {
                        acts();
                    }
                }
                Now::Asks { is_shown, .. } => {
                    self.is_withdrawn |= *is_shown;
                    break;
                }
                _ => break,
            }
            let waiting = self.heard.len();
            let work = self.work(commands, now).await;
            if let Now::Runs(run) = &self.now {
                is_in_vain = match (C::ends(run), work) {
                    (Ends::WithPort, _) => self.next != Next::More && self.heard.len() == waiting,
                    (_, Work::Wait(Some(at))) => return Some(at),
                    (_, work) => work == Work::Wait(None),
                };
            }
        }
        self.release(commands).await;
        commands.leave().await;
        self.now = Now::Closed;
        self.console.clear();
        self.heard.clear();
        None
    }

    async fn release(&mut self, commands: &mut C) {
        if self.kept.is_some() {
            commands.release().await;
        }
        (self.kept, self.is_releasing) = (None, false);
    }

    /// Takes bytes that came, and says how many. The rest has to come again after [`Shell::work`].
    pub fn feed(&mut self, bytes: &[u8]) -> usize {
        let hears = match &mut self.now {
            // Nobody hears it, and it must not hold up who sends it.
            Now::Closed => return bytes.len(),
            Now::Drops { until } => {
                if !bytes.is_empty() {
                    *until = None;
                }
                return bytes.len();
            }
            Now::Talks => return 0,
            Now::Greets { .. } | Now::Types | Now::Opens => return self.heard.put(bytes),
            Now::Starts { .. } | Now::Helps { .. } | Now::Asks { .. } => Hears::Stop,
            Now::Runs(run) => C::hears(run),
        };
        if hears == Hears::All {
            return self.heard.put(bytes);
        }
        let stop = bytes.iter().rposition(|byte| *byte == CTRL_C);
        let after = stop.map_or(0, |at| at + 1);
        if stop.is_some() {
            self.is_stopping = self.hears_stop();
            self.heard.clear();
        }
        match hears {
            Hears::OnlyStop if !self.is_stopping => bytes.len(),
            _ => after + self.heard.put(&bytes[after..]),
        }
    }

    /// Gives the next bytes to send, and says how many.
    pub fn take(&mut self, room: &mut [u8]) -> usize {
        self.console.take(Self::ALL, room)
    }

    /// Whether an app has the screen. Some commands do not run then.
    pub fn set_app(&mut self, has_app: bool) {
        self.has_app = has_app;
    }

    pub fn trust(&self) -> Trust {
        self.trust
    }

    /// The answer to [`Work::Ask`] or to [`Work::AskFor`].
    pub fn decide(&mut self, answer: Trust) {
        match &self.now {
            Now::Asks { run, .. } if C::needs_yes(run).is_some() => self.once = answer,
            _ => self.trust = answer,
        }
    }

    /// The strongest thing that the command that runs can do, or the one that left something on, for the display to show
    /// that someone acts.
    pub fn acts(&self) -> Option<Effect> {
        let runs = match &self.now {
            Now::Runs(run) => Some(C::effect(run)),
            _ => None,
        };
        runs.max(self.kept)
    }

    /// Whether Ctrl+C and Back stop what goes on.
    pub fn hears_stop(&self) -> bool {
        !matches!(&self.now, Now::Runs(run) if C::ends(run) == Ends::ByItself)
    }

    /// The person pressed Back on the device. What runs stops, unless it only [ends by itself](Ends::ByItself), and for ten
    /// seconds nothing starts that does more than read. Whoever sent it is told why.
    pub fn stop(&mut self, now: u64) {
        self.stopped_at = Some(now);
        self.is_releasing = true;
        if !self.hears_stop() {
            return;
        }
        if let Now::Starts { .. } | Now::Helps { .. } | Now::Asks { .. } | Now::Runs(_) = self.now {
            self.interrupt(STOPPED);
        }
    }

    /// The device was locked or unlocked. A locked one answers only what it is: anything else stops, with its question, and
    /// does not start. What the person said about whoever is there is good again once it is unlocked.
    pub fn set_locked(&mut self, is_locked: bool) {
        let was_locked = mem::replace(&mut self.is_locked, is_locked);
        if was_locked || !is_locked {
            return;
        }
        self.is_releasing = true;
        if let Now::Asks { run, .. } | Now::Runs(run) = &self.now
            && C::effect(run) > Effect::Open
        {
            self.interrupt(LOCKED);
        }
    }

    fn interrupt(&mut self, why: &'static str) {
        (self.is_stopping, self.why) = (true, Some(why));
        self.heard.clear();
    }

    /// What was typed after `start_rpc_session`. It is for the session.
    pub fn left(&mut self, into: &mut [u8]) -> usize {
        self.heard.take(into)
    }

    /// The session is over, and what comes now is typed again.
    pub fn session_ended(&mut self) {
        if let Now::Talks = self.now {
            self.done();
        }
    }

    /// The session did not start. Programs know the first words.
    pub fn refuse_session(&mut self, reason: &'static str) {
        self.console.say_text("Session start error: ");
        self.console.say_text(reason);
        self.console.say_text("\r\n");
        self.session_ended();
    }

    fn done(&mut self) {
        self.console.forget_line();
        self.console.prompt();
        self.now = Now::Types;
        self.next = Next::More;
        (self.is_stopping, self.why) = (false, None);
    }

    /// The same for what was stopped.
    fn done_early(&mut self) {
        if let Some(why) = self.why {
            // It can be in the middle of a line.
            self.console.say_text("\r\n");
            self.done_with(why);
        } else {
            self.done();
        }
    }

    fn done_with(&mut self, red: &'static str) {
        self.console.say_text(RED);
        self.console.say_text(red);
        self.console.say_text(RESET);
        self.done();
    }

    /// Does the next thing. Call it after anything that went in, or that was taken.
    ///
    /// It can be dropped where it waits, for Back or when the cable is out. Nobody knows then how far the command came, so
    /// it does not go on: the next call stops it, and so does [`Shell::close`]. Only what [ends by itself](Ends::ByItself)
    /// does that piece again. Never drop it only because bytes came. It does a short piece, and they can wait for that.
    pub async fn work(&mut self, commands: &mut C, now: u64) -> Work {
        if mem::take(&mut self.is_withdrawn) {
            return Work::AskNoMore;
        }
        if self.is_releasing {
            self.release(commands).await;
        }
        if let Now::Types = self.now {
            return self.read_keys(commands, now);
        }
        if !self.console.is_quiet() {
            return Work::Again;
        }
        match &mut self.now {
            Now::Closed | Now::Talks => return Work::Wait(None),
            Now::Types => {}
            Now::Greets { until, .. } if now < *until => return Work::Wait(Some(*until)),
            Now::Greets { greeting, .. } => {
                for text in ["\r\n", greeting.drawing, "\r\n", greeting.firmware, "\r\n", HINT] {
                    self.console.say_text(text);
                }
                self.done();
            }
            Now::Helps { .. } if self.is_stopping => self.done_early(),
            Now::Helps { last } => {
                let (length, next) = self.console.help(Self::ALL, last);
                self.console.say_page(length);
                match next {
                    Some(next) => *last = next,
                    None => self.done(),
                }
            }
            Now::Opens => {
                commands.release().await;
                self.now = Now::Talks;
                return Work::OpenSession;
            }
            Now::Drops { until } => match *until {
                Some(until) if now < until => return Work::Wait(Some(until)),
                Some(_) => self.done_early(),
                None => *until = Some(now + SENT_WITHIN),
            },
            Now::Asks { .. } => return self.go_on_asking(now),
            Now::Starts { command, has_name } => {
                let (command, has_name) = (*command, *has_name);
                self.go_on_starting(commands, command, has_name, now).await;
            }
            Now::Runs(_) => return self.go_on(commands, now).await,
        }
        Work::Again
    }

    fn read_keys(&mut self, commands: &mut C, now: u64) -> Work {
        loop {
            let adds = |byte: u8| matches!(byte, b' '..=b'~');
            if !self.console.is_quiet() && !(self.console.takes_letter() && self.heard.first().is_some_and(adds)) {
                return Work::Again;
            }
            let key = match self.heard.byte() {
                Some(byte) => self.keys.feed(byte, now),
                None => match self.keys.wait(now) {
                    Some(key) => Some(key),
                    None => {
                        let is_quiet = self.console.is_quiet();
                        let wakes_at = sooner(self.keys.wakes_at(), commands.rest(now));
                        return if is_quiet { Work::Wait(wakes_at) } else { Work::Again };
                    }
                },
            };
            if let Some(key) = key
                && self.console.key(Self::ALL, key)
            {
                self.start(commands, now);
                return Work::Again;
            }
        }
    }

    /// Out of [`Shell::work`], so that what it has on the stack is gone while a command waits for the card.
    #[inline(never)]
    fn start(&mut self, commands: &mut C, now: u64) {
        let line = self.console.text();
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut arguments = Arguments::new(trim(rest));
        let found = self.console.find(Self::ALL, name);
        let has_name = found.is_none();
        let Some(command) = found.or_else(|| self.console.by_name(Self::ALL)) else {
            let is_ours = self.console.within.is_none();
            return match is_ours.then(|| commands.other(name, trim(rest))).flatten() {
                Some(run) => self.begin(run, now),
                None => {
                    self.console.say_unknown(Self::ALL);
                    self.done();
                }
            };
        };
        if command.is_alone && self.has_app {
            return self.done_with("this command cannot be run while an application is open");
        }
        match (command.name, command.opens) {
            ("help" | "?", _) => {
                let Some(name) = arguments.word() else {
                    self.now = Now::Helps { last: "" };
                    return;
                };
                let Some(command) = self.console.find(Self::ALL, name) else {
                    return self.done_with("there is no such command");
                };
                for text in ["usage: ", command.name, " ", command.usage, "\r\n", command.about] {
                    self.console.say_text(text);
                }
                self.done();
            }
            ("start_rpc_session", _) => self.now = Now::Opens,
            ("exit", None) if command.within == Some(EVERY) => {
                self.console.within = None;
                self.is_releasing = true;
                self.done();
            }
            _ => self.now = Now::Starts { command, has_name },
        }
    }

    async fn go_on_starting(&mut self, commands: &mut C, command: &'static Command, has_name: bool, now: u64) {
        if self.is_stopping {
            return self.done_early();
        }
        let line = self.console.text();
        let mut arguments =
            Arguments::new(if has_name { line } else { line.split_once(' ').map_or("", |(_, rest)| trim(rest)) });
        // It stays so when this is dropped where it waits.
        self.is_stopping = true;
        let started = commands.start(command, &mut arguments).await;
        self.is_stopping = false;
        let left = arguments.rest().len();
        match started {
            Err(Wrong::Argument(name, usage)) => self.console.say_usage(name, usage, left),
            Err(Wrong::Say(text)) => self.console.say_text(text),
            Err(Wrong::Unknown) => self.console.say_unknown(Self::ALL),
            Ok(run) => match command.opens {
                Some((inner, greeting)) => {
                    self.console.say_text(greeting);
                    self.console.within = Some(inner);
                }
                None => return self.begin(run, now),
            },
        }
        self.done();
    }

    /// Runs it, or asks the person first.
    fn begin(&mut self, run: C::Run, now: u64) {
        let effect = C::effect(&run);
        if effect == Effect::Open {
            return self.run(run);
        }
        if self.is_locked {
            return self.done_with(LOCKED);
        }
        if effect > Effect::Reads && self.stopped_at.is_some_and(|at| now < at + u64::from(REFUSED_FOR)) {
            return self.done_with(STOPPED);
        }
        let trust = match C::needs_yes(&run) {
            Some(_) if matches!(self.trust, Trust::Yes | Trust::Asks) => {
                self.once = Trust::Asks;
                Trust::Asks
            }
            _ => self.trust,
        };
        match trust {
            Trust::Yes => self.run(run),
            Trust::Asks => self.now = Now::Asks { run, is_shown: false, until: now + ANSWER_WITHIN },
            Trust::No => self.done_with("not allowed on the Flipper"),
            Trust::Silent => self.done_with("nobody answered on the Flipper"),
        }
    }

    fn run(&mut self, run: C::Run) {
        if C::hears(&run) == Hears::OnlyStop {
            // As it is with what comes while it runs.
            self.is_stopping = self.heard.skip_past(CTRL_C);
        }
        self.now = Now::Runs(run);
    }

    fn go_on_asking(&mut self, now: u64) -> Work {
        let Now::Asks { run, is_shown, until } = mem::replace(&mut self.now, Now::Types) else { return Work::Again };
        let needs = C::needs_yes(&run);
        if self.is_stopping || now >= until {
            if !self.is_stopping {
                if needs.is_none() {
                    self.trust = Trust::Silent;
                }
                self.done_with("nobody answered on the Flipper");
            } else {
                self.done_early();
            }
            return if is_shown { Work::AskNoMore } else { Work::Again };
        }
        match if needs.is_some() { self.once } else { self.trust } {
            Trust::Asks if is_shown => {
                self.now = Now::Asks { run, is_shown, until };
                Work::Wait(Some(until))
            }
            Trust::Asks => {
                let effect = C::effect(&run);
                self.now = Now::Asks { run, is_shown: true, until };
                needs.map_or(Work::Ask(effect), Work::AskFor)
            }
            Trust::Yes => {
                self.run(run);
                Work::Again
            }
            Trust::No | Trust::Silent => {
                self.done_with("not allowed on the Flipper");
                Work::Again
            }
        }
    }

    async fn go_on(&mut self, commands: &mut C, now: u64) -> Work {
        let Now::Runs(run) = &mut self.now else { return Work::Again };
        if self.is_stopping {
            commands.stop(run).await;
            self.kept = None;
            if C::hears(run) == Hears::All {
                self.heard.clear();
                self.now = Now::Drops { until: None };
            } else {
                self.done_early();
            }
            return Work::Again;
        }
        let has_news = !self.heard.is_empty() && C::hears(run) == Hears::All;
        let until = match self.next {
            Next::At(at) if now < at => Some(at),
            Next::Listen => None,
            Next::More | Next::At(_) | Next::Done | Next::Keeps | Next::Unknown => Some(now),
        };
        if until != Some(now) && !has_news {
            return Work::Wait(until);
        }
        let mut page = self.console.page();
        // It stays so when this is dropped where it waits.
        self.is_stopping = C::ends(run) != Ends::ByItself;
        self.next = commands.next(run, Around { now, heard: &mut self.heard, page: &mut page }).await;
        self.is_stopping = false;
        let length = page.len();
        if self.next == Next::Unknown {
            self.console.take_page(length);
            self.console.say_unknown(Self::ALL);
            self.done();
            return Work::Again;
        }
        if length > 0 {
            self.console.say_page(length);
        }
        if let Next::Done | Next::Keeps = self.next {
            self.kept = if self.next == Next::Keeps { Some(C::effect(run)) } else { None };
            self.done();
        }
        Work::Again
    }
}
