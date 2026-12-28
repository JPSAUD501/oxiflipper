// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows of itself: its log, its memory and its tasks.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Key, List, Name, Page as Reader, Picture, Reading, Row, Scroll, Text,
    Touch, View, leap, step, within,
};
use oxiflipper_ports::bench::{self, Holder, Level, LogLine};
use oxiflipper_protocol::oxi::{
    JobFound, LogReadResult, MemoryReadResult, MemoryReadResultPiece, RegistersReadResult, RegistersReadResultRegister,
    TasksReadResult, TasksReadResultTask,
};
use oxiflipper_ui::{
    Around, Both, Change, Choice, Shown, Sight, Stays,
    settings::{LogLevel, TrackMemory},
    words::common,
};

use crate::{
    Give, Options, Place, Screen, What,
    lines::Lines,
    page::{MOVED, Page, STAY, Then, fill, message, percent, size, turn, turned},
    work::Found,
};

pub(crate) const LOG: Both = Both("Log", "Registro");
pub(crate) const SEE_IT: Both = Both("See it here", "Ver aqui");
pub(crate) const MEMORY: Both = Both("Memory", "Memória");
pub(crate) const TRACK: Both = Both("Track use", "Medir uso");
pub(crate) const REGISTERS: Both = Both("Registers", "Registros");
pub(crate) const TASKS: Both = Both("Tasks", "Tarefas");

/// The settings of the log.
#[derive(Stays)]
pub(crate) struct Log {
    selected: usize,
    /// Who has its pins now.
    user: Option<Holder>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogRow {
    Level,
    Pins,
    User,
    Speed,
    Colors,
    Time,
    See,
}

impl Log {
    pub fn new(row: usize) -> Self {
        Self { selected: row, user: None }
    }

    fn rows(&self) -> impl Iterator<Item = LogRow> + use<> {
        let has_user = self.user.is_some();
        use LogRow::*;
        [Level, Pins, User, Speed, Colors, Time, See].into_iter().filter(move |row| *row != User || has_user)
    }

