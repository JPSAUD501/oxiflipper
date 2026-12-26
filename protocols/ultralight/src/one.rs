// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Ask, Dialog, Frame, Told, Trouble, a};
use oxiflipper_stays::Stays;

use crate::link::{Find, Link, Said};
use crate::{Login, Model, Page, Secret, command};

/// Reads or writes one page of whatever tag of the family is there.
///
/// A write looks first, and looks again after it. Only a tag that says no is told the password, so one that is open never
/// counts it. When the tag leaves, the same one goes on in a new session.
#[derive(Debug)]
pub struct OnePage {
    link: Link,
    stage: Stage,
    page: u16,
    write: Option<Write>,
    model: Option<Model>,
    before: Page,
    trouble: Option<Trouble>,
}

/// What goes onto the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Write {
    pub bytes: Page,
    pub secret: Option<Secret>,
    /// Also a page that is not for the owner, where bits can stay for ever.
    pub for_good: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Find(Find),
    Look,
    Write,
    LookAgain,
    Over(Outcome),
}

/// How it went with the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Outcome {
    Read(Page),
    /// It had these bytes already.
    Same,
    /// With what is there now. None is for a page that no tag shows.
    Written(Option<Page>),
    /// The tag said yes, and has this there.
    NotTaken(Page),
    /// It has a password, and did not hear the right one.
    Password,
    /// It said no, and no password helps.
    Locked,
    NoSuchPage,
    /// It never shows this one.
    Hidden,
    /// It is not for the owner, and nobody said that it may stay so for ever.
    ForGood,
}

impl OnePage {
    pub fn read(page: u16) -> Self {
        Self {
            link: Link::new(),
            stage: Stage::Find(Find::Version),
            page,
            write: None,
            model: None,
            before: [0; 4],
            trouble: None,
        }
    }

    pub fn write(page: u16, write: Write) -> Self {
        Self { write: Some(write), ..Self::read(page) }
    }

    pub fn outcome(&self) -> Option<Outcome> {
        if let Stage::Over(outcome) = self.stage { Some(outcome) } else { None }
    }

    /// What there is to do, now that the model is known.
    fn begin(&self, model: Model) -> Stage {
        let is_hidden = model.hidden().contains(&self.page);
        let is_owners = model.user_pages().iter().any(|pages| pages.contains(&self.page));
        match self.write {
            _ if model.place(self.page).is_none() => Stage::Over(Outcome::NoSuchPage),
            None if is_hidden => Stage::Over(Outcome::Hidden),
            // The number of the tag is there, and nothing writes that.
            Some(_) if self.page < 2 => Stage::Over(Outcome::Locked),
            Some(write) if !is_owners && !write.for_good => Stage::Over(Outcome::ForGood),
            Some(_) if is_hidden => Stage::Write,
            _ => Stage::Look,
        }
    }

    /// Lets the tag hear the password, if that can help, and asks again. If not, says why it says no.
    fn refused(&mut self, stage: Stage) -> Stage {
        if let Some(secret) = self.write.as_mut().and_then(|write| write.secret.take()) {
            self.link.log_in(secret, false);
            return stage;
        }
        let has_password = self.model.is_some_and(|model| model.settings().is_some() || model == Model::UltralightC);
        Stage::Over(match self.link.login() {
            Login::Right => Outcome::Locked,
            _ if has_password => Outcome::Password,
            _ => Outcome::Locked,
        })
    }

    fn looked(&mut self, page: Page) -> Stage {
        self.before = page;
        match self.write {
            None => Stage::Over(Outcome::Read(page)),
            Some(write) if write.bytes == page => Stage::Over(Outcome::Same),
            Some(_) => Stage::Write,
        }
    }

    fn looked_again(&self, page: Page) -> Outcome {
        // Bits only ever get set there, and those of the number do not change, so it is not what was sent.
        let has_one_time_bits =
            matches!(self.page, 2 | 3) || self.model.is_some_and(|model| model.late_locks() == Some(self.page));
        let is_as_wanted = self.write.is_some_and(|write| write.bytes == page);
        if is_as_wanted || has_one_time_bits && page != self.before {
            Outcome::Written(Some(page))
        } else {
            Outcome::NotTaken(page)
        }
    }
}

impl Dialog<a::Identity> for OnePage {
    fn chosen(&mut self, tag: &a::Identity) {
        self.link.woke();
        if tag.sak != 0 {
            self.trouble = Some(Trouble::OtherKind);
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if let Some(trouble) = self.trouble.take() {
            return Ask::Fail(trouble);
        }
        if let Stage::Over(_) = self.stage {
            return Ask::Over;
        }
        let place = self.model.and_then(|model| model.place(self.page)).map(|(place, _)| place);
        if let Some(ask) = self.link.prepare(place.map(|place| place.sector), question) {
            return ask;
        }
        let there = place.map_or(0, |place| place.page);
        match (self.stage, self.write) {
            (Stage::Find(find), _) => find.ask(question),
            (Stage::Write, Some(write)) => {
                question.extend(&[command::WRITE, there]);
                question.extend(&write.bytes);
            }
            _ => question.extend(&[command::READ, there]),
        }
        Link::ask()
    }

    fn told(&mut self, told: Told<'_>) {
        let is_finding = matches!(self.stage, Stage::Find(_));
        let said = match self.link.told(told, is_finding) {
            Said::NotYet => return,
            // To a question about the model, silence is an answer.
            Said::Lost(trouble) if !is_finding || trouble != Trouble::Silent => {
                self.trouble = Some(trouble);
                return;
            }
            said => said,
        };
        let page = if let Said::Bytes(bytes) = &said { bytes.first_chunk().copied() } else { None };
        self.stage = match (self.stage, page) {
            (Stage::Find(find), _) => match find.told(&said, &mut self.link) {
                Err(next) => Stage::Find(next),
                Ok((model, _)) => {
                    self.model = Some(model);
                    self.begin(model)
                }
            },
            (Stage::Look, Some(page)) => self.looked(page),
            (Stage::LookAgain, Some(page)) => Stage::Over(self.looked_again(page)),
            (Stage::Write, _) if matches!(said, Said::Yes) => {
                match self.model.is_some_and(|model| model.hidden().contains(&self.page)) {
                    true => Stage::Over(Outcome::Written(None)),
                    false => Stage::LookAgain,
                }
            }
            // It took the settings that close this page, too.
            (Stage::LookAgain, None) => Stage::Over(Outcome::Written(None)),
            (stage @ (Stage::Look | Stage::Write), _) => self.refused(stage),
            (stage @ Stage::Over(_), _) => stage,
        };
    }
}
