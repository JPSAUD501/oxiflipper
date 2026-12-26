// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hid::{Key, Lamps, Report};
use oxiflipper_stays::Stays;

use crate::command::{Chord, Code, Command, Fault, Press, Text, Way, is_space};
use crate::hands::{Hands, Pose};
use crate::reader::{Piece, Reader};
use crate::{Layout, Place};

/// How long a computer needs before it listens to a new keyboard. Momentum waits as long.
const SETTLING_MS: u64 = 1500;

/// How much one call of [`Run::next`] does at most, so that it never takes long.
const MOST_ROUNDS: u32 = 64;

const PART: usize = 128;

/// Carries out a script.
///
/// Call [`Run::next`] again and again, and do what it says. All times are milliseconds of one clock that never goes back.
#[derive(Stays)]
pub struct Run {
    layout: Layout,
    file: File,
    reader: Reader,
    hands: Hands,
    /// What `HOLD` holds.
    held: Pose,
    computer: Computer,
    lamps: Option<Lamps>,
    has_lit_num_lock: bool,
    /// It was put out for a pause, and the text needs it.
    wants_num_lock: bool,
    delays: Delays,
    task: Task,
    /// The command that is being carried out.
    place: Place,
    last: Option<Last>,
    repeats: u32,
    /// Where to read on after a text was typed again.
    way_back: Option<Place>,
    gap: Gap,
    /// Nothing goes on before this time.
    until: u64,
    /// The person pressed the key that it waited for, so the next command waits no more.
    goes_at_once: bool,
    /// How much of the wait was left when it was paused.
    paused: Option<u64>,
    end: Option<End>,
    elapsed: u64,
    seen: u64,
}

/// What to do next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Read the script from here on, and hand it over with [`Run::read`].
    Read { offset: u32 },
    /// Send this, and come back when it is on its way.
    Send(Report),
    /// Nothing to do before this time.
    Wait { until: u64 },
    /// Nothing to do before the person or the computer does something.
    Idle,
    /// It is over, and all keys are up.
    Over(End),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum End {
    Done,
    /// By the person.
    Stopped,
    /// The computer went away.
    Disconnected,
    /// The file cannot be read any more.
    Unreadable,
    Fault(Place, Fault),
}

/// What to show the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status {
    pub line: u32,
    pub doing: Doing,
    /// How long it has been at work, without the pauses.
    pub elapsed_ms: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doing {
    /// There is no computer, or it has only just seen the keyboard.
    AwaitsComputer,
    Types,
    Waits {
        left_ms: u64,
    },
    /// The script wants the person to press a key: see [`Run::go_on`].
    AwaitsButton,
    Paused,
    /// Keys can still be on their way up until [`Step::Over`].
    Over(End),
}

/// The part of the script that is in memory.
#[derive(Stays)]
struct File {
    part: [u8; PART],
    /// Where the part starts in the file.
    start: u32,
    length: usize,
    next: usize,
    has_ended: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Computer {
    Away,
    Settling { until: u64 },
    Ready,
}

#[derive(Default, Stays)]
pub(crate) struct Delays {
    pub command: u32,
    pub text: u32,
    pub next_text: Option<u32>,
}

/// What `REPEAT` repeats.
#[derive(Clone, Copy, Stays)]
struct Last {
    command: Command,
    /// What comes after the command, which is where a text starts.
    rest: Place,
}

/// The spaces at the end of a text are not typed. So at a space the text is read on without typing, and when more than
/// spaces follows, it is read again from there.
#[derive(Clone, Copy, Default, Stays)]
struct Gap {
    /// Where the spaces started that wait for what follows.
    from: Option<Place>,
    /// Up to here, something else is known to follow.
    to: u32,
}

#[derive(Clone, Copy, Stays)]
enum Task {
    Read,
    Do(Command),
    Text { text: Text, delay: u32 },
    Letter { text: Text, delay: u32, letter: Typed },
    Enter { delay: u32 },
    Move { x: i32, y: i32, wheel: i32 },
    AwaitButton,
}

#[derive(Clone, Copy, Stays)]
enum Typed {
    Chord(Chord),
    Code(Code),
}

impl File {
    /// The next byte, or where to read when it is not here.
    fn next(&mut self) -> Result<u8, u32> {
        match self.part.get(self.next).filter(|_| self.next < self.length) {
            Some(byte) => {
                self.next += 1;
                Ok(*byte)
            }
            None => Err(self.start.saturating_add(u32::try_from(self.length).unwrap_or(0))),
        }
    }

