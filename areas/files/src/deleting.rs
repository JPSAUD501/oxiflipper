// SPDX-License-Identifier: GPL-3.0-only

//! The part that deletes something, for this area, for the others and for a program: to the trash or for good. It opens
//! beside whoever asked, as [`errands`](crate::errands) does.

use oxiflipper_design::{Action, Content, Name, Picture, Question, View};
use oxiflipper_protocol::oxi::{FileDeleteResult, TrashEmptyResult};
use oxiflipper_ui::Language;

use crate::names::size;
use crate::show::{DELETE, ONLY_FOR_GOOD, Seen, message};
#[allow(clippy::wildcard_imports, reason = "it is one part of the same thing")]
use crate::*;

const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");

pub struct Deleting;

impl Files {
    fn touch_question(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::Question { ask, selected } = &mut self.screen else { return Change::Stay.into() };
        let count = match ask {
            Ask::Key { .. } => 1,
            Ask::Delete { .. } => 3,
            Ask::ForGood | Ask::Empty { .. } => 2,
        };
        if !is_ok {
            let before = core::mem::replace(selected, step(*selected, count, touch));
            return if before == *selected { Change::Stay } else { Change::Moved }.into();
        }
        let task = match (*ask, *selected) {
            (Ask::Key { fits_trash }, _) => {
                let ask = if fits_trash { Ask::Delete { has_something: false } } else { Ask::ForGood };
                self.screen = Screen::Question { ask, selected: 0 };
                return Change::Opened.into();
            }
            (_, 0) => return self.keep(),
            (Ask::Delete { .. }, 1) => Task::ToTrash,
            (Ask::Empty { .. }, _) => Task::Empty,
            (Ask::Delete { .. } | Ask::ForGood, _) => match self.source {
                Source::Trash { id, .. } => Task::Remove(id),
                _ => Task::Delete,
            },
        };
        self.begin_job(task, Line::default(), around)
    }

    /// A no to the question.
    pub(crate) fn keep(&mut self) -> Step {
        match (&self.screen, self.source) {
            (Screen::Question { ask: Ask::Empty { .. }, .. }, Source::Trash { row, .. }) => self.go(After::Trash(row)),
            _ => self.back_to_menu(),
        }
    }

    fn weighed(&mut self, is_folder: bool, has_something: bool, fits_trash: bool) -> Step {
        self.is_folder = is_folder;
        let ask = match fits_trash {
            _ if names::is_login(self.path.as_str()) => Ask::Key { fits_trash },
            true => Ask::Delete { has_something },
            false => Ask::ForGood,
        };
        self.screen = Screen::Question { ask, selected: 0 };
        Change::Opened.into()
    }

    fn show_question(&self, ask: Ask, selected: usize, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        if let Ask::Key { .. } = ask {
            let heading = sight.say(Both("You may lose your logins", "Você pode perder seus logins"));
            let body =
                Both("Sites that use this key will not let you in", "Sites que usam esta chave não deixam você entrar");
            let action = Some(Action::press(sight.say(Both("Go on", "Continuar"))));
            let content = message(Picture::Icon(Icon::Key), heading, sight.say(body));
            let title = sight.say(Both("Login key", "Chave de login"));
            return to.view("delete-key", &View { action, ..View::new(title, content) });
        }
        let [keep, trash] =
            [Both("Keep", "Manter"), Both("To trash", "À lixeira")].map(|words| Action::press(sight.say(words)));
        // Nothing brings it back, so it is not done with a press too many.
        let [for_good, delete] = [ONLY_FOR_GOOD, DELETE].map(|words| Action::hold(sight.say(words)));
        let (three, two) = ([keep, trash, for_good], [keep, delete]);
        let mut all = Line::default();
        let (title, answers, thing) = match ask {
            Ask::Delete { has_something: true } => {
                (Both("Delete the folder?", "Apagar a pasta?"), &three[..], self.name())
            }
            Ask::Delete { .. } | Ask::Key { .. } => (Both("Delete it?", "Apagar?"), &three[..], self.name()),
            Ask::ForGood => (FOR_GOOD, &two[..], self.name()),
            Ask::Empty { things, bytes } => {
                let size = size(bytes, sight.language());
                let _ = match (things, sight.language()) {
                    (1, Language::English) => write!(all, "1 thing, {}", size.as_str()),
                    (_, Language::English) => write!(all, "{things} things, {}", size.as_str()),
                    (1, Language::Portuguese) => write!(all, "1 coisa, {}", size.as_str()),
                    (_, Language::Portuguese) => write!(all, "{things} coisas, {}", size.as_str()),
                };
                (FOR_GOOD, &two[..], all.as_str())
            }
        };
        let question = Question { icon: Icon::Trash, thing: Name(thing), words: "", by: "", answers, selected };
        to.view("delete", &View::new(sight.say(title), Content::Question(question)));
    }
}

