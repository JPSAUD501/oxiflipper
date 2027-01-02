// SPDX-License-Identifier: GPL-3.0-only

use crate::{Arguments, Effect, Heard, Operation, Page};

/// What a person reads about a command, and when it can run.
#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub name: &'static str,
    /// What goes after the name.
    pub usage: &'static str,
    pub about: &'static str,
    /// What the first argument can be, for Tab.
    pub words: &'static [&'static str],
    /// It would disturb an app that is open.
    pub is_alone: bool,
    /// The inner command line that has it.
    pub within: Option<&'static str>,
    /// The inner command line that it opens, and what is said first there. It does nothing else.
    pub opens: Option<(&'static str, &'static str)>,
}

impl Command {
    pub const fn new(name: &'static str, usage: &'static str, about: &'static str) -> Self {
        Self { name, usage, about, words: &[], is_alone: false, within: None, opens: None }
    }

    pub const fn words(self, words: &'static [&'static str]) -> Self {
        Self { words, ..self }
    }

    pub const fn alone(self) -> Self {
        Self { is_alone: true, ..self }
    }

    pub const fn within(self, shell: &'static str) -> Self {
        Self { within: Some(shell), ..self }
    }

    /// The name of the inner command line is what stands before its prompt.
    pub const fn opens(self, shell: &'static str, greeting: &'static str) -> Self {
        Self { opens: Some((shell, greeting)), ..self }
    }
}

/// The commands of one area, or of two.
#[derive(Debug)]
pub enum List {
    These(&'static [Command]),
    Both(&'static List, &'static List),
    /// Commands that nobody knows before they are typed, such as the apps on the card. `help` shows this one in the place
    /// of all of them, after the others, so its name is in the shape of `<app>` and what it is about says where they are.
    ///
    /// It starts when no other command has the name that was typed, and its arguments begin with that name. There is one
    /// of these at most.
    ByName(Command),
}

impl List {
    /// Calls `each` with every command, in no order that means something.
    pub(crate) fn each(&'static self, each: &mut dyn FnMut(&'static Command)) {
        match self {
            Self::These(commands) => commands.iter().for_each(each),
            Self::Both(first, second) => {
                first.each(each);
                second.each(each);
            }
            Self::ByName(_) => {}
        }
    }

    /// The one for a name that no command has.
    pub(crate) fn by_name(&'static self) -> Option<&'static Command> {
        match self {
            Self::These(_) => None,
            Self::Both(first, second) => first.by_name().or_else(|| second.by_name()),
            Self::ByName(command) => Some(command),
        }
    }

    /// The first by name, after this one, that is `wanted`.
    pub(crate) fn after(
        &'static self,
        name: &str,
        wanted: &dyn Fn(&'static Command) -> bool,
    ) -> Option<&'static Command> {
        let mut found: Option<&'static Command> = None;
        self.each(&mut |command| {
            if command.name > name && found.is_none_or(|found| command.name < found.name) && wanted(command) {
                found = Some(command);
            }
        });
        found
    }

    /// Whether this command is one of them.
    pub fn has(&self, one: &Command) -> bool {
        let is_it = |it: &Command| (it.name, it.within) == (one.name, one.within);
        match self {
            Self::These(commands) => commands.iter().any(is_it),
            Self::ByName(command) => is_it(command),
            Self::Both(first, second) => first.has(one) || second.has(one),
        }
    }
}

/// Why a command did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// What is left of the arguments is not what this command takes: its name, with the word that chose what it does,
    /// and what goes after that.
    Argument(&'static str, &'static str),
    /// A text for the person, such as all that the command can do.
    Say(&'static str),
    /// The first argument is the name of no command. Only for [`List::ByName`].
    Unknown,
}

/// What a command wants after a piece of its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// To go on at once.
    More,
    /// To go on at this time, or when something was typed for it.
    At(u64),
    /// To go on when something was typed for it.
    Listen,
    Done,
    /// It is done, and what it turned on stays on for the next command. The display shows that, and it ends with
    /// [`Commands::release`].
    Keeps,
    /// Nothing has the name that was typed, and the page has that name and nothing else. Only for [`List::ByName`].
    Unknown,
}

/// What happens with what is typed while a command runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    /// Ctrl+C stops it. The rest waits for the prompt, so a script can send several lines at once. Once more waits than
    /// there is room for, Ctrl+C has to wait too, so this is only for work that comes to its end by itself.
    Stop,
    /// Ctrl+C stops it, always, and the rest is lost. For what waits for time or for the world.
    OnlyStop,
    /// It gets every byte, Ctrl+C too.
    All,
}

/// What ends a command that is not over yet. Ctrl+C, Back and a port that closes all go by this, and by nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// Any of the three. For what only reads, for what sends, and for what goes on until somebody stops it.
    WithPort,
    /// Ctrl+C and Back. A program can send it and leave, and it is done all the same.
    WhenTold,
    /// Nothing, because half of it is worse than all of it.
    ByItself,
}

impl Ends {
    pub const fn of(effect: Effect, hears: Hears) -> Self {
        match (effect, hears) {
            (Effect::Critical, _) => Self::ByItself,
            (Effect::Changes | Effect::Replaces, Hears::Stop) => Self::WhenTold,
            (Effect::Changes | Effect::Replaces, Hears::OnlyStop | Hears::All)
            | (Effect::Open | Effect::Reads | Effect::Listens | Effect::Sends | Effect::WritesTag, _) => Self::WithPort,
        }
    }
}

