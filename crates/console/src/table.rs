// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_packed::Packing;

use crate::{Arguments, Effect, Heard, Operation, Page, pairs::PAIRS, shell::BUILT_IN};

/// What is said of a command, in the order in which a [`Command`] has it.
const PARTS: usize = 8;
/// Before the texts is how long each one is. That takes a byte, and for the last one, which can be a drawing, two.
const HEAD: usize = PARTS + 1;
const USAGE: usize = 1;
const ABOUT: usize = 2;
const WORDS: usize = 3;
const GREETING: usize = PARTS - 1;

/// A command as an area writes it down for [`commands!`](crate::commands). It is never in a program.
#[derive(Clone, Copy)]
pub struct Row {
    name: &'static str,
    usage: &'static str,
    about: &'static str,
    words: &'static [&'static str],
    is_alone: bool,
    within: &'static str,
    opens: &'static str,
    greeting: &'static str,
}

impl Row {
    /// `usage` is what goes after the name.
    pub const fn new(name: &'static str, usage: &'static str, about: &'static str) -> Self {
        Self { name, usage, about, words: &[], is_alone: false, within: "", opens: "", greeting: "" }
    }

    /// What the first argument can be, for Tab.
    pub const fn words(self, words: &'static [&'static str]) -> Self {
        Self { words, ..self }
    }

    /// It would disturb an app that is open.
    pub const fn alone(self) -> Self {
        Self { is_alone: true, ..self }
    }

    /// The inner command line that has it.
    pub const fn within(self, shell: &'static str) -> Self {
        Self { within: shell, ..self }
    }

    /// The inner command line that it opens, by what stands before its prompt, and what is said first there. It does
    /// nothing else.
    pub const fn opens(self, shell: &'static str, greeting: &'static str) -> Self {
        Self { opens: shell, greeting, ..self }
    }

    const fn texts(&self) -> [&'static str; PARTS] {
        let alone = if self.is_alone { "!" } else { "" };
        // The words are written apart, with a new line between two.
        [self.name, self.usage, self.about, "", self.within, self.opens, alone, self.greeting]
    }
}

/// The rows as a [`List`] has them, and how long they are. What has no room is only counted.
#[doc(hidden)]
pub const fn written<const LENGTH: usize>(rows: &[Row]) -> ([u8; LENGTH], usize) {
    const fn put(bytes: &mut [u8], at: usize, text: &[u8]) -> usize {
        let mut count = 0;
        while count < text.len() && at + count < bytes.len() {
            bytes[at + count] = text[count];
            count += 1;
        }
        at + text.len()
    }

    let ranks = PAIRS.ranks();
    let mut bytes = [0; LENGTH];
    let (mut start, mut number) = (0, 0);
    while number < rows.len() {
        let row = &rows[number];
        let (mut at, mut part) = (start + HEAD, 0);
        while part < PARTS {
            let before = at;
            if part == WORDS {
                let mut word = 0;
                while word < row.words.len() {
                    at = put(&mut bytes, at, if word == 0 { b"" } else { b"\n" });
                    at = put(&mut bytes, at, row.words[word].as_bytes());
                    word += 1;
                }
            } else if matches!(part, USAGE | ABOUT | GREETING) {
                at = put(&mut bytes, at, Packing::of(row.texts()[part], &PAIRS, &ranks).codes());
            } else {
                at = put(&mut bytes, at, row.texts()[part].as_bytes());
            }
            let length = at - before;
            assert!(length <= u8::MAX as usize || part == GREETING, "a text of a command is too long");
            if start + PARTS < LENGTH {
                bytes[start + part] = length as u8;
                bytes[start + PARTS] = (length >> 8) as u8;
            }
            part += 1;
        }
        start = at;
        number += 1;
    }
    (bytes, start)
}

/// The commands of an area, each a [`Row`], as a [`List`].
#[macro_export]
macro_rules! commands {
    ($($row:expr),* $(,)?) => {{
        const ROWS: &[$crate::Row] = &[$($row),*];
        const WRITTEN: ([u8; $crate::written::<0>(ROWS).1], usize) = $crate::written(ROWS);
        $crate::List::These(&WRITTEN.0)
    }};
}

