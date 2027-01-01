// SPDX-License-Identifier: GPL-3.0-only

//! What takes long: one part copies and moves between the card and a disk image, one unpacks, and one makes archives and
//! disks and gives back from the trash. The screens are the same, so they have the same door, and only what does the work
//! is another one.

use oxiflipper_design::{Action, Content, Message, Name, Picture, Progress, Turn, View};
use oxiflipper_protocol::oxi::{
    DiskMake, DiskMakeResult, FileCopyResult, FileMoveResult, FilePackResult, FileUnpackResult, TrashRestoreResult,
};
use oxiflipper_ui::Language;

use crate::show::{ONLY_FOR_GOOD, Seen, TRASH, message};
#[allow(clippy::wildcard_imports, reason = "it is one part of the same thing")]
use crate::*;

const KEEP_IN: Both = Both("Keep the SD card in", "Não tire o cartão SD");

pub struct Jobs;

impl Files {
    /// What a program wants done, which begins at once.
    pub(crate) fn asked(&mut self, path: &str, job: Job, around: &mut Us<'_, '_>) -> Result<(), ProblemCode> {
        // The card itself is no thing on it.
        if path == CARD && matches!(job.task, Task::ToTrash | Task::Delete | Task::Move { .. }) {
            return Err(ProblemCode::Protected);
        }
        self.follow(around);
        self.is_about(path);
        (self.why, self.begin) = (Why::Program, Begin::Item);
        let favorite = around.favorites().row(&self.target()).map(|row| row as u32);
        self.screen = Screen::Job(Job { favorite, ..job });
        Ok(())
    }

    /// Where a job leads that did not work, or that was stopped.
    pub(crate) fn after_no(&self, task: Task, code: ProblemCode) -> After {
        if !matches!(self.why, Why::Browse) {
            return After::Out(Outcome::NotDone(code));
        }
        match (task, self.source) {
            (Task::Copy, _) => After::Place(Act::Copy),
            (Task::Move { .. }, _) => After::Place(Act::Move),
            (Task::Unpack, _) => After::Place(Act::Unpack),
            (Task::Empty, Source::Trash { row, .. }) => After::Trash(row),
            _ => After::Menu,
        }
    }

    pub(crate) fn end_job(&mut self) -> Step {
        let Some((task, number)) = self.job().map(|job| (job.task, job.number)) else { return Step::Leave };
        if !matches!(self.why, Why::Browse) {
            return self.go(After::Out(match task {
                Task::ToTrash => Outcome::Trashed(number),
                Task::Delete | Task::Remove(_) | Task::Empty => Outcome::Deleted,
                _ => Outcome::Path,
            }));
        }
        match (task, self.source) {
            (Task::Rename, _) => self.back_to_menu(),
            (Task::Restore(_), Source::Trash { row, .. }) => self.go_to_it(Under::Trash(row)),
            (Task::Copy | Task::Move { .. } | Task::Unpack | Task::Pack | Task::Restore(_), _) => {
                self.go_to_it(Under::Out)
            }
            (Task::ToTrash | Task::Delete | Task::Remove(_) | Task::Empty, _) => self.go_from_it(),
            // Its menu, where it goes to the computer with one more key.
            (Task::MakeDisk { .. }, _) => {
                self.chosen = Do::ToComputer;
                self.back_to_menu()
            }
        }
    }

