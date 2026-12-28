// SPDX-License-Identifier: GPL-3.0-only

//! The part that tells a program what is on the card: what a search finds, the tree of a folder, and the trash.

use oxiflipper_design::{Content, Picture, View};

use crate::show::message;
#[allow(clippy::wildcard_imports, reason = "it is one part of the same thing")]
use crate::*;

pub struct Answers;

impl Files {
    /// What a program wants to know.
    fn tells(&mut self, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), Wrong> {
        let (about, from) = match request {
            Request::FileFind(request) => {
                let folder = on_card("folder", if request.folder.is_empty() { CARD } else { request.folder })?;
                let word = Text::whole(request.text).filter(|word| !word.as_str().is_empty());
                (About::Find { word: word.ok_or(Wrong::value("text"))?, folder }, request.from)
            }
            Request::FileTree(request) => {
                (About::Tree { folder: on_card("folder", request.folder)?, depth: request.depth }, request.from)
            }
            Request::TrashList(request) => (About::Trash, request.from),
            _ => return Err(ProblemCode::Unsupported.into()),
        };
        self.follow(around);
        self.is_about(CARD);
        (self.why, self.begin) = (Why::Program, Begin::Item);
        self.screen = Screen::Answer { about, from, rows: Text::default(), next: 0, is_over: false };
        Ok(())
    }
}

impl Door<Files> for Answers {
    /// Nothing leads here from outside but a program, which [asks](Door::ask).
    fn open(&self, _: &mut Files, _: To<'_>, _: &mut Us<'_, '_>) -> Option<()> {
        None
    }

    fn ask(&self, area: &mut Files, request: &Request<'_>, around: &mut Us<'_, '_>) -> Result<(), ProblemCode> {
        area.tells(request, around).map_err(|wrong| around.refuses(wrong))
    }

    fn nature(&self, area: &Files) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Files, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &area.screen {
            Screen::Note(note, _) => area.show_note(*note, to, sight),
            Screen::Answer { is_over, .. } => {
                let title = sight.say(FILES);
                if *is_over {
                    let heading = sight.say(Both("Files read", "Arquivos lidos"));
                    return to.view("answer", &View::new(title, message(Picture::Icon(Icon::Check), heading, "")));
                }
                let content = Content::Loading(sight.say(Both("Reading files", "Lendo arquivos")));
                to.view("answer", &View { back: Some(sight.say(common::STOP)), ..View::new(title, content) });
            }
            _ => {}
        }
    }

    fn touch(&self, area: &mut Files, touch: Touch, is_ok: bool, _: &mut Us<'_, '_>) -> Step {
        match &area.screen {
            Screen::Note(note, after) => area.touch_note(*note, *after, touch, is_ok),
            _ if touch == Touch::Press(Key::Back) => Step::Leave,
            _ => Change::Stay.into(),
        }
    }

    fn end(&self, _: &mut Files, _: &mut Us<'_, '_>) -> Step {
        Step::Leave
    }

    fn stop(&self, _: &mut Files, _: &mut Us<'_, '_>) -> Step {
        Step::Leave
    }

    fn work(&self, area: &Files) -> Option<Work> {
        let Screen::Answer { about, from, is_over: false, .. } = &area.screen else { return None };
        Some(Work::Answer { about: about.clone(), from: *from })
    }

    fn begins(&self, area: &mut Files, _: &Work) {
        if let Screen::Answer { rows, next, .. } = &mut area.screen {
            (*rows, *next) = (Text::default(), 0);
        }
    }

    fn heard(&self, area: &mut Files, _: &Work, told: Told<Found>, _: &mut Us<'_, '_>) -> Step {
        match (&mut area.screen, told) {
            (Screen::Answer { rows, .. }, Told::Found(Found::Told { path, when, size, id })) => {
                let line = if rows.as_str().is_empty() { "" } else { "\n" };
                let _ = write!(rows, "{line}{}", work::told(path.as_str(), when, size, id).as_str());
                Change::Progress.into()
            }
            (Screen::Answer { next, .. }, Told::Found(Found::Next(from))) => {
                *next = from;
                Change::Stay.into()
            }
            (Screen::Answer { is_over, .. }, Told::Over(Ending::Done)) => {
                *is_over = true;
                Change::Opened.into()
            }
            (Screen::Answer { .. }, Told::Over(Ending::Failed(code))) => {
                area.fail(code, Note::NotRead(code, Reads::ForProgram), After::Leave)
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
        let Screen::Answer { about, rows, next, .. } = &area.screen else { return JobFound::Unknown };
        let rows = FileRows { rows: rows.as_str(), next: *next };
        match about {
            About::Find { .. } => JobFound::FileFind(rows),
            About::Tree { .. } => JobFound::FileTree(rows),
            About::Trash => JobFound::TrashList(rows),
        }
    }
}
