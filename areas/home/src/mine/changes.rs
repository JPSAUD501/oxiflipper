// SPDX-License-Identifier: GPL-3.0-only

//! Where the lists of the person change: the [pages](super::edit) that put them together, and the screens about one thing
//! that left a list or did not open. It is a part of its own, so that the menu comes without it.

use oxiflipper_design::{Key, Line, Signal, Touch};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::List;
use oxiflipper_ui::{
    Around, At, CardTrouble, Change, Door, End, Nature, NoOptions, Now, Returned, Route, Says, SdCard, Shown, Sight,
    Spot, Step, Target, To, Told,
};

use crate::{leads::trouble_with, rows::Source};

use super::{
    Again, Mine, Screen, Under, Why,
    edit::{self, Editor, Page, What},
    notes::{self, Note},
    work::{Found, Work},
};

/// The number of this part.
pub const PART: u8 = 2;

/// How long it can be taken back that something left a list, in milliseconds.
const CAN_UNDO: u32 = 4_000;

/// The door of this part. It does nothing on the screens of the others.
pub struct Changes;

impl Door<Mine> for Changes {
    fn open(&self, area: &mut Mine, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, row, .. }) = to else { return None };
        area.editor.what = What::of(entry.strip_prefix("edit.")?)?;
        area.editor.row = area.row_to_edit(row, around);
        area.screen = Screen::Edit(Page::Rows);
        Some(())
    }

    fn nature(&self, area: &Mine) -> Nature {
        match &area.screen {
            Screen::Removed { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(CAN_UNDO)), ..Nature::STILL }
            }
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
            _ => Nature::STILL,
        }
    }

    fn show(&self, area: &Mine, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &area.screen {
            Screen::Arrows { selected } => edit::show_arrows(*selected, to, sight),
            Screen::Edit(page) => area.show_editor(page, to, sight),
            _ => {
                if let Some(note) = area.note(sight) {
                    let title = Some(area.name_of(sight.language()));
                    note.show(&Now { title, ..Now::default() }, to, sight.language());
                }
            }
        }
    }

    fn touch(&self, area: &mut Mine, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Screen::Arrows { selected } = &mut area.screen else {
            return if matches!(area.screen, Screen::Edit(_)) {
                area.touch_editor(touch, is_ok, around)
            } else {
                area.touch_one(touch, is_ok, around)
            };
        };
        if !is_ok && touch != Touch::Press(Key::Back) {
            let had = *selected;
            *selected = edit::step_arrows(had, touch);
            return if *selected == had { Change::Stay.into() } else { Change::Moved.into() };
        }
        let changes = is_ok && *selected == edit::CHANGES;
        around.change_device().home.knows_arrows = true;
        if !changes {
            return Step::Leave;
        }
        area.editor = Editor { what: What::Arrows, row: 0 };
        area.screen = Screen::Edit(Page::Rows);
        Change::Opened.into()
    }

    fn end(&self, area: &mut Mine, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if matches!(area.screen, Screen::Removed { .. }) { area.goes_back() } else { Change::Stay.into() }
    }

    fn sd_card(&self, area: &mut Mine, _: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.reads_again()
    }

    /// What the person was about to do with a row could be for another one by now.
    fn lists_changed(&self, area: &mut Mine, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let step = area.reads_again();
        if matches!(area.screen, Screen::Edit(Page::Item { .. } | Page::Carries { .. })) {
            return area.back_to(Under::Editor);
        }
        step
    }

    fn stop(&self, area: &mut Mine, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.has_stopped()
    }

    fn work(&self, area: &Mine) -> Option<Work> {
        let (list, row) = area.edited()?;
        area.memory.rows.work(area.memory.window(), Source::List(list), row).map(Work::Rows)
    }

    fn begins(&self, area: &mut Mine, work: &Work) {
        area.begins_rows(work);
    }

    fn heard(&self, area: &mut Mine, _: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let selected = area.edited().map(|(_, row)| row);
        area.hears_rows(told, selected.unwrap_or(0), selected)
    }

    fn returned(&self, area: &mut Mine, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.memory.rows.read_again();
        // A screen about one thing is still about it.
        let target = if matches!(area.screen, Screen::Edit(_)) { area.about.take() } else { None };
        match with {
            Returned::Answer(answer) => area.picked(answer, around),
            Returned::NotOpened(code) => area.did_not_open(target, code),
            Returned::Left => Change::Returned.into(),
        }
    }

    fn is_unsaved(&self, _: &Mine) -> bool {
        false
    }
}

