// SPDX-License-Identifier: GPL-3.0-only

//! What the device asks of the area, for each of its screens.

use oxiflipper_design::{Signal, Typing};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, Reply, Request, ScriptCheckResult, ScriptListResult, ScriptOutputResult, ScriptRunResult,
    ScriptRunResultEnd as ScriptEnd, ScriptTryResult,
};
use oxiflipper_ui::{
    Answer, Area, At, Card, End, Ending, Entry as Place, Kinds, Nature, Pick, Returned, Says, Spot, Title, To, Told,
};

use crate::view::commands;
use crate::work::Fits;
use crate::*;

impl Area for Scripts {
    const CARD: Card = Card {
        name: "scripts",
        title: words::SCRIPTS,
        icon: Icon::Program,
        is_in_menu: true,
        entries: &[Place { name: "try", words: words::TRY }, Place { name: "manage", words: words::MANAGE }],
        files: PROGRAMS.1,
        operations: &[
            Operation::ScriptRun,
            Operation::ScriptTry,
            Operation::ScriptList,
            Operation::ScriptCheck,
            Operation::ScriptOutput,
            Operation::ScriptGoOn,
            Operation::ScriptEnd,
        ],
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<Self> {
        let new = |screen, body| Self {
            last: around.options.last.clone(),
            ..Self::new(screen, From::Outside, Line::default(), body)
        };
        let list = |from, folder: &str, row: Option<usize>| {
            let mut area = new(Self::list(0), Body::Nothing);
            area.open_list(from, Way::whole(folder)?, row.unwrap_or(0));
            Some(area)
        };
        match to {
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) if is(path, PROGRAMS) => {
                let mut area = new(Screen::Script, Body::Nothing);
                area.open_script(Line::whole(path)?);
                Some(area)
            }
            To::Screen(At { entry: "", about, row }) => list(From::List, about, row),
            To::Screen(At { entry: "manage", about, row }) => list(From::Manage, about, row),
            To::Screen(At { entry: "try", .. }) => {
                let mut area = new(Screen::Try, Body::Nothing);
                area.open_try("");
                Some(area)
            }
            // To run one needs a yes for what its page says.
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(_) => None,
        }
    }

