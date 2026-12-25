// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use crate::{
    Effect,
    arguments::{Arguments, trim},
    console::{Console, EVERY, RED, RESET},
    heard::Heard,
    keys::Keys,
    page::Page,
    table::{Around, Command, Commands, Hears, List, Next, Wrong},
};

/// Nothing is said before this. qFlipper opens the port and closes it at once, and then opens it again.
const QUIET_FOR: u64 = 100;
/// How long a person has to answer, as in `oxiflipper-link`.
const ANSWER_WITHIN: u64 = 60_000;
const CTRL_C: u8 = 0x03;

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
    /// Take the question away.
    AskNoMore,
    /// The bytes are for a session of `oxiflipper-link` from here on, and the first of them are in [`Shell::left`]. If
    /// there can be none, say why with [`Shell::refuse_session`].
    OpenSession,
}

enum Run<R> {
    /// With the last command that was listed.
    Help {
        last: &'static str,
    },
    About(&'static Command),
    OpenSession,
    Enter(&'static str),
    Leave,
    Area(R),
}

enum Now<R> {
    Closed,
    Greets { until: u64, greeting: Greeting },
    Types,
    Asks { run: Run<R>, is_shown: bool, until: u64 },
    Runs(Run<R>),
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
    /// Ctrl+C, or Back on the device.
    is_stopping: bool,
    /// The person stopped a command, and did not let it go on yet.
    is_held: bool,
    /// The question is gone, and the display does not know it yet.
    is_withdrawn: bool,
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
            is_stopping: false,
            is_held: false,
            is_withdrawn: false,
            has_app: false,
        }
    }

    /// Someone opened the port. `now` is in milliseconds, and only goes up. `trust` is what the person said since the
    /// cable is in, or [`Trust::Yes`] when they chose never to be asked.
    pub fn open(&mut self, greeting: Greeting, trust: Trust, now: u64) {
        self.console.clear();
        self.heard.clear();
        self.keys = Keys::new();
        self.trust = trust;
        self.now = Now::Greets { until: now + QUIET_FOR, greeting };
    }

    /// The port is closed, or the device is locked. What runs stops, but a line that came before that and was not read
    /// yet is still done when it changes something: a script can send `power reboot` and leave. The lines that were
    /// typed stay for the next time.
    pub async fn close(&mut self, commands: &mut C, now: u64) {
        while let Now::Types = self.now
            && !self.heard.is_empty()
        {
            self.console.drop_output();
            self.work(commands, now).await;
            while self.acts() > Some(Effect::Reads) {
                self.console.drop_output();
                if self.work(commands, now).await != Work::Again {
                    break;
                }
            }
        }
        match mem::replace(&mut self.now, Now::Closed) {
            Now::Runs(Run::Area(run)) => commands.stop(run).await,
            Now::Asks { is_shown, .. } => self.is_withdrawn |= is_shown,
            _ => {}
        }
        self.console.clear();
        self.heard.clear();
    }

