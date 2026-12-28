// SPDX-License-Identifier: GPL-3.0-only

//! A receiver learns the remote: first what the person has, then one step after the other. What the steps are is in
//! `lessons`, and one screen shows any of them.

use core::iter::successors;
use core::num::NonZeroU32;

use oxiflipper_design::{
    Action, Battery, Content, Found as Choices, Gauge, Icon, Key, Line, List, Message, Name, Picture, Progress,
    Question, Row, Signal, Status, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Choice as _, End, Language, Shown, Sight, Stays, Step, words::common};

use crate::{
    About, Brand, Chosen, FOLDER, Folder, Heard, How, Kind, Learning, Modulation, Of, Opened, Options, Problem, Screen,
    Sending, Sent, Setting, Sheet, Subghz, Wants, What, Work,
    finder::NOTHING_YET,
    lessons::{Course, Does, Ear, Lesson, Needs, TRY, Task, Whose},
    make::{CHOOSE, KEYS_ARE_THERE},
    name_of,
    part::{Cut, Group, has},
    pictures, words,
};

const WHAT_DO_YOU_HAVE: Both = Both("What do you have?", "O que você tem?");
const NEXT: Both = Both("Next", "Próximo");
const OF: Both = Both("of", "de");
const HEARD: Both = Both("Heard", "Ouvido");
const HOLD_CLOSER: Both = Both("Hold it closer", "Chegue mais perto");
const NONE_HERE: Both = Both("None here", "Nenhum aqui");
const MAY_STOP: Both = Both("The old one may stop", "O antigo pode parar");
const THE_OLD: Both = Both("The old remote", "O controle antigo");
const MAKE_ONE: Both = Both("Make one", "Criar um");
const WAIT: Both = Both("Wait", "Espere");
const THEN_TRY: Both = Both("Then try it", "Depois teste");
const DONE: Both = Both("Done", "Pronto");
const LET_GO: Both = Both("Let go now", "Solte agora");
const TOO_SHORT: Both = Both("A bit too short", "Faltou um pouco");
const ONCE_MORE: Both = Both("Once more", "Mais uma vez");
const NO: Both = Both("No", "Não");
const COPY: Both = Both("Copy", "Copiar");
const DID_IT_WORK: Both = Both("Did it work?", "Funcionou?");
const YES: Both = Both("Yes", "Sim");
const TAUGHT: Both = Both("It is taught", "Cadastrado");
const BE_QUICK: Both = Both("There are only seconds between the steps", "São poucos segundos entre os passos");
const FROM_THE_START: Both = Both("Start over", "Do começo");

/// Where the person is in a lesson.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Stage {
    lesson: Lesson,
    at: u8,
    /// What the old remote said, once it was heard.
    seed: Option<NonZeroU32>,
    /// The step where the person says which one the old remote is, while this one sends that.
    asks_at: Option<u8>,
    /// How often OK was held for long enough here, where that is more than once.
    pressed: u8,
    /// OK came up too early, so that one does not count.
    is_short: bool,
    /// The seconds before it went by.
    has_paused: bool,
}

/// For how long a step waits, or OK is down in it. The time is the one of the last thing that happened.
#[derive(Clone, Copy, Default, Stays)]
pub(crate) struct Clock {
    pub now: u32,
    since: u32,
    /// Whether it was said that it is over.
    is_told: bool,
}

impl Clock {
    /// How often the picture looks at it.
    const EACH: u32 = 100;

    pub const fn begin(&mut self) {
        (self.since, self.is_told) = (self.now, false);
    }

    const fn passed(&self) -> u32 {
        self.now.wrapping_sub(self.since)
    }
}

impl Stage {
    pub const fn first(lesson: Lesson) -> Self {
        Self { lesson, at: 0, seed: None, asks_at: None, pressed: 0, is_short: false, has_paused: false }
    }

    fn at(lesson: Lesson, at: u8, seed: Option<NonZeroU32>) -> Self {
        let before = lesson.tasks().get(..=usize::from(at)).unwrap_or_default();
        let sends_old = matches!(before.last(), Some(Task { does: Does::Sends(Whose::Old, _), .. }));
        let asks = || before.iter().rposition(|task| task.does == Does::Chooses);
        let asks_at = sends_old.then(asks).flatten().map(|asks| asks as u8);
        Self { at, seed, asks_at, ..Self::first(lesson) }
    }

