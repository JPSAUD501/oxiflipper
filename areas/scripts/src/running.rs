// SPDX-License-Identifier: GPL-3.0-only

//! What is on the display while a script has the memory: its own screens, its questions and the pause. This code is always
//! in the program, because the script leaves no room to load it.

use oxiflipper_design::Signal;
use oxiflipper_protocol::oxi::{JobFound, Reply, Request};
use oxiflipper_ui::{
    Answer, Around, Change, Door, Ending, Errand, Kinds, Nature, Pick, Returned, Route, Says, Shown, Sight, Spot, Step,
    Title, To, Told,
};

use crate::bodies::Tried;
use crate::work::Fits;
use crate::*;

/// The door to these screens.
pub(crate) struct Running;

impl Screen {
    /// A script has the memory, or is about to go back to it.
    pub(crate) const fn is_running(&self) -> bool {
        matches!(
            self,
            Self::Running
                | Self::Tried { is_over: false }
                | Self::DoesNotFit(_)
                | Self::FitDetails(..)
                | Self::Picks { .. }
                | Self::Paused { .. }
        )
    }
}

impl Door<Scripts> for Running {
    /// Only what a program asks for begins here.
    fn open(&self, _: &mut Scripts, _: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        None
    }

    fn ask(
        &self,
        area: &mut Scripts,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        (area.screen, area.body) = (Screen::Running, Body::View(View::new(printed())));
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
        Ok(())
    }

    fn nature(&self, area: &Scripts) -> Nature {
        // The person said yes to that, and sees it for as long as the script may do it.
        let sends = area.run.uses.need_yes() && !matches!(area.screen, Screen::Paused { .. });
        let says = match (&area.screen, &area.body) {
            _ if sends => Says::Signal(Signal::Sending),
            (Screen::Running, Body::View(view)) if !matches!(view.shows.what, work::Screen::Printed) => Says::Nothing,
            (Screen::Running | Screen::Tried { .. }, _) => Says::Signal(Signal::Working),
            _ => Says::Nothing,
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, area: &Scripts, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = name_of(area.run.path.as_str());
        let (facts, wanted);
        // Each screen changes what it has of these two.
        let mut view = Picturing::new(Name(name), Content::Loading(sight.say(always::ENDING)));
        let mut message = message(Icon::Program, "", "");
        let id = match (&area.screen, &area.body) {
            (Screen::Running, _) if let Some(percent) = area.read => {
                message.heading = sight.say(always::OPENING);
                message.progress = Some(Progress::Known(percent));
                view.back = Some(sight.say(always::PAUSE));
                "run"
            }
            (Screen::Running, Body::View(made)) => return made.show(name, to, sight),
            (Screen::Paused { is_ending: true, .. }, _) => return to.view("ending", &view),
            (Screen::Paused { selected, .. }, _) => {
                let go_on = area.runs(sight.say(always::GO_ON));
                let end = Action::press(sight.say(always::END)).commits();
                if area.hears_back {
                    let before = Action { label: sight.say(always::CHOOSE), ..go_on };
                    let rows =
                        [(sight.say(always::BEFORE), before), (go_on.label, before), (sight.say(always::END), end)];
                    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                        let (words, action) = rows[within(at, rows.len())];
                        show(Row::new(words, action));
                    };
                    view.content =
                        Content::Menu(List { count: rows.len(), selected: *selected, row: &row, empty: None });
                    return to.view("paused", &view);
                }
                message.picture = Picture::Icon(Icon::Stop);
                (message.heading, message.body) = (sight.say(always::PAUSED), sight.say(always::PLACE_KEPT));
                (view.action, view.right) = (Some(end), Some(go_on));
                "paused"
            }
            (Screen::DoesNotFit(fits), _) => {
                message.picture = Picture::Icon(Icon::Warning);
                message.heading = match fits {
                    Fits::Newer(..) => sight.say(always::FOR_A_NEWER),
                    Fits::Older(..) => sight.say(always::FOR_AN_OLDER),
                    Fits::Lacks(what) => {
                        let needs = sight.say(always::NEEDS);
                        wanted = Line::from_format(format_args!("{needs} {}", what.as_str()));
                        wanted.as_str()
                    }
                };
                message.body = sight.say(always::MAY_NOT_WORK);
                view.action = Some(area.runs(sight.say(always::RUN_ANYWAY)));
                view.more = Some(sight.say(always::DETAILS));
                "fit"
            }
            (Screen::FitDetails(fits, scroll), _) => {
                let (first, count) = match fits {
                    Fits::Newer(major, minor) | Fits::Older(major, minor) => {
                        wanted = Line::from_format(format_args!("{major}.{minor}"));
                        (always::WANTS, 2)
                    }
                    Fits::Lacks(what) => {
                        wanted = Line::of(what.as_str());
                        (always::LACKS, 1)
                    }
                };
                facts = [Fact::new(sight.say(first), wanted.as_str()), Fact::new(sight.say(always::HERE), "1.0")];
                view.content = Content::Details(Details { facts: &facts[..count], scroll });
                return to.view("fit.details", &view);
            }
            (Screen::Picks { .. }, _) => {
                message.picture = Picture::Icon(Icon::File);
                message.heading = sight.say(always::CHOOSE_A_FILE);
                view.action = Some(Action::press(sight.say(always::OPEN)));
                "file"
            }
            (Screen::Tried { .. }, _) => {
                message.heading = sight.say(always::RUNNING);
                view.title = sight.say(always::TRY).into();
                view.back = Some(sight.say(always::STOP));
                "trying"
            }
            _ => return,
        };
        view.content = Content::Message(message);
        to.view(id, &view);
    }