/// What a person reads about a command, in pairs of letters. [`Page::packed`] reads it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Packed(pub &'static [u8]);

/// What a person reads about a command, and when it can run: see [`Row`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Command(&'static [u8]);

impl Command {
    fn part(self, number: usize) -> &'static [u8] {
        let (head, texts) = self.0.split_at(HEAD);
        let text = &texts[ends_after(&head[..number])..];
        // The last one goes to the end.
        let length = if number == GREETING { text.len() } else { head[number].into() };
        &text[..length]
    }

    fn text(self, number: usize) -> &'static str {
        str::from_utf8(self.part(number)).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        self.text(0)
    }

    pub(crate) fn usage(self) -> Packed {
        Packed(self.part(USAGE))
    }

    pub(crate) fn about(self) -> Packed {
        Packed(self.part(ABOUT))
    }

    /// Each in a line.
    pub(crate) fn words(self) -> &'static str {
        self.text(WORDS)
    }

    pub fn within(self) -> &'static str {
        self.text(4)
    }

    /// The inner command line that it opens, and what is said first there. Both are empty when it opens none.
    pub(crate) fn opens(self) -> (&'static str, Packed) {
        (self.text(5), Packed(self.part(GREETING)))
    }

    pub(crate) fn is_alone(self) -> bool {
        !self.part(6).is_empty()
    }
}

fn ends_after(lengths: &[u8]) -> usize {
    lengths.iter().map(|length| usize::from(*length)).sum()
}

/// The commands of one area, or of two.
#[derive(Debug)]
pub enum List {
    /// What [`commands!`](crate::commands) makes.
    These(&'static [u8]),
    Both(&'static List, &'static List),
}

impl List {
    /// The same commands with those that are in every command line.
    pub const fn with_ours(&'static self) -> Self {
        Self::Both(&BUILT_IN, self)
    }

    /// Whether there is a command with this name, wherever it can be typed.
    pub fn knows(&self, name: &str) -> bool {
        let mut knows = false;
        self.each(&mut |command| knows |= command.name() == name);
        knows
    }

    /// Calls `each` with every command, in no order that means something.
    pub(crate) fn each(&self, each: &mut dyn FnMut(Command)) {
        match self {
            Self::These(rows) => {
                let mut rows = *rows;
                while !rows.is_empty() {
                    let (row, rest) = rows.split_at(HEAD + ends_after(&rows[..PARTS]) + usize::from(rows[PARTS]) * 256);
                    each(Command(row));
                    rows = rest;
                }
            }
            Self::Both(first, second) => {
                first.each(each);
                second.each(each);
            }
        }
    }

    /// The first by name, after this one, that is `wanted`.
    pub(crate) fn after(&self, name: &str, wanted: &dyn Fn(Command) -> bool) -> Option<Command> {
        let mut found: Option<(&str, Command)> = None;
        self.each(&mut |command| {
            let here = command.name();
            if here > name && found.is_none_or(|(found, _)| here < found) && wanted(command) {
                found = Some((here, command));
            }
        });
        found.map(|(_, command)| command)
    }

    /// Whether this command is one of them.
    pub fn has(&self, one: Command) -> bool {
        let mut has = false;
        self.each(&mut |command| has |= command == one);
        has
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
    /// There is no such command.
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
    fn takes(command: Command, _arguments: Arguments<'_>) -> bool {
        Self::LIST.has(command)
    }

    /// Reads the arguments. Nothing happens before the first [`Commands::next`], because it may not be allowed. A command
    /// that opens a command line does so when this has nothing against it, and never runs.
    ///
    /// It can wait for the code of the command, and be dropped there. Then nothing began.
    async fn start(&mut self, command: Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong>;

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

    fn takes(command: Command, arguments: Arguments<'_>) -> bool {
        A::takes(command, arguments) || B::takes(command, arguments)
    }

    async fn start(&mut self, command: Command, arguments: &mut Arguments<'_>) -> Result<Self::Run, Wrong> {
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