    pub(crate) fn touch_job(&mut self, touch: Touch, is_ok: bool) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        let (task, is_back) = (job.task, touch == Touch::Press(Key::Back));
        match job.state {
            State::Done if matches!(touch, Touch::Press(_)) => self.end_job(),
            State::InBoth if is_back || is_ok => self.end_job(),
            State::Failed(code) if is_back => self.go(self.after_no(task, code)),
            State::Stopped if is_back || is_ok => self.go(self.after_no(task, ProblemCode::StoppedByPerson)),
            State::Failed(code) if is_ok => {
                if job.has_to_go_for_good() {
                    self.screen = Screen::Question { ask: Ask::ForGood, selected: 0 };
                } else if code == ProblemCode::NotFound {
                    return if matches!(self.why, Why::Browse) {
                        self.go_from_it()
                    } else {
                        self.go(self.after_no(task, code))
                    };
                } else {
                    job.state = State::BEGINS;
                }
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    pub(crate) fn stop_job(&mut self, around: &mut Us<'_, '_>) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        if job.task.is_long() {
            if !self.is_in_both(around) {
                self.set_state(State::Stopped);
            }
            return Change::Opened.into();
        }
        // It is done or it is not, and only the card knows.
        match self.no_other_kind(ProblemCode::StoppedByPerson) {
            After::Menu => self.go_from_it(),
            after => self.go(after),
        }
    }

    fn set_state(&mut self, state: State) {
        if let Screen::Job(job) = &mut self.screen {
            job.state = state;
        }
    }

    /// Whether the job is over between the two halves of a move that is a copy. It is on the screen then, and the thing is
    /// the one in the new place.
    fn is_in_both(&mut self, around: &mut Us<'_, '_>) -> bool {
        let Screen::Job(Job { task: task @ Task::Move { is_copy: true, .. }, state, now, .. }) = &mut self.screen
        else {
            return false;
        };
        let Some(now) = now.take() else { return false };
        *state = State::InBoth;
        let task = *task;
        self.go_along(task, now, around);
        true
    }

    /// The thing is somewhere else now, and the favorites know it.
    fn go_along(&mut self, task: Task, Now { path, is_folder, favorite }: Now, around: &mut Us<'_, '_>) {
        if let Task::Move { .. } = task {
            // A list that cannot let go of it says on the row that the thing is gone.
            if image_of(path.as_str()).is_some() {
                let _ = around.favorites().remove(&self.target());
            } else {
                around.has_moved(&self.path, &path, is_folder);
            }
        }
        let source = if let Task::MakeDisk { .. } = task { Source::List } else { self.source };
        self.take(path, is_folder, source);
        if let (Task::Restore(_), Some(row)) = (task, favorite) {
            let _ = around.favorites().add(self.target(), Some(row as usize));
        }
    }

    pub(crate) fn hear_job(&mut self, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
        let task = job.task;
        match told {
            Told::Progress { done, total } => {
                job.state = State::Going { done, total };
                return Change::Progress.into();
            }
            Told::Found(Found::Now { path, is_folder, favorite }) => job.now = Some(Now { path, is_folder, favorite }),
            Told::Found(Found::Free(path)) if !matches!(self.why, Why::Program) => {
                if let Task::MakeDisk { megabytes } = task {
                    self.type_name(Naming::NewDisk { megabytes }, split(path.as_str()).1);
                    return Change::Opened.into();
                }
                let act = match task {
                    Task::Unpack => Act::Unpack,
                    Task::Move { .. } => Act::Move,
                    _ => Act::Copy,
                };
                self.type_name(Naming::New(act), split(path.as_str()).1);
                return Change::Opened.into();
            }
            Told::Found(Found::Free(path)) => around.is_free(split(path.as_str()).1),
            Told::Found(Found::Trashed(id)) => job.number = id,
            Told::Found(Found::Count(count)) => job.number = count,
            Told::Found(Found::Freed { bytes, left }) => (job.bytes, job.number) = (bytes, left),
            Told::Found(Found::Missing(bytes)) => job.bytes = bytes,
            Told::Found(Found::Waits(is_out)) => {
                job.state = if is_out { State::Waiting } else { State::BEGINS };
                return if is_out { Change::Opened } else { Change::Progress }.into();
            }
            Told::Found(_) => {}
            Told::Over(Ending::Done) => {
                // What cannot be deleted is passed over, and nothing else says so.
                let is_all = task != Task::Empty || job.number == 0;
                job.state = if is_all { State::Done } else { State::Failed(ProblemCode::Failed) };
                let now = job.now.take();
                if let Task::ToTrash | Task::Delete = task {
                    // A list that cannot take it says on the row that the thing is gone.
                    let _ = around.favorites().remove(&self.target());
                }
                if let Some(now) = now {
                    self.go_along(task, now, around);
                }
                return Change::Opened.into();
            }
            Told::Over(Ending::Failed(_)) if self.is_in_both(around) => return Change::Heard(Signal::Failed).into(),
            Told::Over(Ending::Failed(code)) => {
                let Screen::Job(job) = &mut self.screen else { return Change::Stay.into() };
                job.state = State::Failed(code);
                // To delete for good makes room, and the trash has none.
                let is_way_out = job.has_to_go_for_good();
                let (missing, to) = (job.bytes, Line::of(split(job.to.as_str()).0));
                match self.card_trouble(code) {
                    Some(_) if is_way_out => {}
                    Some(trouble) if code == ProblemCode::FolderFull => return Step::Card(trouble.at(to)),
                    Some(trouble) if code == ProblemCode::Full && missing > 0 => {
                        return Step::Card(trouble.lacking(missing));
                    }
                    Some(trouble) => return Step::Card(trouble),
                    None => {}
                }
                return Change::Opened.into();
            }
            Told::Over(Ending::Stopped) => {}
        }
        Change::Stay.into()
    }

    pub(crate) fn show_job(&self, job: &Job, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let task = job.task;
        let title = match task {
            Task::Empty => sight.say(TRASH).into(),
            Task::MakeDisk { .. } => Name(split(job.to.as_str()).1).into(),
            _ => self.title(sight),
        };
        let press = |words: Both| Some(Action::press(sight.say(words)));
        let view = match job.state {
            State::Going { done, total } => {
                let heading = sight.say(task.going());
                let content = if total == 0 {
                    Content::Loading(heading)
                } else {
                    let percent = u64::from(done.min(total)) * 100 / u64::from(total);
                    let progress = Some(Progress::Known(percent as u8));
                    let is_new = !matches!(task, Task::Delete | Task::Remove(_) | Task::Empty);
                    let picture = Picture::Icon(if is_new { Icon::SdCard } else { Icon::Trash });
                    Content::Message(Message { picture, heading, body: sight.say(KEEP_IN), progress })
                };
                View { back: task.is_long().then(|| sight.say(common::STOP)), ..View::new(title, content) }
            }
            State::Waiting => {
                let content = message(Picture::Icon(Icon::SdCard), sight.say(card::GONE), sight.say(card::PUT_BACK));
                View { back: Some(sight.say(common::STOP)), ..View::new(title, content) }
            }
            State::Done => {
                let folder = names::on_card(split(self.path.as_str()).0);
                let body = match sight.language() {
                    _ if !task.leaves_it_there() => Line::default(),
                    _ if folder.is_empty() => Line::of(sight.say(Both("On the SD card", "No cartão SD"))),
                    Language::English => Line::from_format(format_args!("In {folder}")),
                    Language::Portuguese => Line::from_format(format_args!("Em {folder}")),
                };
                let content = message(Picture::Icon(Icon::Check), sight.say(task.done()), body.as_str());
                return to.view(task.on_screen(), &View::new(title, content));
            }
            State::Stopped => {
                let heading = sight.say(Both("Stopped", "Parado"));
                let content = message(Picture::Icon(Icon::Stop), heading, sight.say(task.stopped()));
                View { action: press(common::CLOSE), ..View::new(title, content) }
            }
            State::InBoth => {
                let heading = sight.say(Both("Only copied", "Só copiou"));
                let body = Both("Part of the old one is still there", "Parte do antigo continua lá");
                let content = message(Picture::Icon(Icon::Warning), heading, sight.say(body));
                View { action: press(common::CLOSE), ..View::new(title, content) }
            }
            State::Failed(code) => {
                let action = match code {
                    // It opens the question.
                    _ if job.has_to_go_for_good() => press(match sight.settings.turn {
                        Turn::Portrait => ONLY_FOR_GOOD,
                        Turn::Landscape | Turn::LeftHanded => Both("Delete for good", "Apagar de vez"),
                    }),
                    ProblemCode::NotFound => press(common::CLOSE),
                    _ => press(common::TRY_AGAIN).map(Action::commits),
                };
                let (heading, body) = task.trouble(code, self.writes_in_image());
                let content = message(Picture::Icon(Icon::Warning), sight.say(heading), sight.say(body));
                View { action, ..View::new(title, content) }
            }
        };
        to.view(task.on_screen(), &view);
    }
}

/// What a program asked for, and where it is.
fn job_of(request: &Request<'_>) -> Result<(Line, Job), Wrong> {
    Ok(match request {
        Request::FileCopy(request) => {
            let job = Job::new(Task::Copy, on_card("to", request.to)?);
            (on_card("path", request.path)?, Job { on_taken: request.on_taken, ..job })
        }
        Request::FileMove(request) => {
            let (path, to) = (on_card("path", request.path)?, on_card("to", request.to)?);
            let job = Job::new(Task::between(&path, &to, request.merge), to);
            (path, Job { on_taken: request.on_taken, ..job })
        }
        Request::FileUnpack(request) => {
            (on_card("path", request.path)?, Job::new(Task::Unpack, on_card("to", request.to)?))
        }
        Request::FilePack(request) => {
            (on_card("path", request.path)?, Job::new(Task::Pack, on_card("to", request.to)?))
        }
        Request::TrashRestore(request) => (Line::of(CARD), Job::new(Task::Restore(request.number), Line::default())),
        Request::DiskMake(DiskMake { megabytes: 0, .. }) => return Err(Wrong::value("megabytes")),
        Request::DiskMake(request) => {
            let (path, task) = (disks::path_of(request.path)?, Task::MakeDisk { megabytes: request.megabytes });
            (path.clone(), Job::new(task, path))
        }
        _ => return Err(ProblemCode::Unsupported.into()),
    })
}

impl Door<Files> for Jobs {
    /// Nothing leads here from outside but a program, which [asks](Door::ask).
    fn open(&self, _: &mut Files, _: To<'_>, _: &mut Us<'_, '_>) -> Option<()> {
        None
    }

