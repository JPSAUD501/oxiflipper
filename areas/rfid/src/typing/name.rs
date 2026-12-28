// SPDX-License-Identifier: GPL-3.0-only

//! A card gets a name and a file, from the person or from a program, and a program changes what is in one.

use oxiflipper_design::{Line, Text, Touch};
use oxiflipper_protocol::oxi::{ProblemCode, Request};
use oxiflipper_tags::{Naming, Pressed, Tag as _, Wanted, needs_another};
use oxiflipper_ui::{Around, Change, Ending, NewNames, Step, Told, Wrong};

use crate::{
    Found, InHand, Options, Raw, Rfid, Saved, Work,
    asked::{card_of, card_path},
    card::wrong,
    screen::{Hand, Screen},
};

impl Rfid {
    pub(super) fn wanted(&self, names: NewNames) -> Wanted {
        let kind = self.hand.card().map(InHand::kind).unwrap_or_default();
        Wanted { sort: InHand::SORT, kind: Text::of(kind.as_str()), names }
    }

    /// The keyboard with the name, which has a Back of its own.
    pub(super) fn touch_name(&mut self, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Option<Step> {
        let wanted = self.wanted(self.names);
        let Screen::Naming { naming, saving, .. } = &mut self.screen else { return None };
        Some(match naming.touch(&wanted, touch, is_ok, around.settings().turn, around.now) {
            Pressed::Here(change) => change.into(),
            Pressed::Save(name) => {
                *saving = Some(name);
                Change::Moved.into()
            }
            Pressed::Left => self.back(),
        })
    }

    /// The name is typed again when it is what was wrong, and saved again when it was not.
    pub(super) fn save_again(&mut self) -> Step {
        let Screen::Saved { name, problem: Some(code) } = &self.screen else { return Change::Stay.into() };
        if needs_another(*code) {
            let naming = Naming::typing(name.as_str());
            self.screen = Screen::Naming { naming, is_known: false, saving: None };
            return Change::Opened.into();
        }
        let saving = Some(name.clone());
        self.screen = Screen::Naming { naming: Naming::default(), is_known: true, saving };
        Change::Moved.into()
    }

    pub(super) fn work_name(&self) -> Option<Work> {
        Some(match &self.screen {
            Screen::Naming { saving: Some(name), .. } => {
                let hand = self.hand.card()?;
                Work::Save { name: name.clone(), card: hand.card, password: hand.password, by: Saved::Person }
            }
            Screen::Naming { is_known: false, .. } => Work::Names { wanted: self.wanted(self.names) },
            Screen::Running { work, done: false, .. } => work.clone(),
            _ => return None,
        })
    }

    pub(super) fn heard_name(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match (work, told) {
            (Work::Names { .. }, Told::Found(Found::Free(free))) => {
                if let Screen::Naming { naming, .. } = &mut self.screen {
                    naming.know(free);
                }
                Change::Corrected.into()
            }
            (Work::Names { .. }, Told::Over(_)) => {
                if let Screen::Naming { is_known, .. } = &mut self.screen {
                    *is_known = true;
                }
                Change::Stay.into()
            }
            (Work::Save { .. }, Told::Found(Found::Taken(free))) => {
                let Screen::Naming { naming, saving, .. } = &mut self.screen else {
                    let name = free.as_str().rsplit('/').next().unwrap_or_default();
                    around.is_free(Line::from_format(format_args!("{name}.rfid")).as_str());
                    return Change::Stay.into();
                };
                *saving = None;
                naming.is_taken(&free).into()
            }
            (Work::Save { name, card, .. }, Told::Found(Found::Saved(path))) => {
                self.waiting.is_saved(card);
                if let Hand::Card(hand) = &mut self.hand {
                    hand.path = Some(path);
                }
                self.screen = Screen::Saved { name: name.clone(), problem: None };
                Change::Opened.into()
            }
            (Work::Save { name, .. }, Told::Over(Ending::Failed(code))) => {
                self.screen = Screen::Saved { name: name.clone(), problem: Some(code) };
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// The same for what a program saves or changes.
    pub(super) fn has_file(&mut self, work: &Work, told: &Told<Found>) {
        match (work, told) {
            (Work::Save { card, .. }, Told::Found(Found::Saved(path))) => {
                self.waiting.is_saved(card);
                if let Hand::Card(hand) = &mut self.hand {
                    hand.path = Some(path.clone());
                }
            }
            (Work::Edit { path, .. }, Told::Found(Found::Card { card, password })) => {
                self.hand = Hand::Card(InHand::saved(*card, *password, path.clone()));
            }
            _ => {}
        }
    }

    pub(super) fn ask_typing(&mut self, request: &Request<'_>) -> Result<(), Wrong> {
        match request {
            Request::TagSave(save) => {
                let name = stem_of(save.path)?;
                let by = Saved::Program { numbered: save.is_numbered };
                if self.is_about_hand(request) {
                    let hand = self.hand.card().ok_or(ProblemCode::NotFound)?;
                    let (card, password) = (hand.card, hand.password);
                    return self.go_on_with(Work::Save { name, card, password, by });
                }
                // It means the last one that was read, and none is here.
                if save.kind.is_empty() && save.uid.is_empty() {
                    return Err(ProblemCode::NotFound.into());
                }
                let card = card_of(save.kind, save.uid)?;
                if !save.as_typed && wrong(&card).is_some() {
                    return Err(Wrong::value("uid"));
                }
                self.hand = Hand::Card(InHand::new(card));
                self.run(Work::Save { name, card, password: None, by });
            }
            Request::TagEdit(edit) => {
                let path = card_path(edit.path)?;
                // The number is the card's bytes. The memory of a 125 kHz card is its number, so there is no other part.
                if !edit.contents.is_empty() {
                    return Err(Wrong::value("contents"));
                }
                let number = Raw::new(edit.uid).filter(|_| !edit.uid.is_empty()).ok_or(Wrong::value("uid"))?;
                let work = Work::Edit { path: path.clone(), revision: edit.revision, number, as_typed: edit.as_typed };
                self.hand = Hand::File(path);
                self.run(work);
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        }
        Ok(())
    }
}

/// Where a program saves a card, without the ending.
fn stem_of(path: &str) -> Result<Line, Wrong> {
    let stem = path.strip_suffix(".rfid").ok_or(ProblemCode::Unsupported)?;
    if !stem.starts_with("/ext/") {
        return Err(Wrong::value("path"));
    }
    Line::whole(path).ok_or(Wrong::too_long("path"))?;
    Ok(Line::of(stem))
}