impl Door<Files> for Deleting {
    fn open(&self, area: &mut Files, to: To<'_>, around: &mut Us<'_, '_>) -> Option<()> {
        let To::Errand(Errand::Delete(thing)) = to else { return None };
        area.follow(around);
        area.is_for(thing);
        area.screen = Screen::Weighing;
        Some(())
    }

    fn ask(&self, area: &mut Files, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), ProblemCode> {
        let (path, task) = match request {
            Request::FileDelete(request) => (
                on_card("path", request.path).map_err(|wrong| around.refuses(wrong))?,
                if request.for_good { Task::Delete } else { Task::ToTrash },
            ),
            Request::TrashEmpty(request) => {
                let task = if request.number == 0 { Task::Empty } else { Task::Remove(request.number) };
                (Line::of(CARD), task)
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        area.asked(path.as_str(), Job::new(task, Line::default()), around)
    }

    fn nature(&self, area: &Files) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Files, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &area.screen {
            Screen::Weighing => {
                let content = Content::Loading(sight.say(common::OPENING));
                to.view("delete", &View::new(area.title(sight), content));
            }
            Screen::Question { ask, selected } => area.show_question(*ask, *selected, to, sight),
            Screen::Job(job) => area.show_job(job, to, sight),
            Screen::Note(note, _) => area.show_note(*note, to, sight),
            _ => {}
        }
    }

    fn touch(&self, area: &mut Files, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        area.follow(around);
        let is_back = touch == Touch::Press(Key::Back);
        match &area.screen {
            Screen::Job(_) => area.touch_job(touch, is_ok),
            Screen::Note(note, after) => area.touch_note(*note, *after, touch, is_ok),
            Screen::Question { .. } if is_back => area.keep(),
            _ if is_back => area.back_to_menu(),
            // What came up with a key goes with it.
            Screen::Question { .. } if is_ok || matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => {
                area.touch_question(touch, is_ok, around)
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&self, area: &mut Files, _: &mut Us<'_, '_>) -> Step {
        area.end_job()
    }

    fn stop(&self, area: &mut Files, around: &mut Us<'_, '_>) -> Step {
        match &area.screen {
            Screen::Job(_) => area.stop_job(around),
            Screen::Weighing => area.back_to_menu(),
            _ => Step::Leave,
        }
    }

    fn work(&self, area: &Files) -> Option<Work> {
        match &area.screen {
            Screen::Weighing => Some(Work::Weigh { path: area.path.clone() }),
            Screen::Job(job) => job.work(&area.path, &area.parts),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Files, _: &Work) {
        if let Screen::Job(job) = &mut area.screen {
            job.begins();
        }
    }

    fn heard(&self, area: &mut Files, _: &Work, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        match (&area.screen, told) {
            (Screen::Job(_), told) => area.hear_job(told, around),
            (Screen::Weighing, Told::Found(Found::Weighed { is_folder, has_something, fits_trash })) => {
                area.weighed(is_folder, has_something, fits_trash)
            }
            (Screen::Weighing, Told::Over(Ending::Failed(code))) => {
                let after = area.no_other_kind(code);
                area.fail(code, Note::NotRead(code, Reads::ForQuestion), after)
            }
            _ => Change::Stay.into(),
        }
    }

    fn again(&self, area: &mut Files, around: &mut Us<'_, '_>) -> Step {
        area.again(around)
    }

    fn is_unsaved(&self, area: &Files) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Files) -> JobFound<'a> {
        let Some(Job { task, number, bytes, state: State::Done, .. }) = area.job() else { return JobFound::Unknown };
        match task {
            Task::ToTrash => JobFound::FileDelete(FileDeleteResult { number: *number }),
            Task::Delete => JobFound::FileDelete(FileDeleteResult { number: 0 }),
            Task::Remove(_) | Task::Empty => {
                let freed_kilobytes = bytes.div_ceil(1024).min(u32::MAX.into()) as u32;
                JobFound::TrashEmpty(TrashEmptyResult { freed_kilobytes, left: *number })
            }
            _ => JobFound::Unknown,
        }
    }
}