    fn go_to(&mut self, offset: u32) {
        self.has_ended = false;
        match offset.checked_sub(self.start).and_then(|ahead| usize::try_from(ahead).ok()) {
            Some(ahead) if ahead <= self.length => self.next = ahead,
            _ => (self.start, self.length, self.next) = (offset, 0, 0),
        }
    }

    fn fill(&mut self, part: &[u8]) {
        self.has_ended = part.is_empty();
        let offset = self.start.saturating_add(u32::try_from(self.length).unwrap_or(0));
        let length = part.len().min(PART);
        for (byte, new) in self.part.iter_mut().zip(part) {
            *byte = *new;
        }
        (self.start, self.length, self.next) = (offset, length, 0);
    }
}

impl Run {
    /// Tell it of the computer next, with [`Run::connected`].
    pub fn new(layout: &Layout) -> Self {
        Self {
            layout: *layout,
            file: File { part: [0; PART], start: 0, length: 0, next: 0, has_ended: false },
            reader: Reader::new(),
            hands: Hands::new(),
            held: Pose::default(),
            computer: Computer::Away,
            lamps: None,
            has_lit_num_lock: false,
            wants_num_lock: false,
            delays: Delays::default(),
            task: Task::Read,
            place: Place { line: 1, offset: 0 },
            last: None,
            repeats: 0,
            way_back: None,
            gap: Gap::default(),
            until: 0,
            goes_at_once: false,
            paused: None,
            end: None,
            elapsed: 0,
            seen: 0,
        }
    }

    /// What [`Step::Read`] asked for: as much of the file as there is at hand, and nothing when the file ended. It takes
    /// what it has room for and asks for the rest later.
    pub fn read(&mut self, part: &[u8]) {
        self.file.fill(part);
    }

    /// The file cannot be read, as when the card is pulled out. It ends the script as [`Run::stop`] does.
    pub fn cannot_read(&mut self, now: u64) {
        self.finish(now, End::Unreadable);
    }

    /// The computer is there since this time, which can be long ago.
    pub fn connected(&mut self, since: u64) {
        if self.computer == Computer::Away {
            self.computer = Computer::Settling { until: since.saturating_add(SETTLING_MS) };
        }
    }

    /// Nobody is there to hear that the keys go up, but a computer lets go of the keys of a keyboard that left. A script
    /// that types is over, because the computer may not be where it was when it comes back. One that is paused waits for
    /// the person, who sees where the computer is.
    pub fn disconnected(&mut self, now: u64) {
        self.count(now);
        if self.computer == Computer::Ready && self.paused.is_none() {
            self.end = self.end.or(Some(End::Disconnected));
        }
        self.computer = Computer::Away;
        self.hands = Hands::new();
        self.has_lit_num_lock = false;
    }

    /// What the computer says about the lamps. Until it says something, Num Lock is left as it is.
    pub fn set_lamps(&mut self, lamps: Lamps) {
        self.lamps = Some(lamps);
    }

    /// Lets go of all keys and waits. A key that is going down and up does so first.
    pub fn pause(&mut self, now: u64) {
        self.count(now);
        if self.end.is_none() && self.paused.is_none() {
            self.paused = Some(self.until.saturating_sub(now));
        }
    }

    /// Goes on where it was paused, with the keys held that the script holds.
    pub fn resume(&mut self, now: u64) {
        self.count(now);
        if let Some(left) = self.paused.take() {
            self.until = now.saturating_add(left);
        }
    }

    /// The person pressed the key that [`Doing::AwaitsButton`] is about.
    pub fn go_on(&mut self, now: u64) {
        self.count(now);
        if matches!(self.task, Task::AwaitButton) && self.paused.is_none() {
            (self.task, self.goes_at_once) = (Task::Read, true);
        }
    }

    /// Ends the script. A key that is going down and up does so first.
    pub fn stop(&mut self, now: u64) {
        self.finish(now, End::Stopped);
    }

    fn finish(&mut self, now: u64, end: End) {
        self.count(now);
        self.end = self.end.or(Some(end));
    }

    pub fn status(&self, now: u64) -> Status {
        let doing = if let Some(end) = self.end {
            Doing::Over(end)
        } else if self.paused.is_some() {
            Doing::Paused
        } else if self.computer != Computer::Ready {
            Doing::AwaitsComputer
        } else if matches!(self.task, Task::AwaitButton) {
            Doing::AwaitsButton
        } else if self.until > now {
            Doing::Waits { left_ms: self.until - now }
        } else {
            Doing::Types
        };
        Status { line: self.place.line, doing, elapsed_ms: self.elapsed + self.passed(now) }
    }

    /// How much of the time since the last look counts as work.
    fn passed(&self, now: u64) -> u64 {
        let is_at_work = self.computer == Computer::Ready
            && self.end.is_none()
            && self.paused.is_none()
            && !matches!(self.task, Task::AwaitButton);
        if is_at_work { now.saturating_sub(self.seen) } else { 0 }
    }

