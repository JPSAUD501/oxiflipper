// SPDX-License-Identifier: GPL-3.0-only

//! The lists that lead to something else: the tools, and the types that a new card can have.

use oxiflipper_design::{Action, Content, Detail, Icon, Line, Name, Picture, Row, Touch, View, leap, step};
use oxiflipper_tags::Doors;
use oxiflipper_ui::{Around, Both, Change, Choice, Route, Shown, Sight, Spot, Step};

use crate::{
    Kind, Options, Rfid,
    screen::{Hand, Place},
    view::{WORKING, list, message},
};

const TYPE: Both = Both("Type", "Tipo");
const NEW: Both = Both("New", "Novo");
const CHOOSE: Both = Both("Choose", "Escolher");

impl Rfid {
    /// What is typed is a type of card, whose numbers come next.
    fn begin_new(&mut self, kind: Kind) -> Step {
        let Some(card) = kind.blank() else { return Change::Stay.into() };
        self.hand = Hand::Nothing;
        self.change_numbers(card)
    }

    pub(super) fn touch_list(&mut self, place: Place, around: &mut Around<'_, '_, Options>) -> Step {
        match place {
            Place::Doors(doors, row) => {
                let door = doors.open(around.menu()).nth(row);
                match door.map(|door| (door.screen, door.about)) {
                    Some(("rfid.new", _)) => self.go(Place::Doors(Doors::New, 0)),
                    Some(("rfid.unlock.list", _)) => self.go(Place::Doors(Doors::Unlock, 0)),
                    Some(("rfid.recordings", _)) => self.go(Place::Recordings(0)),
                    Some(("rfid.add.type", _)) => self.go(Place::types(around.options.kind)),
                    Some(("rfid.unlock.ready", _)) => {
                        self.old = None;
                        self.go(Place::UnlockReady)
                    }
                    Some((screen, about)) => Step::Go(Route::Spot(Spot::new(screen).about(Line::of(about)))),
                    None => Change::Stay.into(),
                }
            }
            Place::Types(row) => {
                let Some(kind) = Kind::ALL.get(row).copied() else { return Change::Stay.into() };
                around.options.kind = kind;
                self.begin_new(kind)
            }
            _ => Change::Stay.into(),
        }
    }

    pub(super) fn select_list(&self, place: Place, touch: Touch, around: &Around<'_, '_, Options>) -> Option<Place> {
        Some(match place {
            Place::Doors(doors, row) => Place::Doors(doors, step(row, doors.open(around.menu()).count(), touch)),
            Place::Types(row) => Place::Types(leap(row, Kind::ALL.len(), touch)),
            _ => return None,
        })
    }
}

pub(super) fn show_list(place: Place, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let language = sight.language();
    match place {
        Place::Doors(doors, selected) => doors.show(sight.menu(), selected, to, language),
        Place::Types(selected) => {
            let choose = Action::press(sight.say(CHOOSE));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(Kind(kind)) = Kind::ALL.get(at) else { return };
                let row = Row::new(kind.name(), choose);
                show(match kind.manufacturer().filter(|maker| *maker != kind.name()) {
                    Some(maker) => row.detail(Detail::Text(Name(maker).into())),
                    None => row,
                });
            };
            to.view("add.type", &View::new(sight.say(NEW), list(Kind::ALL.len(), selected, &row)));
        }
        _ => {}
    }
}

pub(super) fn show_kinds(to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(WORKING), ""));
    to.view("kinds", &View::new(sight.say(TYPE), content));
}
