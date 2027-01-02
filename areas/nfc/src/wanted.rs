// SPDX-License-Identifier: GPL-3.0-only

//! What there is to do, with all that it is done with. A part of the area has only what it does itself.

use oxiflipper_design::Line;

use crate::{
    DRAFT, Nfc, Opening, Wants, Window, Work, file_name,
    job::raw::PATIENCE,
    part::{Cut, Deed, Group, has},
    place_of,
    screen::Screen,
};

impl Nfc {
    pub(crate) fn work_in<C: Cut>(&self) -> Option<Work> {
        let deed = self.deed()?;
        match deed.group() {
            Group::Begins if const { has::<C>(Group::Begins) } => Some(Work::Begin),
            // What has no name is in the draft.
            Group::Opens if const { has::<C>(Group::Opens) } => {
                Some(Work::Open { path: self.path().unwrap_or(Line::of(DRAFT)) })
            }
            Group::Reads if const { has::<C>(Group::Reads) } => self.wanted_of_reads(deed),
            Group::Knows if const { has::<C>(Group::Knows) } => Some(Work::Know { style: self.style }),
            Group::Tells if const { has::<C>(Group::Tells) } => self.wanted_of_tells(deed),
            Group::Facts if const { has::<C>(Group::Facts) } => {
                Some(Work::Facts { from: self.asked.as_ref()?.wants_facts()? })
            }
            Group::Shows if const { has::<C>(Group::Shows) } => self.wanted_of_shows(deed),
            Group::Throws if const { has::<C>(Group::Throws) } => Some(Work::Throw),
            Group::Drafts if const { has::<C>(Group::Drafts) } => Some(Work::Draft),
            Group::Saves if const { has::<C>(Group::Saves) } => self.wanted_of_saves(deed),
            Group::Changes if const { has::<C>(Group::Changes) } => self.wanted_of_changes(deed),
            Group::Acts if const { has::<C>(Group::Acts) } => self.wanted_of_acts(deed),
            Group::Log if const { has::<C>(Group::Log) } => self.wanted_of_log(deed),
            Group::Copies if const { has::<C>(Group::Copies) } => self.wanted_of_copies(deed),
            Group::Unlocks if const { has::<C>(Group::Unlocks) } => self.wanted_of_unlocks(deed),
            Group::Scans if const { has::<C>(Group::Scans) } => self.wanted_of_scans(),
            Group::Talks if const { has::<C>(Group::Talks) } => self.wanted_of_talks(deed),
            _ => None,
        }
    }

    fn path(&self) -> Option<Line> {
        self.hand.path().cloned()
    }

    fn wanted_of_reads(&self, deed: Deed) -> Option<Work> {
        Some(match deed {
            Deed::Sum => Work::Sum,
            Deed::Read => {
                let goes_on = matches!(self.screen, Screen::Reading { goes_on: true, .. });
                // A program that wants it opened does not wait for as long as it takes.
                let seconds = if let Screen::Unlocking { .. } = self.screen { PATIENCE } else { 0 };
                Work::Read { ways: self.ways, goes_on, family: self.reads, seconds }
            }
            _ => return None,
        })
    }

    fn wanted_of_tells(&self, deed: Deed) -> Option<Work> {
        let style = self.style;
        Some(match (deed, &self.screen) {
            (Deed::Tell, Screen::Part { part, .. }) => Work::Tell { about: part.about()?, style },
            (Deed::Uses, Screen::Contents(rows)) => Work::Uses { level: rows.level, first: rows.first() as u16, style },
            _ => return None,
        })
    }

    fn wanted_of_shows(&self, deed: Deed) -> Option<Work> {
        let style = self.style;
        Some(match (deed, &self.screen) {
            (Deed::Contents, Screen::Finding { part, from }) => Work::Contents { part: part.clone(), from: *from },
            (Deed::Show, Screen::Part { part, .. }) => Work::Show { part: *part, style },
            (Deed::List, Screen::Contents(rows)) => Work::List { level: rows.level, first: rows.first() as u16, style },
            (Deed::Bytes, Screen::Data { data, scroll, .. }) => {
                Work::Bytes { data: *data, from: Window::start(place_of(scroll)) }
            }
            _ => return None,
        })
    }

