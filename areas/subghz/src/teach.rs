// SPDX-License-Identifier: GPL-3.0-only

//! A receiver learns the remote: first what the person has, then one step after the other. What the steps are is in
//! `lessons`, and one screen shows any of them.

use core::iter::successors;
use core::num::NonZeroU32;

use oxiflipper_design::{
    Action, Battery, Content, Gauge, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Status, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Choice as _, Shown, Sight, Stays, Step, words::common};

use crate::{
    About, Brand, Chosen, FOLDER, Folder, Heard, How, Kind, Learning, Modulation, Of, Opened, Options, Problem, STAY,
    Screen, Sending, Sent, Setting, Sheet, Subghz, Wants, What, Which, Work,
    finder::NOTHING_YET,
    lessons::{Course, Does, Ear, Lesson, Task, Whose},
    make::{CHOOSE, KEYS_ARE_THERE, NO_KEYS, NOT_ON_CARD},
    name_of, words,
};

const WHAT_DO_YOU_HAVE: Both = Both("What do you have?", "O que você tem?");
const NEXT: Both = Both("Next", "Próximo");
const OF: Both = Both("of", "de");
const HEARD: Both = Both("Heard", "Ouvido");
const HOLD_CLOSER: Both = Both("Hold it closer", "Chegue mais perto");
const NONE_HERE: Both = Both("None here", "Nenhum aqui");
const MAY_STOP: Both = Both("The old one may stop", "O velho pode parar");
const THE_OLD: Both = Both("The old remote", "O controle velho");
const NO: Both = Both("No", "Não");
const COPY: Both = Both("Copy", "Copiar");

/// Where the person is in a lesson.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Stage {
    lesson: Lesson,
    at: u8,
    /// What the old remote said, once it was heard.
    seed: Option<NonZeroU32>,
    /// The step where the person says which one the old remote is, while this one sends that.
    asks_at: Option<u8>,
}

impl Stage {
    pub const fn first(lesson: Lesson) -> Self {
        Self { lesson, at: 0, seed: None, asks_at: None }
    }

