// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. Each has what the area knows, and draws
//! only the screens of its [`Group`]. The function that does the works of a part has the name of that group.

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Area, Around, Door, Lead, Nature, NoOptions, Returned, SdCard, Shown, Sight, Spot, Step, To, Told,
};

use crate::{
    Found, Group, Update, Work,
    heard::{self, Hears},
    show,
};

pub(crate) const COUNT: u8 = 4;

/// What does not begin where the person looks around.
pub(crate) const LEADS: &[(Lead, u8)] = &[
    (Lead::Entry("backup"), Group::Backup as u8),
    (Lead::Entry("repair"), Group::Repair as u8),
    (Lead::Operation(Operation::UpdateCheck), Group::Install as u8),
    (Lead::Operation(Operation::UpdateInstall), Group::Install as u8),
    (Lead::Operation(Operation::DeviceRecovery), Group::Install as u8),
    (Lead::Operation(Operation::SettingsSave), Group::Backup as u8),
    (Lead::Operation(Operation::SettingsRestore), Group::Backup as u8),
    (Lead::Operation(Operation::UpdateRepair), Group::Repair as u8),
];

/// The door of a part, with what draws its screens and what hears its works.
struct Part(fn(&Update, &mut Shown<'_>, &Sight<'_, NoOptions>), Hears);

pub(crate) const fn door(part: u8) -> &'static dyn Door<Update> {
    const INSTALL: u8 = Group::Install as u8;
    const BACKUP: u8 = Group::Backup as u8;
    const REPAIR: u8 = Group::Repair as u8;
    match part {
        INSTALL => &Part(Update::draw_install, heard::INSTALL),
        BACKUP => &Part(Update::draw_backup, heard::BACKUP),
        REPAIR => &Part(Update::draw_repair, heard::REPAIR),
        _ => &Part(Update::draw_look, heard::LOOK),
    }
}

impl Door<Update> for Part {
    fn open(&self, area: &mut Update, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        area.open(to, around)
    }

    fn ask(
        &self,
        area: &mut Update,
        request: &Request<'_>,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Result<(), ProblemCode> {
        area.ask(request, around)
    }

    fn nature(&self, area: &Update) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Update, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match area.not_opened {
            Some(code) => show::not_opened(to, code, sight.language()),
            None => (self.0)(area, to, sight),
        }
    }

    fn touch(&self, area: &mut Update, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.touch(touch, is_ok, around)
    }

    fn stop(&self, area: &mut Update, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.stop(around)
    }

    fn work(&self, area: &Update) -> Option<Work> {
        area.work()
    }

    fn begins(&self, area: &mut Update, work: &Work) {
        area.begins(work);
    }

    fn heard(&self, area: &mut Update, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.hears(&self.1, work, told, around.now)
    }

    fn sd_card(&self, area: &mut Update, card: SdCard, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.sd_card(card, around)
    }

    fn returned(&self, area: &mut Update, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        area.returned(with, around)
    }

    fn fold(&self, area: &Update) -> Option<Spot> {
        area.fold()
    }

    fn is_unsaved(&self, area: &Update) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Update) -> JobFound<'a> {
        area.found()
    }
}