    fn ask(&self, area: &mut Files, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), ProblemCode> {
        let (path, job) = job_of(request).map_err(|wrong| around.refuses(wrong))?;
        area.asked(path.as_str(), job, around)
    }

    fn nature(&self, area: &Files) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Files, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(job) = area.job() {
            area.show_job(job, to, sight);
        }
    }

    fn touch(&self, area: &mut Files, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        area.follow(around);
        area.touch_job(touch, is_ok)
    }

    fn end(&self, area: &mut Files, _: &mut Us<'_, '_>) -> Step {
        area.end_job()
    }

    fn stop(&self, area: &mut Files, around: &mut Us<'_, '_>) -> Step {
        area.stop_job(around)
    }

    fn work(&self, area: &Files) -> Option<Work> {
        area.job()?.work(&area.path, &area.parts)
    }

    fn begins(&self, area: &mut Files, _: &Work) {
        if let Screen::Job(job) = &mut area.screen {
            job.begins();
        }
    }

    fn heard(&self, area: &mut Files, _: &Work, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        area.hear_job(told, around)
    }

    fn again(&self, area: &mut Files, around: &mut Us<'_, '_>) -> Step {
        area.again(around)
    }

    fn is_unsaved(&self, area: &Files) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Files) -> JobFound<'a> {
        let Some(Job { task, number, state: State::Done, .. }) = area.job() else { return JobFound::Unknown };
        let (path, number) = (area.path.as_str(), *number);
        match task {
            Task::Copy => JobFound::FileCopy(FileCopyResult { path }),
            Task::Move { .. } => JobFound::FileMove(FileMoveResult { path, renamed: number }),
            Task::Unpack => JobFound::FileUnpack(FileUnpackResult { files: number }),
            Task::Pack => JobFound::FilePack(FilePackResult { files: number }),
            Task::MakeDisk { .. } => JobFound::DiskMake(DiskMakeResult { path }),
            Task::Restore(_) => JobFound::TrashRestore(TrashRestoreResult { path }),
            _ => JobFound::Unknown,
        }
    }
}
