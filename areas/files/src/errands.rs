// SPDX-License-Identifier: GPL-3.0-only

//! The second part, which the other areas ask for: to pick, name, place and delete something. It is as small as it can
//! be, because what whoever asked knows stays in the memory beside it.

use oxiflipper_design::{Action, Content, Label, Name, Picture, Question, Row as Shows, View};
use oxiflipper_protocol::oxi::{FileDeleteResult, TrashEmptyResult};
use oxiflipper_ui::Language;

use crate::names::size;
use crate::show::{DELETE, GO_BACK, Listed, MORE, NAME_TOO_LONG, ONLY_FOR_GOOD, Seen, blank, empty_folder, message};
#[allow(clippy::wildcard_imports, reason = "it is one part of the same thing")]
use crate::*;

const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");

pub struct Errands;

/// `/ext/infrared` of all that is in there, and `/ext/apps_data/findmy` of what is in that one.
fn area_of(folder: &str) -> &str {
    let after = if is_in(folder, "/ext/apps_data") { 3 } else { 2 };
    folder.match_indices('/').nth(after).map_or(folder, |(at, _)| folder.split_at(at).0)
}

impl Files {
    fn back_from_folder(&mut self, kind: Kind) -> Step {
        let is_first = match &self.why {
            Why::Pick(pick) if kind == Kind::Pick => pick.folder == self.folder,
            _ => false,
        };
        match kind {
            _ if !is_first && !self.is_root() => self.go_up(kind),
            Kind::Place(_) => self.back_to_menu(),
            _ => Step::Leave,
        }
    }

    /// OK in the list of a folder.
    fn choose_folder(&mut self, around: &mut Us<'_, '_>) -> Step {
        let Some((kind, picked)) = self.picked() else { return Change::Stay.into() };
        match (kind, picked) {
            (Kind::Place(act), Picked::Front) => {
                let name = split(self.path.as_str()).1;
                // An archive goes into a folder with its name.
                let end = archive_end(name).filter(|_| act == Act::Unpack).map_or(0, str::len);
                let to = join(self.folder.as_str(), &name[..name.len() - end]);
                self.place(act, to, around)
            }
            (Kind::Place(act), Picked::Last) => {
                self.type_name(Naming::NewFolder(Some(act)), "");
                Change::Opened.into()
            }
            (Kind::Pick, Picked::Last) if self.is_root() => Step::Leave,
            (Kind::Pick, Picked::Last) => self.look_above(),
            (_, Picked::Front | Picked::Last) => Step::Give(Answer::Folder(self.folder.clone())),
            (Kind::Pick, Picked::Thing(ThingAt { name, is_folder: false, .. })) => {
                match join(self.folder.as_str(), name.as_str()) {
                    Some(path) => Step::Give(Answer::Path(path)),
                    None => {
                        self.screen = Screen::Note(Note::TooLong, After::Leave);
                        Change::Opened.into()
                    }
                }
            }
            (_, Picked::Thing(thing)) => self.enter(thing.name.as_str(), kind),
        }
    }

    /// Puts it in the folder that is open, under this name.
    fn place(&mut self, act: Act, to: Option<Line>, around: &mut Us<'_, '_>) -> Step {
        let Some(to) = to else {
            self.screen = Screen::Note(Note::TooLong, After::Place(act));
            return Change::Opened.into();
        };
        let task = match act {
            Act::Copy => Task::Copy,
            Act::Move => Task::between(&self.path, &to, false),
            Act::Unpack => Task::Unpack,
        };
        self.begin_job(task, to, around)
    }

    /// The whole path for a name that was typed.
    fn typed(&self, naming: Naming, name: &str) -> Option<Line> {
        let (folder, end) = match naming {
            Naming::Rename => (split(self.path.as_str()).0, self.hidden_end()),
            Naming::New(_) => (self.folder.as_str(), self.hidden_end()),
            Naming::NewDisk { .. } if is_image(name) => (self.folder.as_str(), ""),
            Naming::NewDisk { .. } => (self.folder.as_str(), names::IMAGE),
            Naming::NewFolder(_) | Naming::Find => (self.folder.as_str(), ""),
        };
        let name = Line::from_format(format_args!("{name}{end}"));
        join(folder, name.as_str())
    }