    /// Takes bytes that came, and says how many. The rest has to come again after [`Shell::work`].
    pub fn feed(&mut self, bytes: &[u8]) -> usize {
        let hears = match &self.now {
            // Nobody hears it, and it must not hold up who sends it.
            Now::Closed => return bytes.len(),
            Now::Talks => return 0,
            Now::Greets { .. } | Now::Types => return self.heard.put(bytes),
            Now::Asks { .. } => Hears::Stop,
            Now::Runs(Run::Area(run)) => C::hears(run),
            Now::Runs(_) => Hears::Stop,
        };
        if hears == Hears::All {
            return self.heard.put(bytes);
        }
        let stop = bytes.iter().rposition(|byte| *byte == CTRL_C);
        let after = stop.map_or(0, |at| at + 1);
        if stop.is_some() {
            self.is_stopping = true;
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

    /// The answer to [`Work::Ask`].
    pub fn decide(&mut self, answer: Trust) {
        self.trust = answer;
    }

    /// The strongest thing that the command that runs can do, for the display to show that someone acts.
    pub fn acts(&self) -> Option<Effect> {
        match &self.now {
            Now::Runs(Run::Area(run)) => Some(C::effect(run)),
            _ => None,
        }
    }

    /// The person pressed Back on the device. What runs stops, and nothing that does more than read starts until
    /// [`Shell::let_go_on`].
    pub fn stop(&mut self) {
        self.is_held = true;
        if let Now::Asks { .. } | Now::Runs(_) = self.now {
            self.is_stopping = true;
            self.heard.clear();
        }
    }

    pub fn let_go_on(&mut self) {
        self.is_held = false;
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
        self.is_stopping = false;
    }

    fn done_with(&mut self, red: &'static str) {
        self.console.say_text(RED);
        self.console.say_text(red);
        self.console.say_text(RESET);
        self.done();
    }

    /// Does the next thing. Call it after anything that went in, or that was taken.
    pub async fn work(&mut self, commands: &mut C, now: u64) -> Work {
        if mem::take(&mut self.is_withdrawn) {
            return Work::AskNoMore;
        }
        if let Now::Types = self.now {
            return self.read_keys(commands, now);
        }
        if !self.console.is_quiet() {
            return Work::Again;
        }
        match mem::replace(&mut self.now, Now::Closed) {
            Now::Closed => Work::Wait(None),
            Now::Types => Work::Again,
            Now::Talks => {
                self.now = Now::Talks;
                Work::Wait(None)
            }
            Now::Greets { until, greeting } => {
                if now < until {
                    self.now = Now::Greets { until, greeting };
                    return Work::Wait(Some(until));
                }
                for text in ["\r\n", greeting.drawing, "\r\n", greeting.firmware, "\r\n", HINT] {
                    self.console.say_text(text);
                }
                self.done();
                Work::Again
            }
            Now::Asks { run, is_shown, until } => self.go_on_asking(run, is_shown, until, now),
            Now::Runs(run) => self.go_on(commands, run, now).await,
        }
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
                        return if is_quiet { Work::Wait(self.keys.wakes_at()) } else { Work::Again };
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

    fn start(&mut self, commands: &mut C, now: u64) {
        let line = self.console.text();
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut arguments = Arguments::new(trim(rest));
        let Some(command) = self.console.find(Self::ALL, name) else {
            self.console.say_unknown(Self::ALL);
            return self.done();
        };
        if command.is_alone && self.has_app {
            return self.done_with("this command cannot be run while an application is open");
        }
        let run = match (command.name, command.opens) {
            ("help" | "?", _) => match arguments.word() {
                None => Run::Help { last: "" },
                Some(name) => match self.console.find(Self::ALL, name) {
                    Some(command) => Run::About(command),
                    None => return self.done_with("there is no such command"),
                },
            },
            ("start_rpc_session", _) => Run::OpenSession,
            (_, Some(inner)) => Run::Enter(inner),
            ("exit", None) if command.within == Some(EVERY) => Run::Leave,
            (_, None) => match commands.start(command, &mut arguments) {
                Ok(run) => Run::Area(run),
                Err(wrong) => {
                    let left = arguments.rest().len();
                    match wrong {
                        Wrong::Argument(name, usage) => self.console.say_usage(name, usage, left),
                        Wrong::Say(text) => self.console.say_text(text),
                    }
                    return self.done();
                }
            },
        };
        let effect = if let Run::Area(run) = &run { C::effect(run) } else { Effect::Open };
        self.now = if effect == Effect::Open {
            Now::Runs(run)
        } else if self.is_held && effect > Effect::Reads {
            return self.done_with("stopped on the Flipper");
        } else {
            match self.trust {
                Trust::Yes => Now::Runs(run),
                Trust::Asks => Now::Asks { run, is_shown: false, until: now + ANSWER_WITHIN },
                Trust::No => return self.done_with("not allowed on the Flipper"),
                Trust::Silent => return self.done_with("nobody answered on the Flipper"),
            }
        };
    }

    fn go_on_asking(&mut self, run: Run<C::Run>, is_shown: bool, until: u64, now: u64) -> Work {
        if self.is_stopping || now >= until {
            if !self.is_stopping {
                self.trust = Trust::Silent;
                self.done_with("nobody answered on the Flipper");
            } else {
                self.done();
            }
            return if is_shown { Work::AskNoMore } else { Work::Again };
        }
        match self.trust {
            Trust::Asks if is_shown => {
                self.now = Now::Asks { run, is_shown, until };
                Work::Wait(Some(until))
            }
            Trust::Asks => {
                let effect = if let Run::Area(run) = &run { C::effect(run) } else { Effect::Open };
                self.now = Now::Asks { run, is_shown: true, until };
                Work::Ask(effect)
            }
            Trust::Yes => {
                self.now = Now::Runs(run);
                Work::Again
            }
            Trust::No | Trust::Silent => {
                self.done_with("not allowed on the Flipper");
                Work::Again
            }
        }
    }

    async fn go_on(&mut self, commands: &mut C, run: Run<C::Run>, now: u64) -> Work {
        match run {
            Run::Area(run) if self.is_stopping => {
                commands.stop(run).await;
                self.done();
            }
            Run::Area(mut run) => {
                let has_news = !self.heard.is_empty() && C::hears(&run) == Hears::All;
                let until = match self.next {
                    Next::At(at) if now < at => Some(at),
                    Next::Listen => None,
                    Next::More | Next::At(_) | Next::Done => Some(now),
                };
                if until != Some(now) && !has_news {
                    self.now = Now::Runs(Run::Area(run));
                    return Work::Wait(until);
                }
                let mut page: Page<'_> = self.console.page();
                self.next = commands.next(&mut run, Around { now, heard: &mut self.heard, page: &mut page }).await;
                let length = page.len();
                if length > 0 {
                    self.console.say_page(length);
                }
                match self.next {
                    Next::Done => self.done(),
                    _ => self.now = Now::Runs(Run::Area(run)),
                }
            }
            Run::Help { .. } if self.is_stopping => self.done(),
            Run::Help { last } => {
                let (length, last) = self.console.help(Self::ALL, last);
                self.console.say_page(length);
                match last {
                    Some(last) => self.now = Now::Runs(Run::Help { last }),
                    None => self.done(),
                }
            }
            Run::About(command) => {
                for text in ["usage: ", command.name, " ", command.usage, "\r\n", command.about] {
                    self.console.say_text(text);
                }
                self.done();
            }
            Run::Enter(inner) => {
                self.console.within = Some(inner);
                self.done();
            }
            Run::Leave => {
                self.console.within = None;
                self.done();
            }
            Run::OpenSession => {
                self.now = Now::Talks;
                return Work::OpenSession;
            }
        }
        Work::Again
    }
}