    pub fn task(self) -> &'static Task {
        &self.lesson.tasks()[usize::from(self.at)]
    }

    pub fn does(self) -> Does {
        self.task().does
    }

    pub fn needs(self) -> Needs {
        self.lesson.needs(self.at)
    }

    pub fn hears(self) -> bool {
        matches!(self.does(), Does::Hears(_))
    }

    /// The seconds that nobody has anything to do in now.
    pub fn waits(self) -> Option<u8> {
        let Task { does, pause, .. } = *self.task();
        match does {
            Does::Waits => Some(self.task().seconds()),
            _ => (pause > 0 && !self.has_paused).then_some(pause),
        }
    }

    /// The tasks that are one step on the display: where that begins, and how many there are.
    fn group(self) -> (usize, usize) {
        let (tasks, at) = (self.lesson.tasks(), usize::from(self.at));
        let first = tasks[..=at].iter().rposition(|task| !task.follows).unwrap_or(0);
        (first, 1 + tasks[first + 1..].iter().take_while(|task| task.follows).count())
    }

    /// How often OK is held in all of the step.
    fn times(self) -> u8 {
        self.group().1 as u8 * self.task().count()
    }

    /// Which step it is, and of how many.
    fn number(self) -> (usize, usize) {
        let count = |tasks: &[Task]| tasks.iter().filter(|task| !task.follows).count();
        let tasks = self.lesson.tasks();
        (count(&tasks[..=usize::from(self.at)]), count(tasks))
    }

    /// None after the last one.
    pub fn next(self) -> Option<Self> {
        let (first, count) = self.group();
        let next = first + count;
        // Nobody waits twice.
        let has_paused = self.does() == Does::Waits;
        let stage = Self { has_paused, ..Self::at(self.lesson, next as u8, self.seed) };
        (next < self.lesson.tasks().len()).then_some(stage)
    }

    /// None before the first one. A step that ends by itself is no place to go back to: it would lead right here again.
    pub fn before(self) -> Option<Self> {
        let last = Self::at(self.lesson, self.group().0.checked_sub(1)? as u8, self.seed);
        let before = Self { at: last.group().0 as u8, ..last };
        if before.does() == Does::Waits { before.before() } else { Some(before) }
    }
}

impl Opened {
    /// How a receiver learns this remote.
    pub(crate) fn course(&self) -> Option<Course> {
        let Kind::Code { code, .. } = &self.kind else { return None };
        let maker = code.maker().name;
        Some(Course::of(code.protocol(), maker.as_ref().map_or("", |name| name.as_str())))
    }
}

impl Subghz {
    /// How the receiver of the remote that is open learns it.
    pub(crate) fn course(&self) -> Option<Course> {
        self.facts()?.course()
    }

    /// With one way there is nothing to choose.
    pub(crate) fn go_teach(&mut self, course: Course) -> Step {
        let mut lessons = course.lessons();
        match (lessons.len(), lessons.next()) {
            (1, Some(lesson)) => self.begin_lesson(lesson),
            _ => self.go(Screen::Teaches(course)),
        }
    }

    fn begin_lesson(&mut self, lesson: Lesson) -> Step {
        self.is_quiet = false;
        self.clock.begin();
        self.go(Screen::Teach(Stage::first(lesson)))
    }