    /// Goes before each change, because what passed until now counts as it was until now.
    fn count(&mut self, now: u64) {
        self.elapsed += self.passed(now);
        self.seen = now;
    }

    pub fn next(&mut self, now: u64) -> Step {
        self.count(now);
        for _ in 0..MOST_ROUNDS {
            if let Some(report) = self.hands.next() {
                return Step::Send(report);
            }
            match (self.computer, self.end) {
                (Computer::Ready, _) => {}
                (_, Some(end)) => return Step::Over(end),
                (Computer::Away, None) => return Step::Idle,
                (Computer::Settling { until }, None) if now < until => return Step::Wait { until },
                (Computer::Settling { .. }, None) => self.computer = Computer::Ready,
            }

            let is_at_rest = self.end.is_some() || self.paused.is_some();
            self.hands.take(if is_at_rest { Pose::default() } else { self.held });
            if !self.hands.are_still() {
                continue;
            }
            if is_at_rest && core::mem::take(&mut self.has_lit_num_lock) {
                self.lamps.iter_mut().for_each(|lamps| lamps.num_lock = false);
                self.wants_num_lock = true;
                self.hands.tap(Pose::default(), Chord::key(Key::NUM_LOCK));
                continue;
            }
            if let Some(end) = self.end {
                return Step::Over(end);
            }
            if self.paused.is_some() {
                return Step::Idle;
            }
            if core::mem::take(&mut self.wants_num_lock) {
                self.light_num_lock();
                continue;
            }
            if now < self.until {
                return Step::Wait { until: self.until };
            }
            if let Some(step) = self.work(now) {
                return step;
            }
        }
        Step::Wait { until: now }
    }

    fn wait(&mut self, now: u64, milliseconds: u32) {
        self.until = now.saturating_add(u64::from(milliseconds));
    }

    /// The time between two commands.
    fn wait_for_command(&mut self, now: u64) {
        let time = if core::mem::take(&mut self.goes_at_once) { 0 } else { self.delays.command };
        self.wait(now, time);
    }

    /// Does the next small thing. It gives a step when it cannot go on by itself.
    fn work(&mut self, now: u64) -> Option<Step> {
        match self.task {
            Task::Read if self.repeats > 0 => {
                self.repeats -= 1;
                self.repeat(now);
            }
            Task::Read => match self.piece() {
                Ok(Some(Piece::Command(place, parsed))) => {
                    self.place = place;
                    match parsed {
                        Ok(parsed) => self.begin(now, parsed.command),
                        Err(fault) => self.end = Some(End::Fault(place, fault)),
                    }
                }
                Ok(Some(Piece::Byte(_) | Piece::TextEnd(_))) => {}
                Ok(None) => self.end = Some(End::Done),
                Err(offset) => return Some(Step::Read { offset }),
            },
            Task::Do(command) => {
                self.task = Task::Read;
                match self.held.after(&command) {
                    Ok((held, _)) => {
                        self.held = held;
                        self.act(now, command);
                    }
                    Err(fault) => self.end = Some(End::Fault(self.place, fault)),
                }
            }
            Task::Text { text, delay } => match self.piece() {
                Ok(Some(Piece::Byte(byte))) => {
                    if !self.is_gap(byte)
                        && let Some(letter) = self.typed(text.way, byte)
                    {
                        self.wait(now, delay);
                        self.task = Task::Letter { text, delay, letter };
                    }
                }
                Ok(Some(Piece::TextEnd(_) | Piece::Command(..)) | None) => {
                    if let Some(place) = self.way_back.take() {
                        self.file.go_to(place.offset);
                        self.reader.go_to_line(place);
                    }
                    self.wait(now, delay);
                    self.task = if text.then_enter { Task::Enter { delay } } else { Task::Read };
                }
                Err(offset) => return Some(Step::Read { offset }),
            },
            Task::Letter { text, delay, letter } => {
                match letter {
                    Typed::Chord(chord) => self.hands.tap(self.held, chord),
                    Typed::Code(code) => self.hands.type_code(self.held, code),
                }
                self.task = Task::Text { text, delay };
            }
            Task::Enter { delay } => {
                self.hands.tap(self.held, Chord::key(Key::ENTER));
                self.wait(now, delay);
                self.task = Task::Read;
            }
            Task::Move { x: 0, y: 0, wheel: 0 } => self.task = Task::Read,
            Task::Move { x, y, wheel } => {
                // The most that one report can say is 127, so the way is cut into equal parts.
                let farthest = x.unsigned_abs().max(y.unsigned_abs()).max(wheel.unsigned_abs());
                let parts = i64::from(farthest.div_ceil(127));
                let part = |distance: i32| i8::try_from(i64::from(distance) / parts).unwrap_or(0);
                let (dx, dy, turn) = (part(x), part(y), part(wheel));
                self.hands.roll(dx, dy, turn);
                self.task = Task::Move { x: x - i32::from(dx), y: y - i32::from(dy), wheel: wheel - i32::from(turn) };
            }
            Task::AwaitButton => return Some(Step::Idle),
        }
        None
    }

