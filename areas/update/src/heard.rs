// SPDX-License-Identifier: GPL-3.0-only

//! What the works of each part found, and what comes after them. A part hears only its own works.

use oxiflipper_design::{Line, Scroll, Text};
use oxiflipper_packages::{self as packages, Against, Outcome};
use oxiflipper_ui::{Change, Step};
use oxiflipper_update::{Reason, Restored};

use crate::{End, Found, Screen, Update, Work, code, description, nobody_knows};

/// How one part hears its works.
pub(crate) struct Hears {
    pub(crate) found: fn(&mut Update, &Work, Found) -> Step,
    /// The end of a work that did what it was there for.
    pub(crate) over: fn(&mut Update, &Work) -> Step,
}

pub(crate) const LOOK: Hears = Hears { found: Update::found_look, over: Update::over_look };
pub(crate) const INSTALL: Hears = Hears { found: Update::found_install, over: Update::over_install };
pub(crate) const BACKUP: Hears = Hears { found: Update::found_backup, over: Update::over_backup };
pub(crate) const REPAIR: Hears = Hears { found: Update::found_repair, over: Update::over_repair };

impl Update {
    fn found_look(&mut self, work: &Work, found: Found) -> Step {
        match (work, found) {
            (Work::Look, Found::Package(package)) => self.packages.push(package),
            (Work::Look, Found::Unnamed) => self.packages.is_cut = true,
            (Work::Look, Found::HasLast) => self.has_last = true,
            (_, Found::Package(package)) => self.chosen = Some(package),
            (_, Found::Speed(speed)) => self.speed = speed,
            (_, Found::Text(piece)) => match &mut self.screen {
                Screen::Ready { text, .. } => {
                    let is_start = text.as_str().is_empty() || text.as_str().ends_with('\n');
                    let mark = if is_start { "• " } else { "" };
                    let _ = mark.chars().chain(piece.as_str().chars()).all(|letter| text.push(letter));
                }
                Screen::Pages(slide) => {
                    let _ = piece.as_str().trim_end().chars().all(|letter| slide.text.push(letter));
                }
                _ => {}
            },
            (_, Found::Last(last)) => self.last = Some(last),
            (_, found) => {
                if let Screen::Pages(slide) = &mut self.screen {
                    match found {
                        Found::Pages(count) => slide.count = count,
                        Found::Picture { width, height } => (slide.width, slide.height) = (width, height),
                        Found::Rows(rows) => {
                            if let Some(to) = slide.rows[slide.filled.into()..].first_chunk_mut() {
                                *to = rows;
                                slide.filled += rows.len() as u16;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Change::Stay.into()
    }

    fn found_install(&mut self, work: &Work, found: Found) -> Step {
        match (work, found) {
            // It is the same work, and nothing stops it from here on.
            (Work::Install { agreed, reader, .. }, Found::Installing(rest)) => {
                self.screen = Screen::Install { rest, agreed: *agreed, reader: *reader };
                // The same scene goes on, so nothing in it begins again.
                return Change::Progress.into();
            }
            (_, Found::Package(package)) => self.chosen = Some(package),
            (_, Found::Fits { kilobytes }) => self.fits = Some(kilobytes),
            (_, Found::Speed(speed)) => self.speed = speed,
            (_, Found::Against(against)) => {
                self.against = Some(against);
                self.end = Some(End::Against(against));
            }
            (_, Found::NotBegun(problem)) => self.end = Some(End::NotBegun(problem)),
            _ => {}
        }
        Change::Stay.into()
    }

    fn found_backup(&mut self, _: &Work, found: Found) -> Step {
        match found {
            Found::Backup(name) => {
                if let Screen::Backups { backups, .. } = &mut self.screen {
                    backups.push(name);
                }
            }
            Found::Saved { place, bytes } => {
                self.said = Text::from_format(format_args!("/ext/{}", place.as_str()));
                self.end = Some(End::Saved { bytes });
            }
            Found::Restored(restored) => self.end = Some(End::Restored(restored)),
            _ => {}
        }
        Change::Stay.into()
    }

    fn found_repair(&mut self, _: &Work, found: Found) -> Step {
        match found {
            Found::Changed(name) => {
                if let Screen::Repairing { names, .. } = &mut self.screen
                    && let Some(place) = names.iter_mut().find(|place| place.is_none())
                {
                    *place = Some(name);
                }
            }
            Found::Repaired(done) => self.end = Some(End::Repaired(done)),
            _ => {}
        }
        Change::Stay.into()
    }

    fn over_look(&mut self, work: &Work) -> Step {
        let screen = match work {
            Work::Look => {
                self.has_looked = true;
                self.choose_newest();
                self.say_packages();
                if matches!(self.screen, Screen::Look { for_versions: true }) {
                    Screen::Versions { selected: 0 }
                } else {
                    self.home()
                }
            }
            Work::Describe { .. } => match self.chosen.as_ref().and_then(|package| package.wrong) {
                Some(reason) => Screen::Refused(description(reason).into()),
                None => self.ready(),
            },
            Work::News { .. } => {
                self.end_story();
                return Change::Progress.into();
            }
            Work::Page { .. } => {
                if let Screen::Pages(slide) = &mut self.screen {
                    slide.is_there = true;
                }
                return Change::Progress.into();
            }
            Work::Last => {
                let problem = self.last.as_ref().and_then(|last| last.problem);
                self.said = problem.map_or_else(Text::default, |problem| Text::of(code(&problem).as_str()));
                match (&self.screen, self.last.as_ref().map(|last| last.result)) {
                    (Screen::Ending { is_new: true }, Some(Some(Outcome::Failed))) => {
                        Screen::Failed(problem.unwrap_or(nobody_knows()).into())
                    }
                    (Screen::Ending { is_new: true }, Some(_)) => Screen::Done,
                    _ => Screen::Last { scroll: Scroll::default() },
                }
            }
            _ => return Change::Stay.into(),
        };
        self.to(screen)
    }

    fn over_install(&mut self, work: &Work) -> Step {
        let screen = match (work, self.end.take()) {
            (Work::Install { .. }, Some(End::NotBegun(problem))) => Screen::Stopped(Some(problem.into())),
            (Work::Install { .. }, Some(End::Against(Against { problem: Some(problem), .. })))
                if matches!(problem.reason, Reason::CardRead | Reason::CardWrite) =>
            {
                Screen::Stopped(Some(problem.into()))
            }
            (_, Some(End::Against(Against { problem: Some(problem), .. }))) => Screen::Refused(problem.into()),
            (_, Some(End::Against(Against { has_no_updater: true, .. }))) => Screen::NoUpdater,
            (Work::Install { .. }, Some(End::Against(against))) => {
                if against.battery.is_some() {
                    Screen::Battery
                } else {
                    self.ready()
                }
            }
            (Work::Check { .. } | Work::WaitForCable, _) => {
                let news = self.chosen.as_ref().and_then(|package| package.news.map(|language| (package, language)));
                self.said = news.map_or_else(Text::default, |(package, language)| {
                    let (folder, name) = (package.folder(), packages::news_in(language));
                    let between = if folder.is_empty() { "" } else { "/" };
                    Text::from_format(format_args!("/ext/{folder}{between}{name}"))
                });
                self.ready()
            }
            // It said nothing that a screen could show, so the shell stops it there.
            _ => return Change::Stay.into(),
        };
        self.to(screen)
    }

    fn over_backup(&mut self, work: &Work) -> Step {
        let screen = match (work, self.end) {
            (Work::Backups, _) => {
                if let Screen::Backups { is_there, .. } = &mut self.screen {
                    *is_there = true;
                }
                return Change::Opened.into();
            }
            (Work::Save { .. }, Some(End::Saved { .. })) => Screen::Saved,
            (Work::Restore { .. }, Some(End::Restored(Restored { has_own, .. }))) => Screen::Restored { has_own },
            _ => return Change::Stay.into(),
        };
        self.to(screen)
    }

    fn over_repair(&mut self, work: &Work) -> Step {
        if let Work::Recovery(which) = work {
            return self.to(Screen::NotRestarted(*which));
        }
        let (Work::Repair { replaces }, Some(End::Repaired(done)), Screen::Repairing { names, .. }) =
            (work, self.end, &mut self.screen)
        else {
            return Change::Stay.into();
        };
        let names = core::mem::take(names);
        self.said = Text::default();
        for name in names.iter().flatten() {
            say_line(&mut self.said, format_args!("/ext/{}\n", name.as_str()));
        }
        let screen = if done.changed == 0 || *replaces {
            Screen::repaired(done, 0)
        } else {
            Screen::AskChanged { names, done, selected: 0 }
        };
        self.to(screen)
    }

    /// All that is new in the package was read.
    pub(crate) fn end_story(&mut self) {
        let Screen::Ready { text, is_there, .. } = &mut self.screen else { return };
        *is_there = true;
        if !text.as_str().is_empty() && !text.as_str().ends_with('\n') {
            text.push('\n');
        }
        let mut whole = core::mem::take(text);
        self.say_unsigned(&mut whole);
        if let Screen::Ready { text, .. } = &mut self.screen {
            *text = whole;
        }
    }

    fn say_packages(&mut self) {
        self.said = Text::default();
        let is_whole = self.packages.iter().all(|package| {
            let (place, name) = (package.place.as_str(), package.name.as_str());
            say_line(&mut self.said, format_args!("/ext/{place}\t{name}\n"))
        });
        self.packages.is_cut |= !is_whole;
    }
}

/// Says a line whole or not at all, because half a path is another path.
fn say_line(said: &mut Text<480>, line: core::fmt::Arguments<'_>) -> bool {
    let line = Line::from_format(line);
    let has_room = said.as_str().len() + line.as_str().len() <= 480;
    if has_room {
        let _ = line.as_str().chars().all(|letter| said.push(letter));
    }
    has_room
}