    fn touch(&self, area: &mut Scripts, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let change = match &mut area.screen {
            Screen::Running => area.touch_running(touch, is_ok, around),
            Screen::DoesNotFit(_) if is_ok => {
                area.say(Act::Anyway);
                Change::Opened
            }
            Screen::DoesNotFit(fits) if touch == Touch::Press(Key::Down) => {
                area.screen = Screen::FitDetails(fits.clone(), Scroll::default());
                Change::Opened
            }
            Screen::FitDetails(_, scroll) if !is_back && !is_ok => {
                scroll.touch(touch);
                Change::Moved
            }
            Screen::Picks { folder, files } if is_ok => {
                let title = Title::ours(always::CHOOSE_A_FILE);
                let (files, folder) = (Kinds::new(&[files.as_str()]).unwrap_or_default(), folder.clone());
                return Step::Go(Route::Errand(Errand::Pick(Pick::new(title, files, folder))));
            }
            Screen::Picks { .. } if is_back => {
                area.say(Act::Picked(false));
                Change::Returned
            }
            Screen::Paused { selected, is_ending } if !is_back => {
                // With nothing to choose from, OK ends it and Right goes on.
                let picked = match *selected {
                    _ if *is_ending => return Change::Stay.into(),
                    at if area.hears_back => at,
                    _ if is_ok => 2,
                    _ if touch == Touch::Press(Key::Right) => return area.run(false).into(),
                    _ => return Change::Stay.into(),
                };
                match picked {
                    _ if !is_ok => *selected = step(picked, 3, touch),
                    0 | 1 => {
                        if picked == 0 {
                            area.waiting.push(Act::Before);
                        }
                        return area.run(false).into();
                    }
                    _ => *is_ending = true,
                }
                Change::Moved
            }
            Screen::Tried { .. } if is_back => return area.open_lines(),
            _ if is_back => return area.leave(),
            _ => Change::Stay,
        };
        change.into()
    }

    fn stop(&self, area: &mut Scripts, _: &mut Around<'_, '_, Options>) -> Step {
        match &area.screen {
            Screen::Tried { .. } => _ = area.open_try_again(),
            // The script waits for an answer, and has to end.
            Screen::DoesNotFit(_) => area.screen = Screen::Waits { other: area.run.path.clone(), is_ending: true },
            Screen::FitDetails(fits, _) => area.screen = Screen::DoesNotFit(fits.clone()),
            Screen::Paused { is_ending: true, .. } => return area.end_with(Some(0), false),
            _ => area.screen = Screen::Paused { selected: 0, is_ending: false },
        }
        Change::Returned.into()
    }