    fn take_name(&mut self, naming: Naming, name: Line, around: &mut Us<'_, '_>) -> Step {
        let Some(path) = self.typed(naming, name.as_str()) else {
            if let Screen::Typing { is_too_long, .. } = &mut self.screen {
                *is_too_long = true;
            }
            return Change::Opened.into();
        };
        match naming {
            Naming::New(act) => return self.place(act, Some(path), around),
            Naming::NewDisk { megabytes } => return self.begin_job(Task::MakeDisk { megabytes }, path, around),
            Naming::Rename if path == self.path => return self.back_to_menu(),
            Naming::Rename if matches!(self.why, Why::Browse) && !self.is_folder && self.has_other_end(&name) => {
                self.screen = Screen::Ending { name, selected: 0 };
                return Change::Opened.into();
            }
            Naming::Rename | Naming::NewFolder(_) | Naming::Find => {}
        }
        self.save_name();
        Change::Moved.into()
    }

    fn has_other_end(&self, name: &Line) -> bool {
        !ending(name.as_str()).eq_ignore_ascii_case(ending(self.path.as_str()))
    }

    /// The keyboard stays until it is on the card.
    fn save_name(&mut self) {
        if let Screen::Typing { is_saving, .. } = &mut self.screen {
            *is_saving = true;
        }
    }

    fn touch_ending(&mut self, touch: Touch, is_ok: bool) -> Step {
        let Screen::Ending { name, selected } = &mut self.screen else { return Change::Stay.into() };
        if !is_ok {
            *selected = step(*selected, 2, touch);
            return Change::Moved.into();
        }
        let (name, keeps) = (name.clone(), *selected == 0);
        let (name, end) = (name.as_str(), ending(self.path.as_str()));
        let stem = &name[..name.len() - ending(name).len()];
        let name = if keeps { Line::from_format(format_args!("{stem}{end}")) } else { Line::of(name) };
        self.type_name(Naming::Rename, name.as_str());
        if self.typed(Naming::Rename, name.as_str()).as_ref() == Some(&self.path) {
            return self.back_to_menu();
        }
        self.save_name();
        Change::Opened.into()
    }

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