impl Mine {
    /// On a screen about one thing.
    fn touch_one(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.screen {
            Screen::Gone { list } if is_ok => self.remove(*list, around),
            Screen::Gone { .. } if touch == Touch::Press(Key::Right) && around.has("files") => {
                match folder_of(self.about.as_ref()) {
                    Some(folder) => Step::Go(Route::Spot(Spot::new("files").about(folder))),
                    None => Change::Stay.into(),
                }
            }
            Screen::Problem { why: Why::NotSaved(_, again) } if is_ok => self.does_again(*again, around),
            Screen::Problem { why: Why::Full } if is_ok => {
                self.about = None;
                self.goes(Screen::Edit(Page::Rows))
            }
            Screen::Removed { list, row } if is_ok => self.put_back(*list, *row, around),
            _ if touch == Touch::Press(Key::Back) => self.goes_back(),
            _ => Change::Stay.into(),
        }
    }

    pub(super) fn remove(&mut self, list: List, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(self.under()) };
        let removed = Self::list_of(list, around).remove(&target);
        self.memory.rows.read_again();
        match removed {
            Ok(Some(row)) => self.goes_about(target, Screen::Removed { list, row }),
            Ok(None) => self.back_to(self.under()),
            Err(code) => self.not_saved(target, code, Again::Removes { list }, around),
        }
    }

    fn put_back(&mut self, list: List, row: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.goes_back() };
        let added = Self::list_of(list, around).add(target.clone(), Some(row));
        self.memory.rows.read_again();
        match added {
            Ok(_) => self.goes_back(),
            Err(code) => self.not_saved(target, code, Again::PutsBack { list, row }, around),
        }
    }

    /// The list could not be changed.
    pub(super) fn not_saved(
        &mut self,
        target: Target,
        code: ProblemCode,
        again: Again,
        around: &Around<'_, '_, NoOptions>,
    ) -> Step {
        match CardTrouble::of(code) {
            Some(trouble) => trouble_with(&target, trouble, around.settings().language),
            None if code == ProblemCode::TooLong => self.fail(target, Why::TooLong),
            None => self.fail(target, Why::NotSaved(code, again)),
        }
    }

    fn does_again(&mut self, again: Again, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match again {
            Again::Removes { list } => self.remove(list, around),
            Again::PutsBack { list, row } => self.put_back(list, row, around),
            Again::Takes => {
                let target = self.about.clone();
                self.takes(target, around)
            }
            Again::Drops { from, at } => {
                let Some(target) = self.about.clone() else { return self.goes_back() };
                self.drops(&target, from, at, around)
            }
            Again::Resets => self.resets(around),
        }
    }

    /// What the screen says of the thing that it is about.
    fn note(&self, sight: &Sight<'_, NoOptions>) -> Option<&'static Note> {
        Some(match &self.screen {
            Screen::Gone { .. } if sight.has("files") && folder_of(self.about.as_ref()).is_some() => &notes::MOVED_AWAY,
            Screen::Gone { .. } => &notes::GONE,
            Screen::Removed { .. } => &notes::IS_REMOVED,
            Screen::Problem { why } => match why {
                Why::TooMany => &notes::TOO_MANY_OPEN,
                Why::NotHere => &notes::NOT_HERE,
                Why::NotSaved(ProblemCode::Busy, _) => &notes::IS_BUSY,
                Why::NotSaved(..) => &notes::HAS_CHANGED,
                Why::Full if self.editor.what == What::List(List::Menu) => &notes::MENU_IS_FULL,
                Why::Full => &notes::FAVORITES_ARE_FULL,
                Why::TooLong => &notes::IS_TOO_LONG,
            },
            _ => return None,
        })
    }
}

/// Where a file or a folder was. Most of the time it was moved, and is not far.
fn folder_of(target: Option<&Target>) -> Option<Line> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target? else { return None };
    path.as_str().rsplit_once('/').map(|(folder, _)| Line::of(folder))
}