    pub(crate) fn press_teach(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Teaches(course) => match course.lessons().nth(row) {
                Some(lesson) if lesson.risks_the_old() => self.go(Screen::TeachWarning(lesson)),
                Some(lesson) => self.begin_lesson(lesson),
                None => Change::Stay.into(),
            },
            Screen::TeachWarning(_) if row == 0 => self.leave(),
            Screen::TeachWarning(lesson) => self.go_to_stage(Stage::first(lesson)),
            Screen::Worked(_) if row == 0 => {
                self.way.replace(Screen::Taught);
                Change::Opened.into()
            }
            Screen::Worked(stage) => {
                self.way.replace(Screen::DidNotWork(stage));
                Change::Opened.into()
            }
            Screen::DidNotWork(stage) => self.go_to_stage(Stage::first(stage.lesson)),
            Screen::Teach(stage) if stage.waits().is_some() => self.end_wait(stage),
            Screen::Teach(stage) => match stage.does() {
                Does::Person(_) | Does::Waits => self.go_on(stage),
                Does::Sends(whose, _) if self.sent_from(whose).is_some() => {
                    let top = self.way.top_mut();
                    top.screen = Screen::Teach(Stage { is_short: false, ..stage });
                    top.sent = Sent::Now(oxiflipper_ports::codes::Key::Ok);
                    self.clock.begin();
                    Change::Moved.into()
                }
                Does::Sends(..) | Does::Hears(_) => Change::Stay.into(),
                Does::Chooses => self.choose_old(stage),
                Does::Makes(maker) => self.make_instead(maker, options),
            },
            _ => Change::Stay.into(),
        }
    }

    /// OK came up. What has to be done more than once goes on by itself after the last one, because the receiver does not
    /// wait for anybody who reads.
    pub(crate) fn let_go_of(&mut self, stage: Stage) -> Step {
        self.is_old = true;
        let is_short = self.clock.passed() < 1000 * u32::from(stage.task().seconds());
        let is_counted = stage.times() > 1 && !is_short;
        let pressed = stage.pressed + u8::from(is_counted);
        if is_counted && pressed == stage.times() {
            return self.go_on(stage);
        }
        let (first, count) = stage.group();
        // Each of them has a button of its own.
        let at = if count > 1 { (first + usize::from(pressed)) as u8 } else { stage.at };
        let top = self.way.top_mut();
        (top.screen, top.sent) = (Screen::Teach(Stage { at, pressed, is_short, ..stage }), Sent::Done);
        Change::Moved.into()
    }

    /// The seconds are over, or the person does not want to wait for them.
    fn end_wait(&mut self, stage: Stage) -> Step {
        if stage.does() == Does::Waits {
            self.go_on(stage)
        } else {
            self.go_to_stage(Stage { has_paused: true, ..stage })
        }
    }

    /// Right goes on from what was sent. Every other arrow would only be a way to lose the step.
    pub(crate) fn turn_teach(&mut self, stage: Stage, key: Key, is_press: bool) -> Step {
        let is_sent = self.way.top().sent == Sent::Done;
        let goes_on = is_press && key == Key::Right && is_sent && matches!(stage.does(), Does::Sends(..));
        if goes_on { self.go_on(stage) } else { Change::Stay.into() }
    }

    /// Another step takes the place of this one, so that the way back stays short.
    fn go_to_stage(&mut self, stage: Stage) -> Step {
        self.is_quiet = false;
        self.clock.begin();
        self.way.replace(Screen::Teach(stage));
        Change::Opened.into()
    }

    fn go_on(&mut self, stage: Stage) -> Step {
        if let Some(next) = stage.next() {
            return self.go_to_stage(next);
        }
        if stage.does() == Does::Hears(Ear::Remote) {
            // Back from its name listens once more.
            self.way.top_mut().sent = Sent::Nothing;
            return self.go_names(About::Heard);
        }
        // Only the person can see whether the gate moved.
        if *stage.task() == TRY {
            self.way.replace(Screen::Worked(stage));
            return Change::Opened.into();
        }
        self.end_lesson()
    }

    /// The remote is what the person came for.
    pub(crate) fn end_lesson(&mut self) -> Step {
        if !self.way.pop_to(|screen| screen == Screen::Gate) {
            self.way.pop_to(|screen| matches!(screen, Screen::Made(_)));
            self.way.replace(Screen::Gate);
        }
        Change::Opened.into()
    }

    /// Whatever the step did is over. Before the first one is the screen that the lesson began on.
    pub(crate) fn step_back(&mut self, stage: Stage) -> Step {
        self.back_to(stage.before())
    }

    /// Once more what the question is about.
    pub(crate) fn ask_later(&mut self, stage: Stage) -> Step {
        self.back_to(Some(stage))
    }

    /// The same for what was stopped or failed. Nobody asked for another listening, so it goes back over those.
    pub(crate) fn stop_stage(&mut self, stage: Stage) -> Step {
        self.back_to(successors(stage.before(), |stage| stage.before()).find(|stage| !stage.hears()))
    }

    fn back_to(&mut self, before: Option<Stage>) -> Step {
        self.is_old |= self.way.top().sent != Sent::Nothing;
        match before {
            Some(before) => {
                self.go_to_stage(before);
                Change::Returned.into()
            }
            None => self.leave(),
        }
    }

    /// The old remote was chosen for the steps after it, and another page took its place since.
    pub(crate) fn check_old(&mut self) {
        let Screen::Teach(stage) = self.screen() else { return };
        if let (Some(at), None) = (stage.asks_at, self.sheet.old()) {
            self.way.replace(Screen::Teach(Stage { at, asks_at: None, pressed: 0, is_short: false, ..stage }));
        }
    }

    /// None when nobody said which one the old remote is.
    fn sent_from(&self, whose: Whose) -> Option<&Line> {
        match whose {
            Whose::New => Some(&self.path),
            Whose::Old => self.sheet.old(),
        }
    }

    fn choose_old(&mut self, stage: Stage) -> Step {
        let Some(entry) = self.sheet.copies().and_then(|copies| copies.get(self.row())) else {
            return Change::Stay.into();
        };
        let path = Line::from_format(format_args!("{FOLDER}/{}", entry.name));
        self.sheet = Sheet::Old(path);
        self.go_on(stage)
    }

    /// The new remote is one that this receiver never learns. It stays in its file, and Back from the other one does not
    /// come here again.
    fn make_instead(&mut self, maker: &str, options: &mut Options) -> Step {
        let Some(brand) = Brand::ALL.iter().copied().find(|brand| brand.name() == maker) else {
            return Change::Stay.into();
        };
        options.new_maker = brand;
        self.way.pop_to(|screen| matches!(screen, Screen::Gate | Screen::Made(_)));
        *self.way.top_mut() = Self::makers(options);
        self.go_brand(brand)
    }

    /// What the step sends now, with its button and no other one.
    pub(crate) fn taught_by(&self, stage: Stage) -> Option<Work> {
        let Does::Sends(whose, button) = stage.does() else { return None };
        let which = crate::work::button(button)?;
        let what = What::File(self.sent_from(whose)?.clone());
        let seed = stage.seed.filter(|_| whose == Whose::New);
        Some(Work::Send(Sending { seed, ..self.sending(what, which, How::Held) }))
    }

    /// What the step does by itself.
    pub(crate) fn stage_work<C: Cut>(&self, stage: Stage) -> Option<Work> {
        let lesson = stage.lesson;
        match stage.does() {
            Does::Hears(ear) if const { has::<C>(Group::Learns) } && self.way.top().sent == Sent::Nothing => {
                // The old remote sends as the new one does.
                let opened = self.facts()?;
                let setting = Setting {
                    frequency: opened.frequency,
                    modulation: Chosen::Ours(opened.modulation.unwrap_or(Modulation::Am650)),
                    ..self.radio.listening.setting.silent()
                };
                let wants = match (ear, stage.seed) {
                    (Ear::Remote, Some(seed)) => Wants::Remote { maker: lesson.course(), seed },
                    _ => Wants::Seed(lesson.protocol()),
                };
                let like_file = opened.modulation.is_none().then(|| self.path.clone());
                Some(Work::Learn(Learning { setting, like_file, wants }))
            }
            Does::Chooses if const { has::<C>(Group::LooksForCopies) } && self.sheet.copies().is_none() => {
                Some(Work::Others { maker: lesson.course(), path: self.path.clone() })
            }
            _ => None,
        }
    }

    pub(crate) fn heard_seed(&mut self, seed: NonZeroU32) -> Step {
        let top = self.way.top_mut();
        let Screen::Teach(stage) = &mut top.screen else { return Change::Stay.into() };
        (stage.seed, top.sent) = (Some(seed), Sent::Done);
        Change::Opened.into()
    }

    pub(crate) fn heard_old(&mut self, heard: &Heard) -> Step {
        self.rows.hear(heard, Of::Beside);
        (self.heard, self.opened_of) = (heard.at, None);
        self.way.top_mut().sent = Sent::Done;
        Change::Opened.into()
    }

    /// When the step goes on by itself.
    pub(crate) fn end_of_stage(&self, stage: Stage) -> Option<End> {
        match self.way.top().sent {
            Sent::Done => (stage.hears() || stage.waits().is_some()).then_some(End::Screen(1000)),
            Sent::Nothing if stage.waits().is_some() => Some(End::Screen(Clock::EACH)),
            Sent::Nothing => (stage.hears() && !self.is_quiet).then_some(End::Mark(20_000)),
            Sent::Now(_) | Sent::ToItsEnd => (stage.task().seconds() > 0).then_some(End::Screen(Clock::EACH)),
        }
    }

    /// What was heard, and that a wait is over, stays on the screen for a moment.
    pub(crate) fn end_stage(&mut self, stage: Stage) -> Step {
        let is_over = |seconds: u8| self.clock.passed() >= 1000 * u32::from(seconds);
        match (self.way.top().sent, stage.waits()) {
            (Sent::Done, Some(_)) => self.end_wait(stage),
            (Sent::Done, None) if stage.hears() => self.go_on(stage),
            (Sent::Done, None) => Change::Stay.into(),
            (Sent::Nothing, Some(seconds)) if is_over(seconds) => {
                self.way.top_mut().sent = Sent::Done;
                Change::Opened.into()
            }
            (Sent::Nothing, Some(_)) => Change::Progress.into(),
            (Sent::Nothing, None) if stage.hears() => {
                self.is_quiet = true;
                Change::Moved.into()
            }
            (Sent::Nothing, None) => Change::Stay.into(),
            (Sent::Now(_) | Sent::ToItsEnd, _) if is_over(stage.task().seconds()) => {
                if core::mem::replace(&mut self.clock.is_told, true) {
                    return Change::Stay.into();
                }
                Change::Heard(Signal::Done).into()
            }
            (Sent::Now(_) | Sent::ToItsEnd, _) => Change::Progress.into(),
        }
    }

    /// A step before it takes its place first, or Back would come to the same failure again.
    pub(crate) fn was_taught(&mut self, work: &Work, failure: Option<ProblemCode>) -> Step {
        let Screen::Teach(stage) = self.screen() else { return Change::Stay.into() };
        if let Some(trouble) = failure.and_then(CardTrouble::of) {
            return Step::Card(trouble.saying(KEYS_ARE_THERE));
        }
        let problem = match (work, failure) {
            (Work::Others { .. }, None | Some(ProblemCode::NotFound)) => {
                self.end_copies();
                return Change::Moved.into();
            }
            (_, None) => return Change::Stay.into(),
            (Work::Others { .. }, Some(code)) => Problem::file(words::DOES_NOT_OPEN, code),
            (_, Some(ProblemCode::Unsupported)) if self.why.is_none() => Problem::no_key(),
            (_, Some(code)) => Problem::radio(self.why.as_ref(), code),
        };
        self.stop_stage(stage);
        self.fail(problem)
    }

    /// There is no more to read.
    fn end_copies(&mut self) {
        if !matches!(self.sheet, Sheet::Copies(_)) {
            self.sheet = Sheet::Copies(Folder::default());
        }
        if let Sheet::Copies(copies) = &mut self.sheet {
            copies.is_read = true;
        }
    }

    pub(crate) fn show_teach(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Teaches(course) => {
                let choose = Action::press(sight.say(CHOOSE));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if let Some(lesson) = course.lessons().nth(at) {
                        show(Row::new(sight.say(lesson.words()), choose));
                    }
                };
                let list = List { count: self.teach_rows(), selected: self.row(), row: &row, empty: None };
                to.view("teach.how", &View::new(sight.say(WHAT_DO_YOU_HAVE), Content::List(list)));
            }
            Screen::TeachWarning(lesson) => {
                let thing = Line::from_format(format_args!("{}, {}", sight.say(THE_OLD), lesson.key()));
                let answers = [Action::press(sight.say(NO)), Action::press(sight.say(COPY)).commits()];
                let question = Question {
                    icon: Icon::Warning,
                    thing: Name(thing.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: self.row(),
                };
                to.view("teach.warn", &View::new(sight.say(MAY_STOP), Content::Question(question)));
            }
            Screen::Teach(stage) => self.show_stage(stage, to, sight),
            screen => self.show_end(screen, to, sight),
        }
    }

    fn show_end(&self, screen: Screen, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title();
        let name = Name(title.as_str());
        let message = |icon, heading: Both, body: Both| {
            let picture = Picture::Icon(icon);
            Content::Message(Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None })
        };
        match screen {
            Screen::Worked(_) => {
                let actions = [YES, NO].map(|words| Action::press(sight.say(words)));
                let found = Choices { icon: Icon::Gate, thing: name, actions: &actions, selected: self.row() };
                to.view("teach.worked", &View::new(sight.say(DID_IT_WORK), Content::Found(found)));
            }
            Screen::Taught => to.view("teach.taught", &View::new(name, message(Icon::Check, TAUGHT, words::NOTHING))),
            Screen::DidNotWork(_) => {
                let action = Some(Action::press(sight.say(FROM_THE_START)));
                let view = View::new(name, message(Icon::Info, words::TRY_AGAIN, BE_QUICK));
                to.view("teach.again", &View { action, ..view });
            }
            _ => {}
        }
    }

    fn show_stage(&self, stage: Stage, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let task = stage.task();
        let (at, count) = stage.number();
        let state = Line::from_format(format_args!("{at} {} {count}", sight.say(OF)));
        let battery = Battery { gauge: Gauge::Hidden, ..Battery::default() };
        let status = Some(Status { time: state.as_str(), battery, ..Status::default() });
        if let Does::Chooses = task.does {
            return self.show_copies(task, status, to, sight);
        }

        let message = |picture, heading: Both, body: Both| Message {
            picture,
            heading: sight.say(heading),
            body: sight.say(body),
            progress: None,
        };
        let icon = |icon| Picture::Icon(icon);
        let sent = self.way.top().sent;
        let number;
        let (content, action) = match (task.does, sent) {
            _ if let Some(seconds) = stage.waits() => {
                if sent == Sent::Done {
                    (message(icon(Icon::Check), DONE, words::NOTHING), None)
                } else {
                    let left = (1000 * u32::from(seconds)).saturating_sub(self.clock.passed());
                    number = Line::from_format(format_args!("{}", left.div_ceil(1000)));
                    let body = if task.does == Does::Waits { task.body } else { THEN_TRY };
                    (message(Picture::Number(number.as_str()), WAIT, body), Some(NEXT))
                }
            }
            (Does::Sends(whose, _), sent) => {
                return self.show_sending(stage, self.sent_from(whose), sent, status, to, sight);
            }
            (Does::Person(with), _) => (message(icon(with), task.heading, task.body), Some(NEXT)),
            (Does::Makes(_), _) => (message(icon(Icon::Info), task.heading, task.body), Some(MAKE_ONE)),
            (Does::Hears(_), Sent::Done) => (message(icon(Icon::Check), HEARD, words::NOTHING), None),
            (Does::Hears(_), _) => {
                let (heading, body) =
                    if self.is_quiet { (NOTHING_YET, HOLD_CLOSER) } else { (task.heading, task.body) };
                (message(Picture::Receiving(Icon::Remote), heading, body), None)
            }
            // They are above.
            (Does::Waits | Does::Chooses, _) => return,
        };
        let action = action.map(|words| Action::press(sight.say(words)));
        let content = Content::Message(content);
        // The name is there as the lesson begins, and wherever OK sends. In between it would only take the room away.
        let name = self.title();
        let view = if at == 1 {
            View { action, status, ..View::new(Name(name.as_str()), content) }
        } else {
            View { action, ..View::new(state.as_str(), content) }
        };
        to.view("teach", &view);
    }

    /// A step in which OK sends. How long it has to be down is a bar that fills, over all of the times.
    fn show_sending(
        &self,
        stage: Stage,
        from: Option<&Line>,
        sent: Sent,
        status: Option<Status<'_>>,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let task = stage.task();
        let (length, times) = (1000 * u32::from(task.seconds()), u32::from(stage.times()));
        let is_timed = length > 0;
        let percent =
            |held: u32| ((u32::from(stage.pressed) * length + held.min(length)) * 100 / (times * length).max(1)) as u8;
        let left = stage.times() - stage.pressed;
        let more;
        let (picture, heading, body, progress) = match sent {
            Sent::Now(_) | Sent::ToItsEnd => {
                let held = self.clock.passed();
                let (heading, body) = match is_timed {
                    true if held >= length => (LET_GO, words::SENDING),
                    true => (task.heading, words::SENDING),
                    false => (words::SENDING, task.body),
                };
                let progress = if is_timed { Progress::Known(percent(held)) } else { Progress::Unknown };
                (Picture::Emitting(Icon::Gate), sight.say(heading), sight.say(body), Some(progress))
            }
            Sent::Done if stage.is_short || stage.pressed > 0 && left > 0 => {
                let heading = match left {
                    _ if stage.is_short => sight.say(TOO_SHORT),
                    1 => sight.say(ONCE_MORE),
                    left => {
                        more = match sight.settings.language {
                            Language::English => Line::from_format(format_args!("{left} more times")),
                            Language::Portuguese => Line::from_format(format_args!("Mais {left} vezes")),
                        };
                        more.as_str()
                    }
                };
                let picture = Picture::Large(&pictures::PRESS_HERE);
                (picture, heading, sight.say(task.heading), Some(Progress::Paused(percent(0))))
            }
            Sent::Done => {
                let body = if is_timed { words::NOTHING } else { task.body };
                (Picture::Icon(Icon::Check), sight.say(words::SENT), sight.say(body), None)
            }
            Sent::Nothing => {
                (Picture::Large(&pictures::PRESS_HERE), sight.say(task.heading), sight.say(task.body), None)
            }
        };
        let message = Message { picture, heading, body, progress };
        let is_over = sent == Sent::Done;
        let content = if is_over && !stage.is_short && progress.is_none() {
            Content::Message(message)
        } else {
            Content::Invite(message)
        };
        let title = Line::of(name_of(from.unwrap_or(&self.path).as_str()));
        let view = View {
            status,
            action: Some(Action::at_once(sight.say(common::SEND)).sends()),
            right: is_over.then(|| Action::press(sight.say(NEXT))),
            ..View::new(Name(title.as_str()), content)
        };
        to.view("teach", &view);
    }

    fn show_copies(&self, task: &Task, status: Option<Status<'_>>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = sight.say(task.heading);
        let Some(copies) = self.sheet.copies() else {
            let loading = View::new(title, Content::Loading(sight.say(common::OPENING)));
            return to.view("teach.old", &View { status, ..loading });
        };
        let choose = Action::press(sight.say(CHOOSE));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match copies.get(at) {
                Some(entry) => Row::new(Name(name_of(entry.name)), choose).icon(Icon::Remote),
                None => Row::fact(sight.say(common::NOT_ALL), ""),
            });
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Remote),
            heading: sight.say(NONE_HERE),
            body: sight.say(task.body),
            progress: None,
        };
        let list = List { count: copies.rows(), selected: self.row(), row: &row, empty: Some(empty) };
        to.view("teach.old", &View { status, ..View::new(title, Content::List(list)) });
    }

    /// How many rows the screen has to go through.
    pub(crate) fn teach_rows(&self) -> usize {
        match self.screen() {
            Screen::Teaches(course) => course.lessons().len(),
            Screen::TeachWarning(_) | Screen::Worked(_) => 2,
            Screen::Teach(stage) if stage.does() == Does::Chooses => self.sheet.copies().map_or(0, Folder::rows),
            _ => 0,
        }
    }
}

/// For the scenes: each step, as it is when the old remote said this seed.
pub(crate) fn stages(lesson: Lesson, said: NonZeroU32) -> impl Iterator<Item = Stage> {
    successors(Some(Stage::first(lesson)), move |stage| {
        let seed = if stage.does() == Does::Hears(Ear::Seed) { Some(said) } else { stage.seed };
        Some(Stage { seed, has_paused: true, ..stage.next()? })
    })
}

/// The same step in another moment: how often OK was held, whether the last one was too short, whether its pause is over,
/// and for how long it goes on.
pub(crate) fn later(area: &mut Subghz, pressed: u8, is_short: bool, has_paused: bool, passed: u32) {
    if let Screen::Teach(stage) = &mut area.way.top_mut().screen {
        (stage.pressed, stage.is_short, stage.has_paused) = (pressed, is_short, has_paused);
    }
    area.clock.now = passed;
}