    /// The keyboard waits until its name is on the card.
    fn hear_saved(&mut self, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        let Screen::Typing { naming, now, .. } = &mut self.screen else { return Change::Stay.into() };
        let naming = *naming;
        match told {
            Told::Found(Found::Free(path)) => {
                let name = split(path.as_str()).1;
                let name = Line::of(name.strip_suffix(self.hidden_end()).unwrap_or(name));
                if let Screen::Typing { keyboard, is_saving, .. } = &mut self.screen {
                    keyboard.offer(name.as_str());
                    *keyboard = before_ending(keyboard.clone());
                    *is_saving = false;
                }
                Change::Corrected.into()
            }
            Told::Found(Found::Now { path, is_folder, favorite }) => {
                *now = Some(Now { path, is_folder, favorite });
                Change::Stay.into()
            }
            Told::Over(Ending::Done) => {
                match now.take() {
                    Some(Now { path, is_folder, .. }) if naming == Naming::Rename => {
                        around.has_moved(&self.path, &path, is_folder);
                        self.take(path, is_folder, self.source);
                    }
                    Some(Now { path, .. }) => self.folder = path,
                    None => {}
                }
                match naming {
                    Naming::NewFolder(Some(act)) => self.open_list(Kind::Place(act), Seek::Start),
                    Naming::NewFolder(None) => {
                        (self.depth, self.under) = (levels(self.folder.as_str()), Under::Out);
                        self.open_list(Kind::Browse, Seek::Start);
                    }
                    _ => {
                        let state = State::Done;
                        self.screen = Screen::Job(Job { state, ..Job::new(Task::Rename, Line::default()) });
                    }
                }
                Change::Opened.into()
            }
            Told::Over(Ending::Failed(code)) => {
                let after = match naming {
                    Naming::Rename => self.no_other_kind(code),
                    naming => self.after_typing(naming),
                };
                if let Screen::Typing { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                self.fail(code, Note::NotSaved(code, naming), after)
            }
            _ => Change::Stay.into(),
        }
    }

    fn show_folder(&self, list: &List, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let kind = list.kind;
        let is_place = matches!(kind, Kind::Place(_));
        let title: Label<'_> = match &self.why {
            Why::Pick(pick) if !is_place => pick.title.label(sight.language()),
            _ if self.is_root() => sight.say(card::TITLE).into(),
            _ => Name(split(self.folder.as_str()).1).into(),
        };
        let act = |words: Both| Shows::of(Action::press(sight.say(words)).commits());
        let row = |on: On<'_>, show: show::ShowRow<'_>| match (on, kind) {
            (On::Thing(thing), _) => self.show_thing(&thing, list, show, sight),
            (On::Front, Kind::Place(Act::Copy)) => show(act(Both("Copy here", "Copiar aqui"))),
            (On::Front, Kind::Place(Act::Move)) => show(act(Both("Move here", "Mover aqui"))),
            (On::Front, Kind::Place(Act::Unpack)) => show(act(Both("Unpack here", "Extrair aqui"))),
            (On::Front, _) => {
                let words = sight.say(Both("Use this", "Usar esta"));
                show(Shows::new(words, Action::press(sight.say(common::USE))).icon(Icon::Check));
            }
            _ => show(Shows::of(Action::press(sight.say(Do::NewFolder.words())))),
        };
        let kinds;
        let (empty, action) = match &self.why {
            Why::Pick(pick) if !is_place => {
                kinds = nothing_for(pick, sight.language());
                let body = sight.say(Both("Look in another folder", "Procure em outra pasta"));
                let out = if self.is_root() { common::CLOSE } else { Both("Up", "Subir") };
                (blank(Picture::Icon(Icon::Folder), kinds.as_str(), body), Some(out))
            }
            _ => (empty_folder(sight), Some(MORE)),
        };
        let is_of_title = is_place && !self.is_root();
        let name = if is_place { "place" } else { "pick" };
        self.show_rows(list, &Listed { name, title, is_of_title, row: &row, empty, action }, to, sight);
    }

