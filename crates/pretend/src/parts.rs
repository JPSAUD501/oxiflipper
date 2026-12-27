// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_ports::{
    self as ports,
    machine::Trouble,
    parts::{Part, State},
};

use crate::Card;

/// The parts of a firmware that are files on the [`Card`], so what puts files back puts them back too. There is nothing
/// to run in them.
#[derive(Clone)]
pub struct Parts(Rc<Inside>);

struct Inside {
    card: Card,
    version: Cell<[u16; 3]>,
    is_in_use: Cell<bool>,
}

impl Parts {
    /// The areas that have one.
    pub const AREAS: [&'static str; 4] = ["infrared", "subghz", "nfc", "rfid"];

    /// Those on this card.
    pub fn new(card: Card) -> Self {
        Self(Rc::new(Inside { card, version: Cell::new([0, 1, 0]), is_in_use: Cell::new(false) }))
    }

    /// Where the one of an area is on the card.
    pub fn path(area: &str) -> String {
        format!("parts/{area}.part")
    }

    /// What is in the file of one that is whole and was built with this version.
    pub fn file([major, minor, patch]: [u16; 3]) -> Vec<u8> {
        format!("{major}.{minor}.{patch} is whole").into_bytes()
    }

    /// The version of the firmware that runs.
    pub fn set_version(&self, version: [u16; 3]) {
        self.0.version.set(version);
    }

    /// Something else has the card for itself.
    pub fn set_in_use(&self, is_in_use: bool) {
        self.0.is_in_use.set(is_in_use);
    }

    fn state(&self, area: &str) -> State {
        let Some(file) = self.0.card.file(&Self::path(area)) else { return State::Missing };
        let version = std::str::from_utf8(&file).ok().and_then(|text| {
            let mut numbers = text.strip_suffix(" is whole")?.split('.').map(str::parse);
            Some([numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?])
        });
        match version {
            None => State::Damaged,
            Some(version) if version == self.0.version.get() => State::Here,
            Some(version) => State::Other(Some(version)),
        }
    }
}

impl ports::parts::Parts for Parts {
    fn poll_look(&self, _: &mut Context<'_>, number: u8) -> Poll<Result<Option<Part>, Trouble>> {
        Poll::Ready(if self.0.card.is_out() {
            Err(Trouble::NoCard)
        } else if self.0.is_in_use.get() {
            Err(Trouble::InUse)
        } else {
            Ok(Self::AREAS.get(usize::from(number)).map(|area| Part { area: Text::of(area), state: self.state(area) }))
        })
    }

    fn give_up(&self) {}
}