    fn work(&self, area: &Scripts) -> Option<Work> {
        match (&area.screen, &area.body) {
            (Screen::Tried { .. }, _) => {
                Some(Work::Try { line: area.run.typed.clone(), count: area.run.turn, uses: area.run.uses })
            }
            (Screen::Paused { is_ending, .. }, _) => is_ending.then_some(Work::End),
            (Screen::Running, Body::View(view)) => Some(Work::Run(Run { look: view.look(), ..area.run.clone() })),
            (Screen::DoesNotFit(_) | Screen::FitDetails(..) | Screen::Picks { .. }, _) => {
                Some(Work::Run(area.run.clone()))
            }
            _ => None,
        }
    }

    fn begins(&self, area: &mut Scripts, _: &Work) {
        match &mut area.body {
            Body::Tried(Tried { window, .. }) => window.begins(),
            Body::View(view) => view.begins(),
            _ => {}
        }
    }

    fn heard(&self, area: &mut Scripts, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        match (work, told) {
            (Work::Run(_), Told::Progress { done, total }) => {
                area.read = done.saturating_mul(100).checked_div(total).map(|percent| percent as u8);
                Change::Stay.into()
            }
            (Work::Run(_), Told::Found(found)) => area.hear_running(found),
            // It is told to a pause only when that came before the script heard of it.
            (Work::Run(_), Told::Over(_)) if matches!(area.screen, Screen::Paused { .. }) => Change::Stay.into(),
            (Work::Run(_), Told::Over(Ending::Done)) => area.end_with(None, false),
            (Work::Run(_), Told::Over(Ending::Stopped)) => {
                area.screen = Screen::Paused { selected: 0, is_ending: false };
                Change::Opened.into()
            }
            (Work::End, Told::Found(Found::Ended { line, has_printed })) => area.end_with(Some(line), has_printed),
            (Work::End, Told::Over(_)) => area.end_with(Some(0), false),
            (Work::Try { .. }, Told::Found(Found::Wrong(wrong))) => {
                if let Body::Tried(tried) = &mut area.body {
                    tried.wrong = Some((wrong.why, wrong.about));
                }
                Change::Stay.into()
            }
            (Work::Try { .. }, told @ Told::Found(_)) => area.hear_text(told),
            (Work::Run(_) | Work::Try { .. }, Told::Over(Ending::Failed(code))) => area.fail(code),
            (Work::Try { .. }, Told::Over(ending)) => {
                match ending {
                    Ending::Stopped => _ = area.open_try_again(),
                    _ => area.screen = Screen::Tried { is_over: true },
                }
                if let Body::Tried(Tried { window, .. }) = &mut area.body {
                    window.is_done();
                }
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&self, area: &mut Scripts, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        // The script stood while the list of files was there, and only a key makes it go on.
        let has_picked = match with {
            Returned::NotOpened(code) => return area.does_not_open(code),
            Returned::Answer(Answer::Path(path)) => {
                area.run.typed = path.clone();
                true
            }
            Returned::Left => false,
            Returned::Answer(_) => return Change::Returned.into(),
        };
        if let Screen::Picks { .. } = area.screen {
            area.waiting.push(Act::Picked(has_picked));
            area.screen = Screen::Paused { selected: 0, is_ending: false };
        }
        Change::Returned.into()
    }

    /// The one that is paused is there again when its page opens.
    fn fold(&self, area: &Scripts) -> Option<Spot> {
        let is_kept = matches!((&area.screen, area.from), (Screen::Paused { .. }, From::Outside));
        is_kept.then(|| Spot::new("scripts").about(area.run.path.clone()))
    }

    fn is_unsaved(&self, area: &Scripts) -> bool {
        area.is_left()
    }

    fn found<'a>(&self, area: &'a Scripts) -> JobFound<'a> {
        area.outcome()
    }

    fn answer(&self, area: &Scripts, request: &Request<'_>, _: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        area.tell_output(request, give)
    }
}
