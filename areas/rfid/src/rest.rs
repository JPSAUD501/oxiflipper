// SPDX-License-Identifier: GPL-3.0-only

//! The door of a part after the first.

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{Area as _, Around, Door, Nature, NewNames, Returned, Shown, Sight, Spot, Step, To, Told, Wrong};

use crate::{Found, Options, Rfid, Work};

/// What only one part does. It leads only to screens of that part.
pub(crate) trait Does {
    fn open(&self, area: &mut Rfid, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()>;
    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong>;
    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>);
    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step;
    /// Whether something is typed that would be lost.
    fn is_typing(&self, area: &Rfid) -> bool;
    fn work(&self, area: &Rfid) -> Option<Work>;
    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>) -> Step;
    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a>;
}

/// The rest is short and the same for every screen, so each part has it.
pub(crate) struct Rest<P>(pub P);

impl<P: Does + Sync> Door<Rfid> for Rest<P> {
    fn open(&self, area: &mut Rfid, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        self.0.open(area, to, around)
    }

    fn ask(
        &self,
        area: &mut Rfid,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        (area.asked, area.names) = (request.operation(), NewNames::of(around.settings()));
        self.0.asked(area, request).map_err(|wrong| around.refuses(wrong))
    }

    fn nature(&self, area: &Rfid) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.0.show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.0.touch(area, touch, is_ok, around)
    }

    fn end(&self, area: &mut Rfid, around: &mut Around<'_, '_, Options>) -> Step {
        area.end(around)
    }

    fn stop(&self, area: &mut Rfid, around: &mut Around<'_, '_, Options>) -> Step {
        area.stop(around)
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        self.0.work(area)
    }

    fn begins(&self, area: &mut Rfid, work: &Work) {
        area.begins(work);
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        self.0.heard(area, work, told)
    }

    fn returned(&self, area: &mut Rfid, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        area.returned(with, around)
    }

    fn fold(&self, area: &Rfid) -> Option<Spot> {
        area.fold()
    }

    fn is_unsaved(&self, area: &Rfid) -> bool {
        area.waiting.is_only_here() || self.0.is_typing(area)
    }

    fn found<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        self.0.gives(area)
    }
}