    pub fn task(self) -> &'static Task {
        &self.lesson.tasks()[usize::from(self.at)]
    }

    pub fn does(self) -> Does {
        self.task().does
    }

    pub fn hears(self) -> bool {
        matches!(self.does(), Does::Hears(_))
    }

    /// Whether the old remote or the card has something to say in it.
    pub fn asks(self) -> bool {
        matches!(self.does(), Does::Hears(_) | Does::Chooses)
    }

    /// None after the last one.
    pub fn next(self) -> Option<Self> {
        self.on(self.at + 1)
    }

    /// None before the first one.
    pub fn before(self) -> Option<Self> {
        self.on(self.at.checked_sub(1)?)
    }

    fn on(self, at: u8) -> Option<Self> {
        let sends_old = |task: &Task| matches!(task.does, Does::Sends(Whose::Old, _));
        let before = self.lesson.tasks().get(..=usize::from(at))?;
        let asks_at = before.iter().rposition(|task| !sends_old(task)).filter(|asks| *asks != usize::from(at));
        Some(Self { at, asks_at: asks_at.map(|at| at as u8), ..self })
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
        self.go(Screen::Teach(Stage::first(lesson)))
    }

    pub(crate) fn press_teach(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Teaches(course) => match course.lessons().nth(row) {
                Some(lesson) if lesson.risks_the_old() => self.go(Screen::TeachWarning(lesson)),
                Some(lesson) => self.begin_lesson(lesson),
                None => STAY,
            },
            Screen::TeachWarning(_) if row == 0 => self.leave(),
            Screen::TeachWarning(lesson) => self.go_to_stage(Stage::first(lesson)),
            Screen::Teach(stage) => match stage.does() {
                Does::Person(_) => self.go_on(stage),
                Does::Sends(whose, _) if self.sent_from(whose).is_some() => {
                    self.way.top_mut().sent = Sent::Now(oxiflipper_ports::codes::Key::Ok);
                    Change::Moved.into()
                }
                Does::Sends(..) | Does::Hears(_) => STAY,
                Does::Chooses => self.choose_old(stage),
                Does::Makes(maker) => self.make_instead(maker, options),
            },
            _ => STAY,
        }
    }

    /// Right goes on from what was sent. Every other arrow would only be a way to lose the step.
    pub(crate) fn turn_teach(&mut self, stage: Stage, key: Key, is_press: bool) -> Step {
        let is_sent = self.way.top().sent == Sent::Done;
        let goes_on = is_press && key == Key::Right && is_sent && matches!(stage.does(), Does::Sends(..));
        if goes_on { self.go_on(stage) } else { STAY }
    }

    /// Another step takes the place of this one, so that the way back stays short.
    fn go_to_stage(&mut self, stage: Stage) -> Step {
        self.is_quiet = false;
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
            self.way.replace(Screen::Teach(Stage { at, asks_at: None, ..stage }));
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
        let Some(entry) = self.sheet.copies().and_then(|copies| copies.get(self.row())) else { return STAY };
        let path = Line::from_format(format_args!("{FOLDER}/{}", entry.name));
        self.sheet = Sheet::Old(path);
        self.go_on(stage)
    }

    /// The new remote is one that this receiver never learns. It stays in its file, and Back from the other one does not
    /// come here again.
    fn make_instead(&mut self, maker: &str, options: &mut Options) -> Step {
        let Some(brand) = Brand::ALL.iter().copied().find(|brand| brand.name() == maker) else { return STAY };
        options.new_maker = brand;
        self.way.pop_to(|screen| matches!(screen, Screen::Gate | Screen::Made(_)));
        *self.way.top_mut() = Self::makers(options);
        self.go_brand(brand)
    }

    /// What the step sends now, with its button and no other one.
    pub(crate) fn taught_by(&self, stage: Stage) -> Option<Work> {
        let Does::Sends(whose, button) = stage.does() else { return None };
        let which = Which::named(button)?;
        let what = What::File(self.sent_from(whose)?.clone());
        let seed = stage.seed.filter(|_| whose == Whose::New);
        Some(Work::Send(Sending { seed, ..self.sending(what, which, How::Held) }))
    }

    /// What the step does by itself.
    pub(crate) fn stage_work(&self, stage: Stage) -> Option<Work> {
        let lesson = stage.lesson;
        match stage.does() {
            Does::Hears(ear) if self.way.top().sent == Sent::Nothing => {
                // The old remote sends as the new one does.
                let opened = self.facts()?;
                let setting = Setting {
                    frequency: opened.frequency,
                    modulation: Chosen::Ours(opened.modulation.unwrap_or(Modulation::Am650)),
                    antenna: self.radio.module.antenna(),
                    has_sound: false,
                };
                let wants = match (ear, stage.seed) {
                    (Ear::Remote, Some(seed)) => Wants::Remote { maker: lesson.course(), seed },
                    _ => Wants::Seed(lesson.protocol()),
                };
                Some(Work::Learn(Learning { setting, wants }))
            }
            Does::Chooses if self.sheet.copies().is_none() => {
                Some(Work::Others { maker: lesson.course(), path: self.path.clone() })
            }
            _ => None,
        }
    }

    pub(crate) fn heard_seed(&mut self, seed: NonZeroU32) -> Step {
        let top = self.way.top_mut();
        let Screen::Teach(stage) = &mut top.screen else { return STAY };
        (stage.seed, top.sent) = (Some(seed), Sent::Done);
        Change::Opened.into()
    }

    pub(crate) fn heard_old(&mut self, heard: &Heard) -> Step {
        self.rows.hear(heard, Of::Air);
        (self.heard, self.opened_of) = (heard.at, None);
        self.way.top_mut().sent = Sent::Done;
        Change::Opened.into()
    }

    /// What was heard stays on the screen for a moment.
    pub(crate) fn end_stage(&mut self, stage: Stage) -> Step {
        match (stage.does(), self.way.top().sent) {
            (Does::Hears(_), Sent::Done) => self.go_on(stage),
            (Does::Hears(_), _) => {
                self.is_quiet = true;
                Change::Moved.into()
            }
            _ => STAY,
        }
    }

    /// A step before it takes its place first, or Back would come to the same failure again.
    pub(crate) fn was_taught(&mut self, work: &Work, failure: Option<ProblemCode>) -> Step {
        let Screen::Teach(stage) = self.screen() else { return STAY };
        if let Some(trouble) = failure.and_then(CardTrouble::of) {
            return Step::Card(trouble.saying(KEYS_ARE_THERE));
        }
        let problem = match (work, failure) {
            (Work::Others { .. }, None | Some(ProblemCode::NotFound)) => {
                self.end_copies();
                return Change::Moved.into();
            }
            (_, None) => return STAY,
            (Work::Others { .. }, Some(code)) => Problem::file(words::DOES_NOT_OPEN, code),
            (_, Some(ProblemCode::Unsupported)) if self.why.is_none() => Problem::new(NO_KEYS, NOT_ON_CARD),
            (_, Some(_)) => Problem::radio(self.why.as_ref()),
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
            _ => {}
        }
    }

    fn show_stage(&self, stage: Stage, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let task = stage.task();
        let (at, count) = (stage.at + 1, stage.lesson.tasks().len());
        let state = Line::from_format(format_args!("{at} {} {count}", sight.say(OF)));
        let battery = Battery { gauge: Gauge::Hidden, ..Battery::default() };
        let status = Some(Status { time: state.as_str(), battery, ..Status::default() });

        let sends_from = if let Does::Sends(whose, _) = task.does { self.sent_from(whose) } else { None };
        let title = Line::of(name_of(sends_from.unwrap_or(&self.path).as_str()));
        let message = |picture, heading: Both, body: Both| Message {
            picture,
            heading: sight.say(heading),
            body: sight.say(body),
            progress: None,
        };
        let icon = |icon| Picture::Icon(icon);
        let (content, action) = match (task.does, self.way.top().sent) {
            (Does::Chooses, _) => return self.show_copies(task, status, to, sight),
            (Does::Person(with), _) => {
                (Content::Message(message(icon(with), task.heading, task.body)), Some(Action::press(sight.say(NEXT))))
            }
            (Does::Makes(_), _) => {
                let content = Content::Message(message(icon(Icon::Info), task.heading, task.body));
                (content, Some(Action::press(sight.say(CHOOSE))))
            }
            (Does::Sends(..), sent) => {
                let content = match sent {
                    Sent::Done => Content::Message(message(icon(Icon::Check), words::SENT, task.body)),
                    Sent::Now(_) | Sent::ToItsEnd => {
                        Content::Invite(message(Picture::Emitting(Icon::Gate), words::SENDING, task.body))
                    }
                    Sent::Nothing => Content::Invite(message(icon(Icon::Gate), task.heading, task.body)),
                };
                (content, Some(Action::at_once(sight.say(common::SEND)).sends()))
            }
            (Does::Hears(_), Sent::Done) => (Content::Message(message(icon(Icon::Check), HEARD, words::NOTHING)), None),
            (Does::Hears(_), _) => {
                let (heading, body) =
                    if self.is_quiet { (NOTHING_YET, HOLD_CLOSER) } else { (task.heading, task.body) };
                (Content::Message(message(Picture::Receiving(Icon::Remote), heading, body)), None)
            }
        };
        let is_sent = matches!(content, Content::Message(_)) && matches!(task.does, Does::Sends(..));
        let right = is_sent.then(|| Action::press(sight.say(NEXT)));
        to.view("teach", &View { status, action, right, ..View::new(Name(title.as_str()), content) });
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
            Screen::TeachWarning(_) => 2,
            Screen::Teach(stage) if stage.does() == Does::Chooses => self.sheet.copies().map_or(0, Folder::rows),
            _ => 0,
        }
    }
}

/// For the scenes: each step, as it is when the old remote said this seed.
pub(crate) fn stages(lesson: Lesson, said: NonZeroU32) -> impl Iterator<Item = Stage> {
    successors(Some(Stage::first(lesson)), move |stage| {
        let seed = if stage.does() == Does::Hears(Ear::Seed) { Some(said) } else { stage.seed };
        Some(Stage { seed, ..stage.next()? })
    })
}