    fn show_ending(&self, name: &Line, selected: usize, to: &mut Shown<'_>, sight: Seen<'_, '_>) {
        let end = ending(self.path.as_str());
        let keep = match sight.language() {
            _ if end.is_empty() => Line::of(sight.say(Both("Keep it", "Manter"))),
            Language::English => Line::from_format(format_args!("Keep {end}")),
            Language::Portuguese => Line::from_format(format_args!("Manter {end}")),
        };
        let answers = [Action::press(keep.as_str()).commits(), Action::press(sight.say(Both("Change it", "Mudar")))];
        let (icon, thing) = (Icon::Pencil, Name(name.as_str()));
        let question = Question { icon, thing, words: "", by: "", answers: &answers, selected };
        let title = sight.say(Both("Change the type?", "Mudar o tipo?"));
        to.view("name.type", &View::new(title, Content::Question(question)));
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

/// What a list to pick from says that has nothing in it.
fn nothing_for(pick: &Pick, language: Language) -> Line {
    if let Some(words) = &pick.empty {
        return Line::of(words.of(language));
    }
    let mut all = Line::default();
    for (at, end) in pick.files.all().enumerate() {
        let _ = write!(all, "{}{end}", if at == 0 { "" } else { ", " });
    }
    match (all.as_str(), language) {
        ("" | Kinds::ANY, _) => Line::of(Both("None here", "Nenhum aqui").of(language)),
        (all, Language::English) => Line::from_format(format_args!("No {all} file here")),
        (all, Language::Portuguese) => Line::from_format(format_args!("Nenhum {all} aqui")),
    }
}

impl Door<Files> for Errands {
    fn open(&self, area: &mut Files, to: To<'_>, around: &mut Us<'_, '_>) -> Option<()> {
        let To::Errand(errand) = to else { return None };
        area.follow(around);
        match errand {
            Errand::Pick(pick) => {
                area.is_about(CARD);
                area.begin = Begin::Item;
                let mut pick = pick.clone();
                let (folder, name) = split(pick.folder.as_str());
                if folder.is_empty() || !pick.files.have(name) {
                    area.folder = pick.folder.clone();
                    area.open_list(Kind::Pick, Seek::Start);
                } else {
                    area.folder = Line::of(folder);
                    area.mark(pick.folder.as_str(), false);
                    area.open_list(Kind::Pick, Seek::Mark);
                    pick.folder = Line::of(area_of(folder));
                }
                area.why = Why::Pick(pick);
            }
            Errand::Delete(thing) => {
                area.is_for(thing);
                area.screen = Screen::Weighing;
            }
            Errand::Name(thing) => {
                area.is_for(thing);
                area.type_name(Naming::Rename, split(thing.path.as_str()).1);
            }
            Errand::Place(thing) => {
                area.is_for(thing);
                area.begin_place(Act::Move);
            }
            Errand::Details(_) | Errand::PickMod | Errand::DeleteMod(_) => return None,
        }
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
            Screen::List(list) => area.show_folder(list, to, sight),
            Screen::Typing { is_too_long: true, .. } => {
                let heading = sight.say(NAME_TOO_LONG);
                let body = sight.say(Both("Use a shorter one", "Use um mais curto"));
                let action = Some(Action::press(sight.say(GO_BACK)));
                let content = message(Picture::Icon(Icon::Warning), heading, body);
                to.view("name.too-long", &View { action, ..View::new(area.title(sight), content) });
            }
            Screen::Typing { naming, keyboard, .. } => show::keyboard(*naming, keyboard, to, sight),
            Screen::Ending { name, selected } => area.show_ending(name, *selected, to, sight),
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
            Screen::Typing { .. } => area.touch_keyboard(touch, is_ok, around, Files::take_name),
            Screen::Job(_) => area.touch_job(touch, is_ok),
            Screen::Note(note, after) => area.touch_note(*note, *after, touch, is_ok),
            Screen::List(list) if is_back => area.back_from_folder(list.kind),
            Screen::Question { .. } if is_back => area.keep(),
            _ if is_back => area.back_to_menu(),
            // What came up with a key goes with it.
            _ if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Change::Stay.into(),
            Screen::List(_) if is_ok => area.choose_folder(around),
            Screen::List(_) => area.move_in_list(touch),
            Screen::Question { .. } => area.touch_question(touch, is_ok, around),
            Screen::Ending { .. } => area.touch_ending(touch, is_ok),
            _ => Change::Stay.into(),
        }
    }

    fn end(&self, area: &mut Files, _: &mut Us<'_, '_>) -> Step {
        area.end_job()
    }

    fn stop(&self, area: &mut Files, around: &mut Us<'_, '_>) -> Step {
        match &mut area.screen {
            Screen::List(list) if list.was_there => {
                list.seek = None;
                Change::Stay.into()
            }
            Screen::Typing { is_saving, .. } => {
                *is_saving = false;
                Change::Moved.into()
            }
            Screen::Job(_) => area.stop_job(around),
            Screen::Weighing => area.back_to_menu(),
            _ => Step::Leave,
        }
    }

    fn work(&self, area: &Files) -> Option<Work> {
        match &area.screen {
            Screen::List(list) => Some(area.reads_folder(list.kind, list.seek?)),
            Screen::Typing { naming, keyboard, is_saving: true, .. } => {
                let path = area.typed(*naming, keyboard.text())?;
                match naming {
                    Naming::Rename => Job::new(Task::Rename, path).work(&area.path, &area.parts),
                    _ => Some(Work::MakeFolder { path }),
                }
            }
            Screen::Weighing => Some(Work::Weigh { path: area.path.clone() }),
            Screen::Job(job) => job.work(&area.path, &area.parts),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Files, _: &Work) {
        match &mut area.screen {
            Screen::Job(job) => job.begins(),
            Screen::Typing { now, .. } => *now = None,
            _ => {}
        }
    }

    fn heard(&self, area: &mut Files, _: &Work, told: Told<Found>, around: &mut Us<'_, '_>) -> Step {
        match (&area.screen, told) {
            (Screen::List(_), told) => area.hear_list(told),
            (Screen::Job(_), told) => area.hear_job(told, around),
            (Screen::Typing { .. }, told) => area.hear_saved(told, around),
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
