// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_protocol::REFUSED_FOR;
use oxiflipper_terminal::{Arguments, Keys};

use crate::{
    Effect, Operation, Page, commands,
    console::{Console, EVERY, LONGEST_LINE, Piece, RED, RESET},
    heard::Heard,
    runner::{Act, Called, Runner},
    table::{Command, Ends, Hears, List, Next, Packed, Row, Wrong, sooner},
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
const NOT_ALLOWED: &str = "not allowed on the Flipper";
const NOBODY: &str = "nobody answered on the Flipper";

const HINT: &str = "Run `help` or `?` to list the commands, and Ctrl+C to stop one.\r\n\
    The Flipper may ask you before the first that reads or changes something.\r\n";

/// Those that are in every command line.
pub(crate) const BUILT_IN: List = commands![
    HELP,
    HELP.within(EVERY),
    MARK,
    MARK.within(EVERY),
    Row::new("start_rpc_session", "", "Hands the cable to a program, such as qFlipper"),
    Row::new("exit", "", "Goes back to the command line before this one").within(EVERY),
];
const HELP: Row = Row::new("help", "[command]", "Lists the commands, or says more about one");
const MARK: Row = Row::new("?", "[command]", "The same as help");

/// What is shown first.
#[derive(Clone, Copy, Debug, Default)]
pub struct Greeting {
    /// Lines that end with `\r\n`.
    pub drawing: &'static str,
    /// The name and the version of the firmware.
    pub firmware: &'static str,
}

impl Greeting {
    const NONE: Self = Self { drawing: "", firmware: "" };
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

#[derive(Clone, Copy)]
enum Now {
    Closed,
    Greets {
        until: u64,
    },
    Types,
    /// The arguments are read, which can take a moment. They are still in the console.
    Starts {
        /// None for a name that is in no list.
        command: Option<Command>,
    },
    /// Lists the commands, after the last one that is listed.
    Helps {
        last: &'static str,
    },
    /// Whether what was typed may be done.
    Asks {
        is_shown: bool,
        until: u64,
    },
    Runs,
    /// A command that took every byte was stopped, and who sends them does not know it yet. What still comes was for the
    /// command, and is no line, until nothing came up to this time. `None` when something just came.
    Drops {
        until: Option<u64>,
    },
    /// What comes from here on is for the session, which starts once the echo of its command is out.
    Opens,
    Talks,
}

/// What comes next.
enum Step {
    /// Whoever has the commands does this, and then it goes on.
    Do(Act),
    Tell(Work),
    /// Nothing runs and nothing is typed, until this time.
    Rest(Option<u64>),
}

const AGAIN: Step = Step::Tell(Work::Again);

/// The command line. Whoever has the commands is a [`Runner`], and here is all of it that waits for nothing.
pub struct Shell {
    console: Console,
    keys: Keys,
    heard: Heard,
    now: Now,
    greeting: Greeting,
    /// The command that runs or is asked for, and what it waits for.
    called: Called,
    next: Next,
    trust: Trust,
    /// What they said to [`Work::AskFor`].
    once: Trust,
    /// Ctrl+C, or Back on the device. It is so too while a command does a piece that nobody may do twice, so whoever
    /// drops that stops it.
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
    /// How much was typed before the last piece, once nobody is there any more.
    waited: Option<usize>,
}

impl Shell {
    /// `commands` are those of its [`Runner`], with [ours](List::with_ours). `line` is what is typed, and while a command
    /// runs a piece of its answer.
    pub const fn new(commands: &'static List, line: &'static mut [u8; LONGEST_LINE]) -> Self {
        Self {
            console: Console::new(commands, line),
            keys: Keys::new(),
            heard: Heard::new(),
            now: Now::Closed,
            greeting: Greeting::NONE,
            called: Called::NOTHING,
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
            waited: None,
        }
    }

    /// Someone opened the port. `now` is in milliseconds, and only goes up. `trust` is what the person said since the
    /// cable is in, or [`Trust::Yes`] when they chose never to be asked.
    pub fn open(&mut self, greeting: Greeting, trust: Trust, now: u64) {
        self.console.clear();
        self.heard.clear();
        self.keys = Keys::new();
        self.trust = trust;
        self.why = None;
        self.greeting = greeting;
        self.now = Now::Greets { until: now + QUIET_FOR };
    }

    /// The port is closed, or the device is locked. What runs [ends with that](Ends), or goes on to its end, and so does
    /// each line that came before and was not read yet: a script can send `power reboot` and leave. The lines that were
    /// typed stay for the next time.
    ///
    /// It calls `acts` before it does more than read, because the person still has to see that. Call it again at the time
    /// that it gives, when what goes on waits for that, and until it gives none. For the Back of the person, drop it where
    /// it waits, and call it again after [`Shell::stop`].
    pub async fn close(&mut self, runner: &mut impl Runner, now: u64, acts: &mut dyn FnMut()) -> Option<u64> {
        self.waited = None;
        loop {
            match self.step_to_close(now, acts) {
                Step::Do(act) => {
                    runner.act(act, self, now).await;
                    self.did(act);
                    if act == Act::Leave {
                        return None;
                    }
                }
                Step::Rest(at) => return at,
                Step::Tell(_) => {}
            }
        }
    }

    fn step_to_close(&mut self, now: u64, acts: &mut dyn FnMut()) -> Step {
        if self.console.is_lent() {
            return Step::Do(Act::GiveBack);
        }
        // Nobody reads it.
        self.console.drop_output();
        let waits = self.heard.len();
        let waited = self.waited.replace(waits);
        match self.now {
            Now::Types if waits > 0 => {}
            Now::Starts { .. } => {}
            Now::Helps { .. } => {
                self.done();
                return AGAIN;
            }
            Now::Runs => {
                let Called { effect, hears, ends, .. } = self.called;
                let goes_on = match ends {
                    Ends::ByItself => true,
                    Ends::WhenTold => !self.is_stopping,
                    // It is done as far as it needs nobody. What it takes may be there already, such as the yes to its
                    // question or the end of a text.
                    Ends::WithPort => {
                        let has_more = hears == Hears::All && waits > 0 && waited != Some(waits);
                        !self.is_stopping && effect > Effect::Reads && (has_more || self.next == Next::More)
                    }
                };
                if !goes_on {
                    return Step::Do(Act::Stop);
                }
                if effect > Effect::Reads {
                    acts();
                }
            }
            now => {
                self.is_withdrawn |= matches!(now, Now::Asks { is_shown: true, .. });
                return Step::Do(if self.kept.is_some() { Act::Release } else { Act::Leave });
            }
        }
        match (self.step(now), self.now) {
            (Step::Tell(Work::Wait(None)), Now::Runs) => Step::Do(Act::Stop),
            (Step::Tell(Work::Wait(at)), Now::Runs) => Step::Rest(at),
            (Step::Do(act), _) => Step::Do(act),
            _ => AGAIN,
        }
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
            Now::Runs => self.called.hears,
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
        self.console.take(room)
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
        match self.now {
            Now::Asks { .. } if self.called.needs_yes.is_some() => self.once = answer,
            _ => self.trust = answer,
        }
    }

    /// The strongest thing that the command that runs can do, or the one that left something on, for the display to show
    /// that someone acts.
    pub fn acts(&self) -> Option<Effect> {
        let runs = matches!(self.now, Now::Runs).then_some(self.called.effect);
        runs.max(self.kept)
    }

    /// Whether Ctrl+C and Back stop what goes on.
    pub fn hears_stop(&self) -> bool {
        !matches!(self.now, Now::Runs if self.called.ends == Ends::ByItself)
    }

    /// The person pressed Back on the device. What runs stops, unless it only [ends by itself](Ends::ByItself), and for ten
    /// seconds nothing starts that does more than read. Whoever sent it is told why.
    pub fn stop(&mut self, now: u64) {
        self.stopped_at = Some(now);
        self.is_releasing = true;
        if !self.hears_stop() {
            return;
        }
        if let Now::Starts { .. } | Now::Helps { .. } | Now::Asks { .. } | Now::Runs = self.now {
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
        if let Now::Asks { .. } | Now::Runs = self.now
            && self.called.effect > Effect::Open
        {
            self.interrupt(LOCKED);
        }
    }

    fn interrupt(&mut self, why: &'static str) {
        (self.is_stopping, self.why) = (true, Some(why));
        self.heard.clear();
    }

    /// What was typed after `start_rpc_session`. It is for the session.
    pub fn left(&mut self) -> &mut Heard {
        &mut self.heard
    }

    /// The session is over, and what comes now is typed again.
    pub fn session_ended(&mut self) {
        if let Now::Talks = self.now {
            self.done();
        }
    }

    /// The session did not start. Programs know the first words.
    pub fn refuse_session(&mut self, reason: &'static str) {
        self.console.say_texts(&["Session start error: ", reason, "\r\n"]);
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
        self.console.say_texts(&[RED, red, RESET]);
        self.done();
    }

    /// Does the next thing. Call it after anything that went in, or that was taken.
    ///
    /// It can be dropped where it waits, for Back or when the cable is out. Nobody knows then how far the command came, so
    /// it does not go on: the next call stops it, and so does [`Shell::close`]. Only what [ends by itself](Ends::ByItself)
    /// does that piece again. Never drop it only because bytes came. It does a short piece, and they can wait for that.
    pub async fn work(&mut self, runner: &mut impl Runner, now: u64) -> Work {
        loop {
            let act = match self.step(now) {
                Step::Do(act) => act,
                Step::Tell(work) => return work,
                Step::Rest(until) => return Work::Wait(sooner(until, runner.rest(now))),
            };
            runner.act(act, self, now).await;
            if let Some(work) = self.did(act) {
                return work;
            }
        }
    }

    fn step(&mut self, now: u64) -> Step {
        // Nothing may be typed into it before.
        if self.console.is_lent() {
            return Step::Do(Act::GiveBack);
        }
        if mem::take(&mut self.is_withdrawn) {
            return Step::Tell(Work::AskNoMore);
        }
        if self.is_releasing && self.kept.is_some() {
            return Step::Do(Act::Release);
        }
        self.is_releasing = false;
        if let Now::Types = self.now {
            return self.read_keys(now);
        }
        if !self.console.is_quiet() {
            return AGAIN;
        }
        match self.now {
            Now::Closed | Now::Talks | Now::Types => return Step::Tell(Work::Wait(None)),
            Now::Greets { until } if now < until => return Step::Tell(Work::Wait(Some(until))),
            Now::Greets { .. } => {
                let Greeting { drawing, firmware } = self.greeting;
                self.console.say_texts(&["\r\n", drawing, "\r\n", firmware, "\r\n", HINT]);
                self.done();
            }
            Now::Helps { .. } | Now::Starts { .. } if self.is_stopping => self.done_early(),
            Now::Helps { last } => {
                let (length, next) = self.console.help(last);
                self.console.say_page(length);
                match next {
                    Some(last) => self.now = Now::Helps { last },
                    None => self.done(),
                }
            }
            Now::Opens => return Step::Do(Act::Release),
            Now::Drops { until } => match until {
                Some(until) if now < until => return Step::Tell(Work::Wait(Some(until))),
                Some(_) => self.done_early(),
                None => self.now = Now::Drops { until: Some(now + SENT_WITHIN) },
            },
            Now::Asks { is_shown, until } => return Step::Tell(self.go_on_asking(is_shown, until, now)),
            Now::Starts { .. } => {
                self.is_stopping = true;
                return Step::Do(Act::Start);
            }
            Now::Runs => return self.go_on(now),
        }
        AGAIN
    }

    /// Whoever has the commands did this to its end.
    fn did(&mut self, act: Act) -> Option<Work> {
        match act {
            Act::Start | Act::Next => {}
            Act::GiveBack => return None,
            Act::Stop => {
                self.kept = None;
                if self.called.hears == Hears::All {
                    self.heard.clear();
                    self.now = Now::Drops { until: None };
                } else {
                    self.done_early();
                }
            }
            Act::Release => {
                (self.kept, self.is_releasing) = (None, false);
                if !matches!(self.now, Now::Opens) {
                    return None;
                }
                self.now = Now::Talks;
                return Some(Work::OpenSession);
            }
            Act::Leave => {
                self.now = Now::Closed;
                self.console.clear();
                self.heard.clear();
            }
        }
        Some(Work::Again)
    }

    fn read_keys(&mut self, now: u64) -> Step {
        loop {
            let adds = |byte: u8| matches!(byte, b' '..=b'~');
            let is_quiet = self.console.is_quiet();
            if !is_quiet && !(self.console.takes_letter() && self.heard.first().is_some_and(adds)) {
                return AGAIN;
            }
            let key = match self.heard.byte() {
                Some(byte) => self.keys.feed(byte, now),
                None => match self.keys.wait(now) {
                    None if is_quiet => return Step::Rest(self.keys.wakes_at()),
                    None => return AGAIN,
                    key => key,
                },
            };
            if let Some(key) = key
                && self.console.key(key)
            {
                self.start();
                return AGAIN;
            }
        }
    }

    fn start(&mut self) {
        let console = &mut self.console;
        let (name, rest) = console.name_and_rest();
        let command = console.find(name);
        if command.is_some_and(Command::is_alone) && self.has_app {
            return self.done_with("this command cannot be run while an application is open");
        }
        match name {
            _ if command.is_none() && !console.within.is_empty() => console.say_unknown(),
            "help" | "?" => {
                let Some(name) = Arguments::new(rest).word() else {
                    self.now = Now::Helps { last: "" };
                    return;
                };
                let Some(command) = console.find(name) else {
                    return self.done_with("there is no such command");
                };
                console.say_texts(&["usage: ", command.name(), " "]);
                console.say(Piece::Packed(command.usage()));
                console.say_text("\r\n");
                console.say(Piece::Packed(command.about()));
            }
            "start_rpc_session" if command.is_some() => {
                self.now = Now::Opens;
                return;
            }
            "exit" if command.is_some() => {
                console.within = "";
                self.is_releasing = true;
            }
            _ => {
                self.now = Now::Starts { command };
                return;
            }
        }
        self.done();
    }

    /// For [`Act::Start`]: the command, and what goes to it. There is none when the name is in no list, for commands that
    /// come and go while the device is on, and then all of the line goes to whoever may know it.
    pub fn typed(&self) -> (Option<Command>, Arguments<'_>) {
        match self.now {
            Now::Starts { command: Some(command) } => (Some(command), Arguments::new(self.console.name_and_rest().1)),
            _ => (None, Arguments::new(self.console.text())),
        }
    }

    /// For a [`Runner`] whose commands are in another task: the line has only the arguments from here on, and they are this
    /// long.
    pub fn keep_arguments(&mut self) -> usize {
        self.console.keep_arguments()
    }

    /// The line goes to whoever reads the arguments or does a piece, who writes the answer in it. Until it is [given
    /// back](Shell::give_back_line) nothing else happens here.
    pub fn lend_line(&mut self) -> &'static mut [u8] {
        self.console.lend()
    }

    pub fn is_line_lent(&self) -> bool {
        self.console.is_lent()
    }

    pub fn give_back_line(&mut self, line: &'static mut [u8]) {
        self.console.give_back(line);
    }

    /// The arguments were read, up to the last `left` bytes of them. It runs, or the person is asked first.
    pub fn started(&mut self, called: Result<Called, Wrong>, left: usize, now: u64) {
        self.is_stopping = false;
        let Now::Starts { command, .. } = self.now else { return };
        match called {
            Err(Wrong::Argument(name, usage)) => self.console.say_usage(name, usage, left),
            Err(Wrong::Say(text)) => self.console.say_text(text),
            Err(Wrong::Unknown) => self.console.say_unknown(),
            Ok(called) => match command.map_or(("", Packed(&[])), Command::opens) {
                ("", _) => {
                    self.called = called;
                    return self.begin(now);
                }
                (inner, greeting) => {
                    self.console.say(Piece::Packed(greeting));
                    self.console.within = inner;
                }
            },
        }
        self.done();
    }

    fn begin(&mut self, now: u64) {
        let Called { effect, needs_yes, .. } = self.called;
        if effect == Effect::Open {
            return self.run();
        }
        if self.is_locked {
            return self.done_with(LOCKED);
        }
        if effect > Effect::Reads && self.stopped_at.is_some_and(|at| now < at + u64::from(REFUSED_FOR)) {
            return self.done_with(STOPPED);
        }
        let mut trust = self.trust;
        if needs_yes.is_some() && trust == Trust::Yes {
            trust = Trust::Asks;
        }
        self.once = Trust::Asks;
        match trust {
            Trust::Yes => self.run(),
            Trust::Asks => self.now = Now::Asks { is_shown: false, until: now + ANSWER_WITHIN },
            Trust::No => self.done_with(NOT_ALLOWED),
            Trust::Silent => self.done_with(NOBODY),
        }
    }

    fn run(&mut self) {
        if self.called.hears == Hears::OnlyStop {
            // As it is with what comes while it runs.
            self.is_stopping = self.heard.skip_past(CTRL_C);
        }
        self.now = Now::Runs;
    }

    fn go_on_asking(&mut self, is_shown: bool, until: u64, now: u64) -> Work {
        let Called { effect, needs_yes, .. } = self.called;
        if self.is_stopping || now >= until {
            if self.is_stopping {
                self.done_early();
            } else {
                if needs_yes.is_none() {
                    self.trust = Trust::Silent;
                }
                self.done_with(NOBODY);
            }
            return if is_shown { Work::AskNoMore } else { Work::Again };
        }
        match if needs_yes.is_some() { self.once } else { self.trust } {
            Trust::Asks if is_shown => return Work::Wait(Some(until)),
            Trust::Asks => {
                self.now = Now::Asks { is_shown: true, until };
                return needs_yes.map_or(Work::Ask(effect), Work::AskFor);
            }
            Trust::Yes => self.run(),
            Trust::No | Trust::Silent => self.done_with(NOT_ALLOWED),
        }
        Work::Again
    }

    fn go_on(&mut self, now: u64) -> Step {
        let Called { hears, ends, .. } = self.called;
        if self.is_stopping {
            return Step::Do(Act::Stop);
        }
        let until = match self.next {
            Next::At(at) if now < at => Some(at),
            Next::Listen => None,
            _ => Some(now),
        };
        if until != Some(now) && !(hears == Hears::All && !self.heard.is_empty()) {
            return Step::Tell(Work::Wait(until));
        }
        self.is_stopping = ends != Ends::ByItself;
        Step::Do(Act::Next)
    }

    /// For [`Act::Next`]: what was typed for the command, and where the next piece of its answer goes.
    pub fn around(&mut self) -> (&mut Heard, Page<'_>) {
        (&mut self.heard, self.console.page())
    }

    /// The command did a piece, and this much of the page is its answer.
    pub fn went(&mut self, next: Next, called: Called, length: usize) {
        (self.next, self.called, self.is_stopping) = (next, called, false);
        if length > 0 {
            self.console.say_page(length);
        }
        if let Next::Done | Next::Keeps = next {
            self.kept = (next == Next::Keeps).then_some(called.effect);
            self.done();
        }
    }
}