    fn wanted_of_saves(&self, deed: Deed) -> Option<Work> {
        Some(match (deed, &self.screen) {
            (Deed::Keep, _) => Work::Keep { path: self.path()? },
            (Deed::Names, _) => Work::Names { wanted: self.wanted() },
            (Deed::Save, Screen::Naming { saving: Some(name), .. }) => Work::Save { name: name.clone() },
            (Deed::Store, Screen::Storing { path, new, is_numbered }) => {
                Work::Store { path: path.clone(), new: *new, is_numbered: *is_numbered }
            }
            _ => return None,
        })
    }

    fn wanted_of_changes(&self, deed: Deed) -> Option<Work> {
        Some(match (deed, &self.screen) {
            (Deed::Make, Screen::Making(new)) => Work::Make { new: *new },
            (Deed::Edit, Screen::Editing { edit, .. }) => Work::Edit { path: self.path()?, edit: *edit },
            (Deed::TakeAny, _) => Work::TakeAny { takes: self.hand.card()?.has.takes_any?, path: self.path() },
            (Deed::Undo, _) => Work::Undo { path: self.path()? },
            (Deed::Change, _) => Work::Change { numbers: self.draft?, path: self.path() },
            _ => return None,
        })
    }

    fn wanted_of_acts(&self, deed: Deed) -> Option<Work> {
        let language = self.style.language;
        Some(match (deed, &self.screen) {
            (Deed::Use, Screen::Use { seconds, .. }) => Work::Use { of: self.source(), language, seconds: *seconds },
            (Deed::Listen, Screen::Listening { seconds, .. }) => Work::Listen { of: self.source(), seconds: *seconds },
            _ => return None,
        })
    }

    fn wanted_of_log(&self, deed: Deed) -> Option<Work> {
        let style = self.style;
        Some(match (deed, &self.screen) {
            (Deed::SaveLog, _) => Work::SaveLog { name: file_name(self.hand.card()?.whole_name(style).as_str()) },
            (Deed::Log, Screen::Log { scroll, .. }) => Work::Log { from: place_of(scroll), language: style.language },
            _ => return None,
        })
    }

    fn wanted_of_copies(&self, deed: Deed) -> Option<Work> {
        let password = self.password;
        Some(match (deed, &self.screen) {
            (Deed::Look, _) => Work::Look,
            (Deed::CopyTo, _) => Work::CopyTo { of: self.source(), over: self.asked.as_ref()?.over, password },
            (Deed::Copy, Screen::Copying { to, prepares, .. }) => {
                Work::Copy { to: to.uid, password, prepares: *prepares }
            }
            _ => return None,
        })
    }

    fn wanted_of_unlocks(&self, deed: Deed) -> Option<Work> {
        Some(match (deed, &self.screen) {
            (Deed::Prepare, _) => Work::Prepare { method: self.method, of: self.wants },
            (Deed::OpenIt, Screen::Unlocking { with: Opening::Asked { method, may_lock }, .. }) => {
                Work::OpenIt { of: self.source(), method: *method, may_lock: *may_lock }
            }
            (Deed::Unlock, Screen::Unlocking { with: Opening::Ready(secret, risk), .. }) => {
                let path = self.path().filter(|_| self.wants == Wants::Hand);
                Work::Unlock { secret: *secret, risk: *risk, of: self.wants, path }
            }
            _ => return None,
        })
    }

    fn wanted_of_scans(&self) -> Option<Work> {
        let Screen::Read { scanned, .. } = &self.screen else { return None };
        Some(Work::Scan { seconds: self.asked.as_ref()?.scans_for()?, scanned: scanned.clone() })
    }

    fn wanted_of_talks(&self, deed: Deed) -> Option<Work> {
        Some(match (deed, &self.screen) {
            (Deed::Talk, Screen::Talking { exchange, .. }) => Work::Talk(exchange.clone()),
            (Deed::Page, Screen::Page { page, write, .. }) => {
                Work::Page { page: *page, write: *write, seconds: PATIENCE }
            }
            _ => return None,
        })
    }
}