    fn nature(&self) -> Nature {
        let is_page = |view: &View| view.shows.what == work::Screen::Printed;
        // The person said yes to that, and sees it for as long as the script may do it.
        let sends = matches!(self.screen, Screen::Running | Screen::Tried { is_over: false })
            || matches!(self.work(), Some(Work::Run(_)));
        let says = match (&self.screen, &self.body) {
            _ if sends && self.run.uses.need_yes() => Says::Signal(Signal::Sending),
            (Screen::Running, Body::View(view)) if !is_page(view) => Says::Nothing,
            (Screen::Running | Screen::Tried { is_over: false }, _) => Says::Signal(Signal::Working),
            (Screen::Ended { line: None, .. }, _) => Says::Signal(Signal::Done),
            (Screen::Failed | Screen::Problem { .. }, _) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let is_short = matches!(self.screen, Screen::Ended { line: Some(_), has_printed: false });
        Nature { says, end: is_short.then_some(End::Screen(1000)), ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = name_of(self.run.path.as_str());
        let title = Name(name);
        match (&self.screen, &self.body) {
            (Screen::List { state: Some(Ok(())), selected, first }, _) => self.show_list(*selected, *first, to, sight),
            (Screen::List { state, .. }, _) => {
                let (name, title) = self.title(sight);
                let content = match state {
                    Some(Err(_)) => Content::Message(message(Icon::SdCard, sight.say(words::NOT_READ), "")),
                    _ => Content::Loading(sight.say(common::OPENING)),
                };
                to.view(name, &Picturing::new(title, content));
            }
            (Screen::Item { selected }, _) => self.show_item(*selected, to, sight),
            (Screen::Copies, _) => {
                to.view("copies", &Picturing::new(title, Content::Loading(sight.say(words::COPYING))));
            }
            (Screen::Script, Body::Text(window)) => self.show_script(window, to, sight),
            (Screen::Waits { is_ending: true, .. } | Screen::Paused { is_ending: true, .. }, _) => {
                to.view("ending", &Picturing::new(title, Content::Loading(sight.say(words::ENDING))));
            }
            (Screen::Waits { other, .. }, _) => {
                let message = message(Icon::Stop, sight.say(words::ANOTHER_WAITS), sight.say(words::IT_ENDS_FIRST));
                let action = Some(Action::press(sight.say(words::END_IT)).commits());
                let title = Name(name_of(other.as_str()));
                to.view("waits", &Picturing { action, ..Picturing::new(title, Content::Message(message)) });
            }
            (Screen::DoesNotFit(fits), _) => {
                let lacks;
                let heading = match fits {
                    Fits::Newer(..) => sight.say(words::FOR_A_NEWER),
                    Fits::Older(..) => sight.say(words::FOR_AN_OLDER),
                    Fits::Lacks(what) => {
                        let needs = sight.say(Both("It needs", "Precisa de"));
                        lacks = Line::from_format(format_args!("{needs} {}", what.as_str()));
                        lacks.as_str()
                    }
                };
                let message = message(Icon::Warning, heading, sight.say(words::MAY_NOT_WORK));
                let action = Some(self.runs(sight.say(words::RUN_ANYWAY)));
                let more = Some(sight.say(common::DETAILS));
                to.view("fit", &Picturing { action, more, ..Picturing::new(title, Content::Message(message)) });
            }
            (Screen::FitDetails(fits, scroll), _) => {
                let (first, wanted) = match fits {
                    Fits::Newer(major, minor) | Fits::Older(major, minor) => {
                        (words::WANTS, Line::from_format(format_args!("{major}.{minor}")))
                    }
                    Fits::Lacks(what) => (words::LACKS, Line::of(what.as_str())),
                };
                let facts = [Fact::new(sight.say(first), wanted.as_str()), Fact::new(sight.say(words::HERE), "1.0")];
                let count = if matches!(fits, Fits::Lacks(_)) { 1 } else { 2 };
                let details = Details { facts: &facts[..count], scroll };
                to.view("fit.details", &Picturing::new(title, Content::Details(details)));
            }
            (Screen::Picks { .. }, _) => {
                let message = message(Icon::File, sight.say(words::CHOOSE_A_FILE), "");
                let action = Some(Action::press(sight.say(common::OPEN)));
                to.view("file", &Picturing { action, ..Picturing::new(title, Content::Message(message)) });
            }
            (Screen::Running, _) if let Some(percent) = self.read => {
                let message = Message {
                    progress: Some(Progress::Known(percent)),
                    ..message(Icon::Program, sight.say(common::OPENING), "")
                };
                let back = Some(sight.say(words::PAUSE));
                to.view("run", &Picturing { back, ..Picturing::new(title, Content::Message(message)) });
            }
            (Screen::Running, Body::View(view)) => view.show(name, to, sight),
            (Screen::Paused { selected, .. }, _) => self.show_paused(*selected, to, sight),
            (Screen::Ended { line, has_printed }, _) => self.show_ended(*line, *has_printed, to, sight),
            (_, Body::Report(wrong, window)) => self.show_report(wrong, window.as_ref(), to, sight),
            (Screen::Lines { selected }, Body::Lines(lines)) => {
                let open = Action::press(sight.say(common::OPEN));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at.checked_sub(1) {
                    None => show(Row::new(sight.say(words::NEW_LINE), open)),
                    Some(at) => show(Row::new(Name(lines.all().nth(at).unwrap_or("")), open)),
                };
                let list = List { count: 1 + lines.all().count(), selected: *selected, row: &row, empty: None };
                to.view("try.lines", &Picturing::new(sight.say(words::TRY), Content::List(list)));
            }
            (Screen::TrySends(scroll), _) => {
                let notes = self.notes(sight);
                let content = Content::Page(Page { notes: notes.as_str(), ..Page::new("", scroll) });
                let action = Some(self.runs(sight.say(words::RUN)));
                to.view("try.sends", &Picturing { action, ..Picturing::new(Name(self.run.typed.as_str()), content) });
            }
            (Screen::Try, Body::Typing(keyboard, _)) => {
                let content = Content::Keyboard { keyboard, words: commands(sight, words::RUN) };
                to.view("try", &Picturing::new(sight.say(words::TRY), content));
            }
            (Screen::Tried { is_over: true }, Body::Tried(Tried { window, wrong, .. }))
                if !window.is_empty() || wrong.is_some() =>
            {
                let action = Some(Action::press(sight.say(words::NEXT)));
                let reason = wrong.as_ref().map(|(why, about)| reason(*why, about.as_str(), sight.language()));
                let notes = reason.as_ref().map_or("", |reason| reason.as_str());
                let content = Content::Page(Page { notes, ..window.page(Reading::Columns) });
                to.view("tried", &Picturing { action, ..Picturing::new(sight.say(words::TRY), content) });
            }
            (Screen::Tried { is_over: true }, Body::Tried(_)) => {
                let message = message(Icon::Program, sight.say(words::FINISHED), sight.say(words::TO_THE_END));
                let action = Some(Action::press(sight.say(words::NEXT)));
                let view = Picturing::new(sight.say(words::TRY), Content::Message(message));
                to.view("tried", &Picturing { action, ..view });
            }
            (Screen::Tried { .. }, _) => {
                let message = message(Icon::Program, sight.say(words::RUNNING), "");
                let view = Picturing::new(sight.say(words::TRY), Content::Message(message));
                to.view("trying", &Picturing { back: Some(sight.say(common::STOP)), ..view });
            }
            (Screen::Problem { why }, _) => {
                let message = message(Icon::Warning, sight.say(words::DOES_NOT_OPEN), sight.say(*why));
                let content = Content::Message(message);
                let view = if name.is_empty() {
                    Picturing::new(sight.say(words::SCRIPTS), content)
                } else {
                    Picturing::new(title, content)
                };
                to.view("problem", &view);
            }
            // Each of these always has its body with it.
            (
                Screen::Script
                | Screen::Running
                | Screen::Try
                | Screen::Lines { .. }
                | Screen::Failed
                | Screen::Details(_)
                | Screen::Printed
                | Screen::LineOf,
                _,
            ) => {}
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let is_down = touch == Touch::Press(Key::Down);
        match &mut self.screen {
            Screen::List { .. } if is_back => {
                // From a folder to the one that it is in, and from what is managed to all of them.
                if !self.is_root() {
                    let folder = self.folder.as_str();
                    let above = Way::of(folder.rsplit_once('/').map_or("", |(above, _)| above));
                    self.open_list(self.from, above, 0);
                } else if self.from == From::Manage {
                    self.open_list(From::List, Way::default(), 0);
                } else {
                    return Step::Leave;
                }
                Change::Returned.into()
            }
            Screen::List { selected, first, state: Some(Ok(())) } => {
                let (selected, first) = (*selected, *first);
                self.touch_list(selected, first, touch, is_ok, &|screen| around.has(screen))
            }
            Screen::Item { selected } if !is_back => {
                let selected = *selected;
                self.touch_item(selected, touch, is_ok, around)
            }
            Screen::Script if is_ok => {
                // A path that does not fit there is not the first one next time.
                self.last = Text::whole(self.run.path.as_str()).unwrap_or_default();
                around.options.last = self.last.clone();
                self.run(true)
            }
            Screen::Waits { is_ending, .. } if is_ok => {
                *is_ending = true;
                Change::Opened.into()
            }
            Screen::DoesNotFit(_) if is_ok => {
                self.screen = Screen::Running;
                self.run.said.push(Act::Anyway);
                Change::Opened.into()
            }
            Screen::DoesNotFit(fits) if is_down => {
                self.screen = Screen::FitDetails(fits.clone(), Scroll::default());
                Change::Opened.into()
            }
            // The script waits for an answer, and has to end.
            Screen::DoesNotFit(_) if is_back => {
                self.screen = Screen::Waits { other: self.run.path.clone(), is_ending: true };
                Change::Returned.into()
            }
            Screen::FitDetails(fits, _) if is_back => {
                self.screen = Screen::DoesNotFit(fits.clone());
                Change::Returned.into()
            }
            Screen::FitDetails(_, scroll) | Screen::Details(scroll) if !is_back && !is_ok => {
                scroll.touch(touch);
                Change::Moved.into()
            }
            Screen::Picks { folder, files } if is_ok => {
                let title = Title::Ours(words::CHOOSE_A_FILE);
                let (files, folder) = (Kinds::new(&[files.as_str()]).unwrap_or_default(), folder.clone());
                let pick = Pick { title, files, takes_folder: false, folder };
                Step::Go(Route::Errand(Errand::Pick(pick)))
            }
            Screen::Picks { .. } if is_back => {
                self.screen = Screen::Running;
                self.run.said.push(Act::Picked(false));
                Change::Returned.into()
            }
            Screen::Running => self.touch_running(touch, is_ok, around),
            Screen::Paused { is_ending: true, .. } if !is_back => Change::Stay.into(),
            Screen::Paused { selected, is_ending } if self.hears_back && !is_back => match (is_ok, *selected) {
                (true, 0) => {
                    self.waiting.push(Act::Before);
                    self.run(false)
                }
                (true, 1) => self.run(false),
                (true, _) => {
                    *is_ending = true;
                    Change::Moved.into()
                }
                (false, _) => {
                    *selected = step(*selected, 3, touch);
                    Change::Moved.into()
                }
            },
            Screen::Paused { is_ending, .. } if is_ok => {
                *is_ending = true;
                Change::Moved.into()
            }
            Screen::Paused { .. } if touch == Touch::Press(Key::Right) => self.run(false),
            Screen::Ended { line, has_printed } => {
                let is_short = line.is_some() && !*has_printed && matches!(touch, Touch::Press(_));
                if is_ok || is_back || is_short {
                    return self.back_to_script();
                }
                self.scroll(touch)
            }
            Screen::Failed if is_ok => self.show_of_report(Screen::LineOf, None),
            Screen::Failed if is_down => self.show_of_report(Screen::Details(Scroll::default()), None),
            Screen::Failed if is_back => self.back_to_script(),
            Screen::Details(_) if is_ok => self.show_of_report(Screen::Printed, Some(Window::end())),
            Screen::Printed if is_back => {
                self.show_of_report(Screen::Details(Scroll::default()), None);
                Change::Returned.into()
            }
            Screen::Details(_) | Screen::LineOf if is_back => {
                self.show_of_report(Screen::Failed, None);
                Change::Returned.into()
            }
            Screen::Lines { selected } if !is_back => {
                let Body::Lines(lines) = &self.body else { return Change::Stay.into() };
                let count = 1 + lines.all().count();
                let at = within(*selected, count);
                if is_ok {
                    let line = at
                        .checked_sub(1)
                        .map_or(Text::default(), |at| Text::<64>::of(lines.all().nth(at).unwrap_or("")));
                    return self.open_try(line.as_str());
                }
                if let Touch::Press(_) | Touch::Repeat(_) = touch {
                    *selected = leap(at, count, touch);
                }
                Change::Moved.into()
            }
            Screen::TrySends(_) if is_ok => self.run_line(),
            // It is there to be changed.
            Screen::TrySends(_) if is_back => {
                let line = self.run.typed.clone();
                self.open_try(line.as_str());
                Change::Returned.into()
            }
            Screen::TrySends(scroll) => {
                scroll.touch(touch);
                Change::Moved.into()
            }
            Screen::Try => {
                let Body::Typing(keyboard, _) = &mut self.body else { return Change::Stay.into() };
                match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.open_lines(),
                    Typing::Saved => {
                        self.run.typed = Line::of(keyboard.text());
                        self.try_line()
                    }
                }
            }
            Screen::Tried { is_over: true } if is_ok => self.open_try(""),
            Screen::Tried { .. } if is_back => self.open_lines(),
            _ if is_back => self.leave(),
            _ if is_ok => Change::Stay.into(),
            _ => self.scroll(touch),
        }
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        self.back_to_script()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match self.screen {
            Screen::Tried { .. } => _ = self.open_try_again(),
            Screen::Copies => self.screen = Screen::Item { selected: 0 },
            Screen::Paused { is_ending: true, .. } => return self.end_with(Some(0), false),
            _ => self.screen = Screen::Paused { selected: 0, is_ending: false },
        }
        Change::Returned.into()
    }

    fn work(&self) -> Option<Work> {
        let path = &self.run.path;
        let read = |window: &Window| Some(Work::Read { path: path.clone(), from: window.wants()? });
        let printed = |window: &Window| Some(Work::Printed { from: window.wants()? });
        match (&self.screen, &self.body) {
            (Screen::List { state: None, .. }, _) => {
                // Only the first list has one over the others.
                let is_first = self.is_root() && self.from == From::List;
                let last = if is_first { self.last.clone() } else { Text::default() };
                Some(Work::List { folder: self.folder.clone(), last })
            }
            (Screen::Copies, _) => Some(Work::Copy { path: path.clone() }),
            (Screen::Script, Body::Text(window)) => read(window),
            (Screen::LineOf, Body::Report(wrong, None)) => Some(Work::Find { path: path.clone(), line: wrong.line }),
            (Screen::LineOf, Body::Report(_, Some(window))) => read(window),
            (Screen::Printed, Body::Report(_, Some(window)))
            | (Screen::Ended { .. }, Body::Text(window))
            | (Screen::Tried { is_over: true }, Body::Tried(Tried { window, .. })) => printed(window),
            (Screen::Tried { is_over: false }, _) => {
                Some(Work::Try { line: self.run.typed.clone(), count: self.run.turn, uses: self.run.uses })
            }
            (Screen::Paused { is_ending: true, .. } | Screen::Waits { is_ending: true, .. }, _) => Some(Work::End),
            (Screen::Running, Body::View(view)) => Some(Work::Run(Run { look: view.look(), ..self.run.clone() })),
            (Screen::DoesNotFit(_) | Screen::FitDetails(..) | Screen::Picks { .. }, _) => {
                Some(Work::Run(self.run.clone()))
            }
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        match (work, &mut self.body) {
            (Work::List { .. }, body) => *body = Body::Entries(Entries::new()),
            (_, Body::Text(window) | Body::Tried(Tried { window, .. }) | Body::Report(_, Some(window))) => {
                window.begins()
            }
            (_, Body::View(view)) => view.begins(),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        match (work, told) {
            (Work::List { .. }, Told::Found(found)) => {
                match (found, &mut self.screen, &mut self.body) {
                    (Found::First { path, is_paused }, Screen::List { first, .. }, _) => {
                        *first = if is_paused { First::Paused } else { First::Ran };
                        self.run.path = path;
                    }
                    (Found::Entry { name, sort }, _, Body::Entries(entries)) => entries.push(name.as_str(), sort),
                    _ => {}
                }
                Change::Stay.into()
            }
            // It is read again when the card is back.
            (Work::List { .. }, Told::Over(Ending::Failed(code))) if let Some(trouble) = trouble(code) => trouble,
            (Work::List { .. }, Told::Over(ending)) => {
                if let Screen::List { state, .. } = &mut self.screen {
                    *state = Some(match ending {
                        Ending::Done => Ok(()),
                        Ending::Stopped => Err(ProblemCode::Stopped),
                        Ending::Failed(code) => Err(code),
                    });
                }
                Change::Opened.into()
            }
            (Work::Read { .. } | Work::Find { .. } | Work::Printed { .. }, told) => self.hear_text(told),
            (Work::Copy { .. }, Told::Found(Found::Copied(path))) => {
                self.run.path = path;
                self.screen = Screen::Item { selected: 0 };
                Change::Opened.into()
            }
            (Work::Copy { .. }, Told::Over(Ending::Failed(code))) => {
                self.screen = Screen::Item { selected: 0 };
                self.fail(code)
            }
            (Work::Run(_), Told::Progress { done, total }) => {
                self.read = (total > 0).then(|| (u64::from(done) * 100 / u64::from(total)) as u8);
                Change::Stay.into()
            }
            (Work::Run(_), Told::Found(found)) => self.hear_running(found),
            // How it ended came before that.
            (Work::Run(_), Told::Over(_)) if self.is_over() => Change::Stay.into(),
            (Work::Run(_), Told::Over(Ending::Done)) => self.end_with(None, false),
            (Work::Run(_), Told::Over(Ending::Failed(code))) => self.fail(code),
            (Work::Run(_), Told::Over(Ending::Stopped)) => {
                self.screen = Screen::Paused { selected: 0, is_ending: false };
                Change::Opened.into()
            }
            (Work::End, Told::Over(ending)) if matches!(self.screen, Screen::Waits { .. }) => {
                if let (Ending::Stopped, Screen::Waits { is_ending, .. }) = (ending, &mut self.screen) {
                    *is_ending = false;
                    return Change::Returned.into();
                }
                // Another one was in the way of a line, and not of a script.
                if self.run.path.as_str().is_empty() {
                    return self.open_try_again();
                }
                self.back_to_script()
            }
            (Work::End, _) if matches!(self.screen, Screen::Waits { .. }) => Change::Stay.into(),
            (Work::End, Told::Found(Found::Ended { line, has_printed })) => self.end_with(Some(line), has_printed),
            (Work::End, Told::Over(_)) => self.end_with(Some(0), false),
            (Work::Try { .. }, Told::Found(Found::Wrong(wrong))) => {
                if let Body::Tried(tried) = &mut self.body {
                    tried.wrong = Some((wrong.why, wrong.about));
                }
                Change::Stay.into()
            }
            (Work::Try { .. }, Told::Found(found)) => self.hear_text(Told::Found(found)),
            (Work::Try { .. }, Told::Over(ending)) => {
                match ending {
                    Ending::Stopped => _ = self.open_try_again(),
                    Ending::Failed(code) => return self.fail(code),
                    Ending::Done => self.screen = Screen::Tried { is_over: true },
                }
                if let Body::Tried(Tried { window, .. }) = &mut self.body {
                    window.is_done();
                }
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match (with, &self.screen) {
            (Returned::Answer(Answer::Path(path)), Screen::Item { .. }) => self.run.path = path.clone(),
            (Returned::Answer(Answer::Trashed(_) | Answer::Deleted), Screen::Item { .. }) => {
                self.open_list(self.from, self.folder.clone(), self.row);
            }
            // The script stood while the list of files was there, and only a key makes it go on.
            (Returned::Answer(Answer::Path(path)), Screen::Picks { .. }) => {
                self.run.typed = path.clone();
                self.waiting.push(Act::Picked(true));
                self.screen = Screen::Paused { selected: 0, is_ending: false };
            }
            (Returned::Left, Screen::Picks { .. }) => {
                self.waiting.push(Act::Picked(false));
                self.screen = Screen::Paused { selected: 0, is_ending: false };
            }
            (Returned::NotOpened(code), _) => {
                let why = if code == ProblemCode::TooManyOpen { common::TOO_MANY } else { Both("", "") };
                self.screen = Screen::Problem { why };
                return Change::Opened.into();
            }
            (Returned::Left | Returned::Answer(_), _) => {}
        }
        Change::Returned.into()
    }

    fn fold(&self) -> Option<Spot> {
        let list = |name, selected: usize| Some(Spot::new(name).about(Line::of(self.folder.as_str())).on_row(selected));
        match (&self.screen, self.from) {
            (Screen::List { selected, .. }, From::Manage) => list("scripts.manage", *selected),
            (Screen::List { selected, .. }, _) => list("scripts", *selected),
            // The one that is paused is there again when its page opens.
            (Screen::Script | Screen::Paused { .. }, From::Outside) => {
                Some(Spot::new("scripts").about(self.run.path.clone()))
            }
            _ => None,
        }
    }

    fn ask(request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<Self, ProblemCode> {
        let mut area = Self::new(Screen::Running, From::Outside, Line::default(), Body::View(View::new(printed())));
        // Another number than the one that an area before this had.
        area.run.turn = around.now;
        // Whoever paired the program let it send, and its page is not there to say more.
        area.run.uses = Uses::ALL;
        match request {
            Request::ScriptRun(asked) => {
                if !is(asked.path, PROGRAMS) {
                    return Err(ProblemCode::Unsupported);
                }
                area.run.path = Line::whole(asked.path).ok_or(ProblemCode::Invalid)?;
                area.run.is_sure = asked.anyway;
            }
            Request::ScriptGoOn(asked) => {
                area.run.path = Line::whole(asked.path).ok_or(ProblemCode::Invalid)?;
                area.run.is_new = false;
            }
            Request::ScriptTry(asked) => {
                area.run.typed = Line::whole(asked.line).ok_or(ProblemCode::Invalid)?;
                area.run_line();
            }
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(area)
    }

    fn does(request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
        Some(match request {
            Request::ScriptList(asked) => {
                let folder = Way::whole(asked.folder.trim_end_matches('/')).ok_or(ProblemCode::Invalid);
                folder.map(|folder| Work::Paths { folder, from: asked.after })
            }
            Request::ScriptCheck(asked) if !is(asked.path, PROGRAMS) => Err(ProblemCode::Unsupported),
            Request::ScriptCheck(asked) => {
                Line::whole(asked.path).map(|path| Work::Check { path }).ok_or(ProblemCode::Invalid)
            }
            Request::ScriptEnd => Ok(Work::End),
            _ => return None,
        })
    }

    fn gave(found: &Found) -> JobFound<'_> {
        match found {
            Found::Listed(listed) => JobFound::ScriptList(ScriptListResult {
                paths: listed.paths(),
                next: listed.next,
                paused: listed.paused.as_str(),
            }),
            Found::Checked(checked) => {
                let Checked { uses, is_paused, is_read, line, about } = checked;
                JobFound::ScriptCheck(ScriptCheckResult {
                    types: uses.have(Use::Typing),
                    transmits: uses.have(Use::Radio),
                    sends_bluetooth: uses.have(Use::Beacon),
                    gives_power: uses.have(Use::Power),
                    changes_files: uses.have(Use::Files),
                    shows_drive: uses.have(Use::Drive),
                    uses_pins: uses.have(Use::Pins),
                    has_more: uses.have(Use::Unsaid),
                    is_paused: *is_paused,
                    is_checked: *is_read,
                    line: *line,
                    about: about.as_str(),
                })
            }
            Found::Ended { line, .. } => {
                JobFound::ScriptEnd(ScriptRunResult { end: ScriptEnd::Ended, line: *line, about: "" })
            }
            _ => JobFound::Unknown,
        }
    }

    fn answer(&self, request: &Request<'_>, _: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        if !matches!(request, Request::ScriptOutput) {
            return false;
        }
        let window = match &self.body {
            Body::View(view) => view.printed(),
            Body::Text(window) | Body::Tried(Tried { window, .. }) | Body::Report(_, Some(window))
                if !matches!(self.screen, Screen::Script) =>
            {
                Some(window)
            }
            _ => None,
        };
        let (end, line, about) = self.state();
        let (text, from) = window.map_or(("", 0), |window| last(window.text(), window.from()));
        let path = self.run.path.as_str();
        give(Reply::ScriptOutput(ScriptOutputResult { path, end, line, about, printed: text, from: from as u32 }));
        true
    }

    fn found(&self) -> JobFound<'_> {
        let (end, line, about) = self.state();
        match (&self.screen, &self.body) {
            (_, Body::Tried(Tried { window, .. })) => {
                JobFound::ScriptTry(ScriptTryResult { end, about, printed: last(window.text(), 0).0 })
            }
            _ => JobFound::ScriptRun(ScriptRunResult { end, line, about }),
        }
    }

    fn is_unsaved(&self) -> bool {
        match (&self.screen, &self.body) {
            // It would end with nobody there to hear of it.
            (Screen::Running, _) => true,
            (Screen::Paused { .. }, Body::View(view)) => view.is_typing(),
            (Screen::Try, Body::Typing(keyboard, _)) => !keyboard.text().is_empty(),
            _ => false,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        crate::scenes::give(give);
    }
}

/// The end of a text, as much as an answer has room for, and the place where that begins.
fn last(text: &str, from: usize) -> (&str, usize) {
    let start = text.ceil_char_boundary(text.len().saturating_sub(512));
    (&text[start..], from + start)
}

impl Scripts {
    /// How the script is, where it stands, and what that is about.
    fn state(&self) -> (ScriptEnd, u32, &str) {
        match (&self.screen, &self.body) {
            (_, Body::Tried(Tried { wrong: Some((_, about)), .. })) => (ScriptEnd::Failed, 0, about.as_str()),
            (_, Body::Report(wrong, _)) => (ScriptEnd::Failed, wrong.line, wrong.about.as_str()),
            (Screen::Ended { line: None, .. } | Screen::Tried { is_over: true }, _) => (ScriptEnd::Done, 0, ""),
            (Screen::Ended { line: Some(line), .. }, _) => (ScriptEnd::Ended, *line, ""),
            (Screen::Paused { .. }, _) => (ScriptEnd::Paused, 0, ""),
            (Screen::Waits { other, .. }, _) => (ScriptEnd::Another, 0, other.as_str()),
            _ => (ScriptEnd::Runs, 0, ""),
        }
    }

    /// The keyboard with the line that was there, so that it can be put right.
    fn open_try_again(&mut self) -> Step {
        let line = self.run.typed.clone();
        self.open_try(line.as_str())
    }

    /// Another picture of what was wrong.
    fn show_of_report(&mut self, screen: Screen, with: Option<Window>) -> Step {
        self.screen = screen;
        if let Body::Report(_, window) = &mut self.body {
            *window = with;
        }
        Change::Opened.into()
    }

    /// The script is not what is on the display any more.
    const fn is_over(&self) -> bool {
        matches!(
            self.screen,
            Screen::Ended { .. }
                | Screen::Failed
                | Screen::Details(_)
                | Screen::LineOf
                | Screen::Printed
                | Screen::Paused { .. }
                | Screen::Waits { .. }
        )
    }

    fn scroll(&mut self, touch: Touch) -> Step {
        match &mut self.body {
            Body::Text(window) | Body::Tried(Tried { window, .. }) | Body::Report(_, Some(window)) => {
                window.touch(touch)
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    /// Of a script that is open, or of what one printed.
    fn hear_text(&mut self, told: Told<Found>) -> Step {
        let window = match &mut self.body {
            Body::Text(window) | Body::Tried(Tried { window, .. }) => window,
            Body::Report(_, window) => window.get_or_insert_with(Window::new),
            _ => return Change::Stay.into(),
        };
        match told {
            Told::Found(Found::Text(piece)) => window.push(piece.as_str()),
            Told::Found(Found::LineAt(byte)) => {
                *window = Window::at(byte as usize);
                self.run.look = byte;
            }
            Told::Found(Found::TextEnds { from, whole }) => {
                let was_there = window.is_there;
                window.ends(from as usize, whole as usize);
                return if was_there { Change::Stay } else { Change::Opened }.into();
            }
            Told::Found(Found::Script(uses)) => self.run.uses = uses,
            Told::Found(Found::Paused { path, hears_back }) => return self.waits(path, hears_back),
            Told::Over(Ending::Failed(code)) if !window.is_there => return self.fail(code),
            Told::Over(Ending::Stopped) if !window.is_there => return self.fail(ProblemCode::Stopped),
            Told::Over(_) => window.is_done(),
            _ => {}
        }
        Change::Stay.into()
    }
}