    /// Whether this byte of a text is not typed yet, because it is a space, or because spaces before it come first.
    fn is_gap(&mut self, byte: u8) -> bool {
        let next = self.reader.place();
        let here = Place { offset: next.offset - 1, ..next };
        if is_space(char::from(byte)) {
            if here.offset < self.gap.to {
                return false;
            }
            self.gap.from.get_or_insert(here);
            return true;
        }
        let Some(from) = self.gap.from.take() else { return false };
        self.gap.to = here.offset;
        self.file.go_to(from.offset);
        self.reader.go_to_text(from);
        true
    }

    /// The next piece of the script, None at its end, or where to read on.
    fn piece(&mut self) -> Result<Option<Piece>, u32> {
        loop {
            match self.file.next() {
                Ok(byte) => {
                    if let Some(piece) = self.reader.push(byte, &self.layout) {
                        return Ok(Some(piece));
                    }
                }
                Err(_) if self.file.has_ended => return Ok(self.reader.finish(&self.layout)),
                Err(offset) => return Err(offset),
            }
        }
    }

    fn begin(&mut self, now: u64, command: Command) {
        if !matches!(command, Command::Nothing | Command::Identity(_) | Command::Repeat(_)) {
            self.last = Some(Last { command, rest: self.reader.place() });
        }
        self.wait_for_command(now);
        self.task = Task::Do(command);
    }

    fn repeat(&mut self, now: u64) {
        let Some(Last { command, rest }) = self.last else { return };
        if let Command::Text(_) = command {
            self.way_back = Some(self.reader.place());
            self.file.go_to(rest.offset);
            self.reader.go_to_text(rest);
        }
        self.wait_for_command(now);
        self.task = Task::Do(command);
    }

    fn act(&mut self, now: u64, command: Command) {
        match command {
            // What is held has changed already, and goes out next.
            Command::Nothing | Command::Identity(_) | Command::Hold(_) | Command::Release(_) => {}
            Command::Delay(time) => self.wait(now, time),
            Command::DefaultDelay(time) => self.delays.command = time,
            Command::TextDelay(time) => self.delays.next_text = Some(time),
            Command::DefaultTextDelay(time) => self.delays.text = time,
            Command::Text(text) => {
                let delay = match text.way {
                    Way::Keys => self.delays.next_text.take().unwrap_or(self.delays.text),
                    Way::Codes => {
                        self.light_num_lock();
                        0
                    }
                };
                self.gap = Gap::default();
                self.task = Task::Text { text, delay };
            }
            Command::Repeat(times) => self.repeats = if self.last.is_some() { times } else { 0 },
            Command::Tap(chord) => self.hands.tap(self.held, chord),
            Command::SysRq(key) => self.hands.ask_system(self.held, key),
            Command::AltCode(code) => {
                self.light_num_lock();
                self.hands.type_code(self.held, code);
            }
            Command::Globe(chord) => self.hands.tap_with_globe(self.held, chord),
            Command::Media(media) => self.hands.tap_media(self.held, media),
            Command::Move { x, y } => self.task = Task::Move { x, y, wheel: 0 },
            Command::Scroll(wheel) => self.task = Task::Move { x: 0, y: 0, wheel },
            Command::WaitForButton => self.task = Task::AwaitButton,
        }
    }

    /// The numbers of letters are typed on the keypad, which has arrows while Num Lock is off.
    fn light_num_lock(&mut self) {
        if let Some(lamps) = &mut self.lamps
            && !lamps.num_lock
        {
            lamps.num_lock = true;
            // Pressed twice, it is as it was.
            self.has_lit_num_lock = !self.has_lit_num_lock;
            self.hands.tap(self.held, Chord::key(Key::NUM_LOCK));
        }
    }

    fn typed(&self, way: Way, letter: u8) -> Option<Typed> {
        match way {
            Way::Keys => {
                let (modifiers, key) = self.layout.stroke(char::from(letter))?;
                Some(Typed::Chord(Chord { modifiers, press: Press::Key(key) }))
            }
            Way::Codes => matches!(letter, b' '..=b'~').then(|| Typed::Code(Code::of(letter))),
        }
    }
}