/// What a command has while it does a piece of its work.
pub struct Around<'a, 'p> {
    /// In milliseconds, from any start.
    pub now: u64,
    pub heard: &'a mut Heard,
    /// Empty, and as large as [`crate::LONGEST_LINE`].
    pub page: &'a mut Page<'p>,
}

/// The commands of an area.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Commands {
    /// A command with its arguments read, and how far it is.
    type Run;

    const LIST: &'static List;

    /// Whether this is one for it. Two areas can have a command together, and then the first says which lines are its own.
    fn takes(command: &Command, _arguments: Arguments<'_>) -> bool {
        Self::LIST.has(command)
    }

    /// Reads the arguments. Nothing happens before the first [`Commands::next`], because it may not be allowed. A command
    /// that opens a command line does so when this has nothing against it, and never runs.
    ///
    /// It can wait for the code of the command, and be dropped there. Then nothing began.
    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong>;

    /// A line of the main command line with a name that is in no list, for commands that come and go while the device is
    /// on. None is that it is not known here either.
    fn other(&mut self, _name: &str, _rest: &str) -> Option<Self::Run> {
        None
    }

    fn effect(run: &Self::Run) -> Effect;

    /// What the person is asked for on the display each time, whatever they allowed before.
    fn needs_yes(_: &Self::Run) -> Option<Operation> {
        None
    }

    fn hears(_: &Self::Run) -> Hears {
        Hears::Stop
    }

    /// Only a command that still waits for a yes has another answer than this one.
    fn ends(run: &Self::Run) -> Ends {
        Ends::of(Self::effect(run), Self::hears(run))
    }

    /// Does a short piece. It can wait for the card or for a chip, and never for time or for a person.
    ///
    /// It can be dropped where it waits. The run is then as it was left there, and [`Commands::stop`] comes next. For one
    /// that ends [by itself](Ends::ByItself) this is called again instead, and has to do the same piece once more.
    async fn next(&mut self, run: &mut Self::Run, around: Around<'_, '_>) -> Next;

    /// It was stopped, or nobody is there to read. What it turned on goes off here, and what it opened is closed. When this
    /// is dropped where it waits, it is called again.
    async fn stop(&mut self, _: &mut Self::Run) {}

    /// Nothing runs and nothing is typed. What is only there in case the next command needs it can go, now or when this is
    /// called at the time that it gives.
    fn rest(&mut self, _now: u64) -> Option<u64> {
        None
    }

    /// What a command left on with [`Next::Keeps`] goes off, and what is there for the next one goes: Back was pressed, the
    /// inner command line is left, a session begins, or nobody is there. The next command does the same by itself, unless it
    /// needs what is on.
    async fn release(&mut self) {}

    /// Nobody is there any more, so what stays from one command to the next goes off too, such as the level of a pin. While
    /// it is on, whoever has it shows that on the display, and Back ends it there. When this is dropped where it waits, it
    /// is called again.
    async fn leave(&mut self) {}
}

/// What runs, when two areas are joined.
pub enum Either<A, B> {
    First(A),
    Second(B),
}

impl<A: Commands, B: Commands> Commands for (A, B) {
    type Run = Either<A::Run, B::Run>;

    const LIST: &'static List = &List::Both(A::LIST, B::LIST);

    fn takes(command: &Command, arguments: Arguments<'_>) -> bool {
        A::takes(command, arguments) || B::takes(command, arguments)
    }

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong> {
        if A::takes(command, *arguments) {
            self.0.start(command, arguments).await.map(Either::First)
        } else {
            self.1.start(command, arguments).await.map(Either::Second)
        }
    }

    fn other(&mut self, name: &str, rest: &str) -> Option<Self::Run> {
        let first = self.0.other(name, rest).map(Either::First);
        first.or_else(|| self.1.other(name, rest).map(Either::Second))
    }

    fn effect(run: &Self::Run) -> Effect {
        match run {
            Either::First(run) => A::effect(run),
            Either::Second(run) => B::effect(run),
        }
    }

    fn needs_yes(run: &Self::Run) -> Option<Operation> {
        match run {
            Either::First(run) => A::needs_yes(run),
            Either::Second(run) => B::needs_yes(run),
        }
    }

    fn hears(run: &Self::Run) -> Hears {
        match run {
            Either::First(run) => A::hears(run),
            Either::Second(run) => B::hears(run),
        }
    }

    fn ends(run: &Self::Run) -> Ends {
        match run {
            Either::First(run) => A::ends(run),
            Either::Second(run) => B::ends(run),
        }
    }

    async fn next(&mut self, run: &mut Self::Run, around: Around<'_, '_>) -> Next {
        match run {
            Either::First(run) => self.0.next(run, around).await,
            Either::Second(run) => self.1.next(run, around).await,
        }
    }

    async fn stop(&mut self, run: &mut Self::Run) {
        match run {
            Either::First(run) => self.0.stop(run).await,
            Either::Second(run) => self.1.stop(run).await,
        }
    }

    fn rest(&mut self, now: u64) -> Option<u64> {
        let first = self.0.rest(now);
        sooner(first, self.1.rest(now))
    }

    async fn release(&mut self) {
        self.0.release().await;
        self.1.release().await;
    }

    async fn leave(&mut self) {
        self.0.leave().await;
        self.1.leave().await;
    }
}

/// The first of two times, of which there may be none.
pub(crate) fn sooner(one: Option<u64>, other: Option<u64>) -> Option<u64> {
    one.into_iter().chain(other).min()
}