    fn row_at(&self, at: usize) -> LogRow {
        self.rows().nth(at).unwrap_or(LogRow::See)
    }
}

impl Page for Log {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let change = Action::press(sight.say(common::CHANGE));
        let log = &sight.settings.log;
        let choice =
            |name: Both, now: Both| Row::new(sight.say(name), change).detail(Detail::Choice(sight.say(now).into()));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match self.row_at(at) {
                LogRow::Level => choice(Both("Level", "Nível"), log.level.words()),
                LogRow::Pins => choice(Both("Pins", "Pinos"), log.pins.words()),
                LogRow::User => {
                    let user = self.user.as_ref().map_or("", Text::as_str);
                    Row::fact(sight.say(Both("Used by", "Em uso por")), Name(user))
                }
                LogRow::Speed => choice(Both("Speed", "Velocidade"), log.speed.words()),
                LogRow::Colors => {
                    Row::new(sight.say(Both("Colors", "Cores")), change).detail(Detail::Switch(log.colors))
                }
                LogRow::Time => choice(Both("Time", "Hora"), log.time.words()),
                LogRow::See => Row::new(sight.say(SEE_IT), Action::press(sight.say(common::OPEN))).detail(Detail::More),
            });
        };
        let list = List { count: self.rows().count(), selected: self.selected, row: &row, empty: None };
        to.view("log", &View::new(sight.say(LOG), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        let log = &mut around.change_device().log;
        match (self.row_at(self.selected), turned(touch, is_ok)) {
            (LogRow::Level, Some(by)) => turn(&mut log.level, by),
            (LogRow::Pins, Some(by)) => turn(&mut log.pins, by),
            (LogRow::Speed, Some(by)) => turn(&mut log.speed, by),
            (LogRow::Colors, Some(_)) => log.colors = !log.colors,
            (LogRow::Time, Some(by)) => turn(&mut log.time, by),
            (LogRow::See, _) if is_ok => return Then::To(Place::Live),
            _ => self.selected = step(self.selected, self.rows().count(), touch),
        }
        MOVED
    }

    fn what(&self) -> Option<What> {
        Some(What::LogPins)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::LogPins(user) = found else { return Change::Stay };
        let (before, row) = (self.user.is_some(), self.row_at(self.selected));
        self.user = user;
        // The person stays on the row where they are.
        if let Some(at) = self.rows().position(|one| one == row) {
            self.selected = at;
        }
        if before == self.user.is_some() { Change::Stay } else { Change::Moved }
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// The log itself, as its lines come.
#[derive(Stays)]
pub(crate) struct Live {
    lines: Lines<2560>,
    scroll: Scroll,
    /// Where the work begins.
    after: u32,
    last: u32,
    lost: u32,
    level: Option<Level>,
    is_paused: bool,
    /// A program reads it. It gets what fits in one answer, and asks for what comes after that.
    is_asked: bool,
}

impl Live {
    pub fn new() -> Self {
        let (lines, scroll) = (Lines::default(), Scroll::end());
        Self { lines, scroll, after: 0, last: 0, lost: 0, level: None, is_paused: false, is_asked: false }
    }

    pub fn read(after: u32, level: Option<Level>) -> Self {
        Self { after, last: after, level, is_asked: true, ..Self::new() }
    }

    fn hear(&mut self, line: &LogLine, lost: Both, language: oxiflipper_ui::Language) {
        // What was lost before the first one that is still kept is no news.
        let missing = line.number.saturating_sub(self.last).saturating_sub(1);
        if missing > 0 {
            self.lost = self.lost.saturating_add(missing);
            if self.last > 0 {
                self.lines.push(fill::<64>(lost.of(language), &[&missing]).as_str());
            }
        }
        self.last = line.number;
        if self.level.is_some_and(|level| line.level > level) {
            return;
        }
        let level = match line.level {
            Level::Error => 'E',
            Level::Warning => 'W',
            Level::Info => 'I',
            Level::Debug => 'D',
            Level::Trace => 'T',
        };
        let (seconds, rest) = (line.at / 1000, line.at % 1000);
        let text = format_args!("{seconds}.{rest:03} {level} {}: {}", line.tag.as_str(), line.text.as_str());
        // A line end in it would look like the start of another one.
        let mut whole = Text::<LINE>::default();
        for letter in Text::<LINE>::from_format(text).as_str().chars() {
            whole.push(if letter.is_control() { ' ' } else { letter });
        }
        self.lines.push(whole.as_str());
    }
}

/// The longest line, and how much of them one answer to a program has, in bytes.
const LINE: usize = 160;
const ANSWER: usize = 896;

const LOST: Both = Both("[{} lines lost]", "[{} linhas perdidas]");

impl Page for Live {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let words = if self.is_paused { Both("Go on", "Continuar") } else { Both("Pause", "Pausar") };
        let body: Text<48>;
        let content = if self.lines.is_empty() {
            let level = match sight.settings.log.level {
                LogLevel::Default => LogLevel::Info,
                level => level,
            };
            body = fill(sight.say(Both("The level is {}", "O nível é {}")), &[&sight.say(level.words())]);
            Content::Message(message(Picture::Dolphin, sight.say(Both("Nothing yet", "Nada ainda")), body.as_str()))
        } else {
            let page = Reader::of(Reading::Columns(self.lines.as_str().trim_end_matches('\n')), &self.scroll);
            Content::Page(Reader { before: self.lines.gone(), ..page })
        };
        let action = Some(Action::press(sight.say(words)));
        to.view("log.live", &View { action, ..View::new(sight.say(LOG), content) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if is_ok {
            self.is_paused = !self.is_paused;
            self.after = self.last;
            return Then::Here(Change::Keys);
        }
        self.scroll.touch(touch);
        STAY
    }

    fn what(&self) -> Option<What> {
        (!self.is_paused).then_some(What::Log { after: self.after, level: self.level })
    }

    fn found(&mut self, found: Found, around: &mut Around<'_, '_, Options>) -> Change {
        // It begins from the same line again after something was over it.
        if let Found::Line(line) = found
            && line.number > self.last
            && !(self.is_asked && self.lines.as_str().len() + LINE > ANSWER)
        {
            let was_empty = self.lines.is_empty();
            self.hear(&line, LOST, around.settings().language);
            if was_empty {
                return Change::Keys;
            }
        }
        Change::Stay
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::LogRead(LogReadResult { lines: self.lines.as_str(), last: self.last, lost: self.lost })
    }
}

/// How much there is, and what is counted. For a program it has the registers and the pieces as well.
#[derive(Stays)]
pub(crate) struct Memory {
    now: Option<bench::Memory>,
    selected: usize,
    pieces: [MemoryReadResultPiece; Self::PIECES],
    count: usize,
}

impl Memory {
    const PIECES: usize = 32;
    const FACTS: usize = 5;

    pub fn new(row: usize) -> Self {
        let pieces = [MemoryReadResultPiece::default(); Self::PIECES];
        Self { now: None, selected: row.min(Self::FACTS), pieces, count: 0 }
    }
}

impl Page for Memory {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let change = Action::press(sight.say(common::CHANGE));
        let now = self.now.as_ref();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            type Part = fn(&bench::Memory) -> u32;
            const FACTS: [(Both, Part); Memory::FACTS] = [
                (Both("Free", "Livre"), |memory| memory.free),
                (Both("Total", "Total"), |memory| memory.total),
                (Both("Least free", "Mínimo"), |memory| memory.least),
                (Both("Largest part", "Maior parte"), |memory| memory.largest),
                (Both("For apps", "Para apps"), |memory| memory.apps),
            ];
            let Some((words, part)) = FACTS.get(at) else {
                let track = sight.settings.system.track_memory.words();
                return show(Row::new(sight.say(TRACK), change).detail(Detail::Choice(sight.say(track).into())));
            };
            let value = now.map(|now| size(part(now), sight.language())).unwrap_or_default();
            show(Row::fact(sight.say(*words), "").detail(Detail::News(value.as_str().into())));
        };
        let list = List { count: Self::FACTS + 1, selected: self.selected, row: &row, empty: None };
        to.view("memory", &View::new(sight.say(MEMORY), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        match turned(touch, is_ok) {
            Some(by) if self.selected == Self::FACTS => {
                let track = &mut around.change_device().system.track_memory;
                if *track == TrackMemory::None {
                    return Then::To(Place::Track);
                }
                turn(track, by);
            }
            _ => self.selected = step(self.selected, Self::FACTS + 1, touch),
        }
        MOVED
    }

    fn what(&self) -> Option<What> {
        Some(What::Memory)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        match found {
            Found::Memory(now) => (self.now, self.count) = (Some(now), 0),
            Found::Piece(at, bench::Piece { address, size }) => {
                if let Some(piece) = self.pieces.get_mut(at) {
                    *piece = MemoryReadResultPiece { address, bytes: size };
                    self.count = at + 1;
                }
            }
            _ => {}
        }
        Change::Stay
    }

    fn told(&self) -> JobFound<'_> {
        let bench::Memory { free, total, least, largest, apps } = self.now.unwrap_or_default();
        JobFound::MemoryRead(MemoryReadResult { free, total, least, largest, apps, pieces: &self.pieces[..self.count] })
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// What a port said of the device, as the answer to a program wants it.
struct OfDevice<T>(T);

// The names in it are those of the [`Inside`](bench::Inside), which is in the program that never goes.
impl Stays for OfDevice<[TasksReadResultTask<'static>; Tasks::MOST]> {}
impl Stays for OfDevice<[RegistersReadResultRegister<'static>; Registers::MOST]> {}

/// All of them, and one of them when the person opened it.
#[derive(Stays)]
pub(crate) struct Tasks {
    tasks: OfDevice<[TasksReadResultTask<'static>; Self::MOST]>,
    count: usize,
    /// In tenths of a percent.
    idle: u16,
    selected: usize,
    open: Option<Scroll>,
    /// Where the answer to a program begins.
    first: usize,
}

impl Tasks {
    const MOST: usize = 48;

    pub fn new(row: usize) -> Self {
        let tasks = OfDevice([TasksReadResultTask::default(); Self::MOST]);
        Self { tasks, count: 0, idle: 0, selected: row, open: None, first: 0 }
    }

    pub fn from(first: u32) -> Self {
        Self { first: first as usize, ..Self::new(0) }
    }

    /// The last row is for when nothing runs.
    fn rows(&self) -> usize {
        self.count + usize::from(self.count > 0)
    }

    fn show_one(
        &self,
        task: &TasksReadResultTask<'_>,
        scroll: &Scroll,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let language = sight.language();
        let processor = percent(task.processor as u16, language);
        let stack = Text::<32>::from_format(format_args!(
            "{} / {}",
            size(task.stack_used, language).as_str(),
            size(task.stack, language).as_str()
        ));
        let priority = Text::<8>::from_format(format_args!("{}", task.priority));
        let memory = size(task.memory, language);
        let state = if task.waits_for.is_empty() { Both("Runs", "Rodando") } else { Both("Waits", "Esperando") };
        let facts = [
            Fact::new(sight.say(Both("Processor", "Processador")), processor.as_str()),
            Fact::new(sight.say(Both("State", "Estado")), sight.say(state)),
            Fact::new(sight.say(Both("Waits for", "Espera por")), task.waits_for),
            Fact::new(sight.say(Both("Priority", "Prioridade")), priority.as_str()),
            Fact::new(sight.say(Both("Stack", "Pilha")), stack.as_str()),
            Fact::new(sight.say(MEMORY), memory.as_str()),
        ];
        // What there is nothing to say about has no line.
        let has = [true, true, !task.waits_for.is_empty(), true, true, task.memory > 0];
        let mut shown = facts;
        let mut count = 0;
        for (fact, _) in facts.into_iter().zip(has).filter(|(_, has)| *has) {
            shown[count] = fact;
            count += 1;
        }
        let details = Details { facts: &shown[..count], scroll };
        to.view("task", &View::new(Name(task.name), Content::Details(details)));
    }
}

impl Page for Tasks {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let (Some(scroll), Some(task)) = (&self.open, self.tasks.0[..self.count].get(self.selected)) {
            return self.show_one(task, scroll, to, sight);
        }
        let language = sight.language();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let details = Action::press(sight.say(common::DETAILS));
            match self.tasks.0[..self.count].get(at) {
                Some(task) => {
                    let part = percent(task.processor as u16, language);
                    show(Row::new(Name(task.name), details).detail(Detail::News(part.as_str().into())));
                }
                None => {
                    let part = percent(self.idle, language);
                    let row = Row::fact(sight.say(Both("Idle", "Ocioso")), "");
                    show(row.detail(Detail::News(part.as_str().into())));
                }
            }
        };
        let title = Text::<32>::from_format(format_args!(
            "{} {}",
            sight.say(TASKS),
            percent(1000_u16.saturating_sub(self.idle), language).as_str()
        ));
        let title = if self.count == 0 { sight.say(TASKS) } else { title.as_str() };
        let content = if self.count == 0 {
            Content::Loading(sight.say(Both("Counting the tasks", "Contando as tarefas")))
        } else {
            Content::List(List { count: self.rows(), selected: self.selected, row: &row, empty: None })
        };
        to.view("tasks", &View::new(title, content));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        match &self.open {
            Some(_) if touch == Touch::Press(Key::Back) => {
                self.open = None;
                return Then::Here(Change::Returned);
            }
            Some(scroll) => {
                scroll.touch(touch);
                return STAY;
            }
            None => {}
        }
        if is_ok && self.selected < self.count {
            self.open = Some(Scroll::default());
            return Then::Here(Change::Opened);
        }
        self.selected = leap(self.selected, self.rows(), touch);
        MOVED
    }

    fn takes_back(&self) -> bool {
        self.open.is_some()
    }

    fn what(&self) -> Option<What> {
        Some(What::Tasks)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        match found {
            Found::Task(at, task) => {
                let bench::Task { name, waits_for, priority, stack_used, stack, memory, processor } = task;
                if let Some(place) = self.tasks.0.get_mut(at) {
                    let (memory, processor) = (memory.unwrap_or(0), processor.into());
                    *place = TasksReadResultTask { name, waits_for, priority, stack_used, stack, memory, processor };
                }
                Change::Stay
            }
            Found::Tasks { count, idle } => {
                let is_first = self.count == 0;
                (self.count, self.idle) = (count.min(Self::MOST), idle);
                let selected = within(self.selected, self.rows());
                let is_other = selected != self.selected;
                self.selected = selected;
                if is_other || is_first { Change::Moved } else { Change::Stay }
            }
            _ => Change::Stay,
        }
    }

    fn told(&self) -> JobFound<'_> {
        let tasks = self.tasks.0[..self.count].get(self.first..).unwrap_or_default();
        JobFound::TasksRead(TasksReadResult { tasks, idle: self.idle.into(), count: self.count as u32 })
    }

    fn row(&self) -> Option<usize> {
        Some(self.selected)
    }
}

/// The registers of the chips of the battery, for a program. A person has them as numbers with a meaning in
/// `settings.battery.details`.
#[derive(Stays)]
pub(crate) struct Registers {
    registers: OfDevice<[RegistersReadResultRegister<'static>; Self::MOST]>,
    count: usize,
    scroll: Scroll,
    /// Where the answer to a program begins.
    first: usize,
}

impl Registers {
    const MOST: usize = 40;

    pub fn new() -> Self {
        let registers = OfDevice([RegistersReadResultRegister::default(); Self::MOST]);
        Self { registers, count: 0, scroll: Scroll::default(), first: 0 }
    }

    pub fn from(first: u32) -> Self {
        Self { first: first as usize, ..Self::new() }
    }
}

impl Page for Registers {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let mut facts = [Fact::new("", ""); Self::MOST];
        let values = self.registers.0.map(|register| Text::<8>::from_format(format_args!("{:04X}", register.value)));
        for ((fact, register), value) in facts.iter_mut().zip(&self.registers.0).zip(&values) {
            *fact = Fact::new(register.name, value.as_str());
        }
        let title = sight.say(REGISTERS);
        let content = if self.count == 0 {
            Content::Loading(sight.say(Both("Reading them", "Lendo os registros")))
        } else {
            Content::Details(Details { facts: &facts[..self.count], scroll: &self.scroll })
        };
        to.view("registers", &View::new(title, content));
    }

    fn touch(&mut self, touch: Touch, _: bool, _: &mut Around<'_, '_, Options>) -> Then {
        self.scroll.touch(touch);
        STAY
    }

    fn what(&self) -> Option<What> {
        Some(What::Registers)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        if let Found::Register(at, bench::Register { chip, name, address, value }) = found
            && let Some(place) = self.registers.0.get_mut(at)
        {
            *place = RegistersReadResultRegister { chip, name, address, value };
            self.count = self.count.max(at + 1);
        }
        Change::Stay
    }

    fn told(&self) -> JobFound<'_> {
        let registers = self.registers.0[..self.count].get(self.first..).unwrap_or_default();
        JobFound::RegistersRead(RegistersReadResult { registers, count: self.count as u32 })
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    give("", Place::Log, Screen::Log(Log::new(0)));
    let user = Some(Holder::of("GPS"));
    give("pins-in-use", Place::Log, Screen::Log(Log { selected: 1, user }));

    let line = |number, at, level, tag, text| LogLine { number, at, level, tag: Text::of(tag), text: Text::of(text) };
    let live = |lines: &[LogLine]| {
        let mut live = Live::new();
        lines.iter().for_each(|line| live.hear(line, LOST, oxiflipper_ui::Language::English));
        live
    };
    let lines = [
        line(1, 412, Level::Info, "power", "gauge says 84 %"),
        line(2, 731, Level::Info, "card", "32 GB, FAT32"),
        line(15, 9_214, Level::Warning, "usb", "no computer"),
        line(16, 12_502, Level::Error, "infrared", "One was lost"),
    ];
    give("", Place::Live, Screen::Live(live(&lines)));
    give("paused", Place::Live, Screen::Live(Live { is_paused: true, ..live(&lines) }));
    give("empty", Place::Live, Screen::Live(live(&[])));

    let now = bench::Memory { free: 98_304, total: 196_608, least: 70_800, largest: 65_536, apps: 81_920 };
    give("", Place::Memory, Screen::Memory(Memory { now: Some(now), ..Memory::new(0) }));
    give("on-what-it-tracks", Place::Memory, Screen::Memory(Memory { now: Some(now), ..Memory::new(5) }));

    let tasks = |open: Option<Scroll>| {
        let mut tasks = Tasks::new(0);
        let made = [("display", "a frame", 42), ("keys", "a key", 3), ("radio", "", 81), ("storage", "the card", 0)];
        for (place, (name, waits_for, processor)) in tasks.tasks.0.iter_mut().zip(made) {
            let (priority, stack_used, stack, memory) = (3, 1_720, 4_096, 0);
            *place = TasksReadResultTask { name, waits_for, priority, stack_used, stack, memory, processor };
        }
        Tasks { count: made.len(), idle: 874, open, ..tasks }
    };
    give("", Place::Tasks, Screen::Tasks(tasks(None)));
    give("", Place::Tasks, Screen::Tasks(tasks(Some(Scroll::default()))));
    give("reading", Place::Tasks, Screen::Tasks(Tasks::new(0)));
    let mut registers = Registers::new();
    for (place, name) in registers.registers.0.iter_mut().zip(["REG00", "REG01", "Control", "Flags"]) {
        *place = RegistersReadResultRegister { chip: "charger", name, address: 0, value: 0x3F };
    }
    registers.count = 4;
    give("", Place::Registers, Screen::Registers(registers));
}
