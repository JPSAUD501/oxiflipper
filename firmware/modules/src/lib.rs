// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the SD card: which there are, and where each of them and the firmware meet.
//! docs/architecture/modules.md says how an area gets here.

#![no_std]
#![deny(unsafe_code)]

#[macro_use]
mod list;
pub mod commands;
mod entry;
#[cfg(feature = "code")]
mod panic;
mod ports;

// Nothing names it, and the linker needs its critical section.
#[cfg(feature = "code")]
use cortex_m as _;
use oxiflipper_area_badusb::{self as badusb, Badusb};
use oxiflipper_area_computer::Computer;
use oxiflipper_area_diagnostics::{Diagnostics, job as diagnostics};
use oxiflipper_area_files::{self as files, Files};
use oxiflipper_area_find::Find;
use oxiflipper_area_ibutton::Ibutton;
use oxiflipper_area_infrared::Infrared;
use oxiflipper_area_login::Login;
use oxiflipper_area_look::{self as look, Look};
use oxiflipper_area_mods::Mods;
use oxiflipper_area_nfc::{self as nfc, Nfc};
use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_area_subghz::{self as subghz, Subghz};
use oxiflipper_area_update::{self as update, Update};
use oxiflipper_packages as packages;
use oxiflipper_ports::Permit;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::Workspace;

pub use entry::{Begun, Head, Job, Panicked, Part, Works, ended};
pub use list::Listed;
pub use ports::{
    Antenna, BadusbPorts, Contacts, DiagnosticsPorts, FilesPorts, Lent, LentContacts, LentTests, NfcPorts, PinsPorts,
    Tests,
};

parts! {
    // An area, and what its works are done with. Below it is a line for each of its parts: the number that `Area::code`
    // knows it by, its file, and what does its works. A part whose works are done by whoever has the driver says no more
    // than its file.
    Infrared {
        0, "infrared.mod";
        1, "infrared-learning.mod";
        2, "infrared-universal.mod";
        3, "infrared-editing.mod";
        4, "infrared-saving.mod";
        5, "infrared-agent.mod";
    }
    Subghz, for<'p> subghz::Tools<'p, oxiflipper_ui::Permit> {
        0, "subghz.mod", |job| simple(subghz::begins(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        1, "subghz-hears.mod", |job| simple(subghz::hears(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        2, "subghz-finds.mod", |job| simple(subghz::finds(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        3, "subghz-names.mod", |job| simple(subghz::names(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        4, "subghz-names-recording.mod", |job| simple(subghz::names_recording(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        5, "subghz-tells.mod", |job| simple(subghz::tells(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        6, "subghz-sets.mod", |job| simple(subghz::sets(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        7, "subghz-records.mod", |job| simple(subghz::records(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        8, "subghz-looks-inside.mod", |job| simple(subghz::looks_inside(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        9, "subghz-opens.mod", |job| simple(subghz::opens(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        10, "subghz-counts.mod", |job| simple(subghz::counts(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        11, "subghz-makes.mod", |job| simple(subghz::makes(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        12, "subghz-teaches.mod", |job| simple(subghz::teaches(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        13, "subghz-learns.mod", |job| simple(subghz::learns(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        14, "subghz-chooses.mod", |job| simple(subghz::chooses(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        15, "subghz-searches.mod", |job| simple(subghz::searches(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        16, "subghz-sends-for-program.mod", |job| simple(subghz::sends_for_program(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        17, "subghz-hears-for-program.mod", |job| simple(subghz::hears_for_program(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        18, "subghz-decodes-for-program.mod", |job| simple(subghz::decodes_for_program(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        19, "subghz-makes-for-program.mod", |job| simple(subghz::makes_for_program(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
        20, "subghz-looks-for-program.mod", |job| simple(subghz::looks_for_program(job.work, subghz::Tools { permit: job.permit, ..job.ports }, job.held, job.stop, &job.tell));
    }
    Ibutton {
        0, "ibutton.mod";
    }
    Files, for<'p> FilesPorts<'p> {
        0, "files.mod", |job| async { job.ports.worker(job.stop, &job.tell).look(job.work, job.held).await };
        1, "files-errands.mod", |job| async { job.ports.worker(job.stop, &job.tell).run_errand(job.work, job.held, job.permit).await };
        2, "files-jobs.mod", |job| async { job.ports.worker(job.stop, &job.tell).run_job(job.work, job.permit).await };
        3, "files-unpacking.mod", |job| async {
            let FilesPorts { card, images, clock, space } = job.ports;
            let worker = files::Worker { card, images, clock, stop: job.stop, tell: &job.tell };
            worker.run_unpacking(job.work, job.permit, space).await
        };
    }
    Badusb, for<'p> BadusbPorts<'p> {
        0, "badusb.mod", |job| simple(badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell));
        1, "badusb-script.mod", |job| simple(badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut || (job.change)(), &job.tell));
    }
    Computer {
        0, "computer.mod";
    }
    Login {
        0, "login.mod";
    }
    Nfc, for<'p> NfcPorts<'p> {
        0, "nfc.mod", |job| simple(nfc::parts::reads_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        1, "nfc-read-blocks.mod", |job| simple(nfc::parts::reads_blocks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        2, "nfc-read-other.mod", |job| simple(nfc::parts::reads_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        3, "nfc-begin.mod", |job| simple(nfc::parts::begins(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        4, "nfc-open.mod", |job| simple(nfc::parts::opens(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        5, "nfc-tag.mod", |job| simple(nfc::parts::knows_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        6, "nfc-ticket.mod", |job| simple(nfc::parts::knows_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        7, "nfc-desfire.mod", |job| simple(nfc::parts::knows_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        8, "nfc-felica.mod", |job| simple(nfc::parts::knows_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        9, "nfc-tag-more.mod", |job| simple(nfc::parts::tells_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        10, "nfc-ticket-more.mod", |job| simple(nfc::parts::tells_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        11, "nfc-desfire-more.mod", |job| simple(nfc::parts::tells_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        12, "nfc-felica-more.mod", |job| simple(nfc::parts::tells_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        13, "nfc-tag-facts.mod", |job| simple(nfc::parts::facts_of_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        14, "nfc-ticket-facts.mod", |job| simple(nfc::parts::facts_of_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        15, "nfc-desfire-facts.mod", |job| simple(nfc::parts::facts_of_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        16, "nfc-felica-facts.mod", |job| simple(nfc::parts::facts_of_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        17, "nfc-tag-memory.mod", |job| simple(nfc::parts::shows_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        18, "nfc-memory.mod", |job| simple(nfc::parts::shows_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        19, "nfc-draft.mod", |job| simple(nfc::parts::drafts_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        20, "nfc-draft-other.mod", |job| simple(nfc::parts::drafts_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        21, "nfc-save.mod", |job| simple(nfc::parts::saves_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        22, "nfc-save-other.mod", |job| simple(nfc::parts::saves_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        23, "nfc-change.mod", |job| simple(nfc::parts::changes_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        24, "nfc-change-other.mod", |job| simple(nfc::parts::changes_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        25, "nfc-act.mod", |job| simple(nfc::parts::acts_as_tag(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        26, "nfc-act-other.mod", |job| simple(nfc::parts::acts_as_other(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        27, "nfc-act-number.mod", |job| simple(nfc::parts::acts_as_number(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        28, "nfc-copy.mod", |job| simple(nfc::parts::copies(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        29, "nfc-unlock.mod", |job| simple(nfc::parts::unlocks_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        30, "nfc-unlock-slix.mod", |job| simple(nfc::parts::unlocks_slix(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        31, "nfc-unlock-felica.mod", |job| simple(nfc::parts::unlocks_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        32, "nfc-scan.mod", |job| simple(nfc::parts::scans(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
        33, "nfc-talk.mod", |job| simple(nfc::parts::talks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell));
    }
    Pins, for<'p> PinsPorts<'p> {
        0, "pins.mod", |job| simple(pins::perform(job.work, job.ports.plain(), job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell));
        1, "pins-wired.mod", |job| simple(pins::perform_wired(job.work, job.ports.wired(job.change), job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell));
    }
    Mods {
        0, "mods.mod";
    }
    Find {
        0, "find.mod";
    }
    Look, for<'p> look::Tools<'p, 'p> {
        0, "look.mod", |job| async {
            match job.stop.race(|| look::work(job.work, job.permit, job.ports, &job.tell)).await {
                Ok(done) => ended(done),
                Err(_) => Ending::Stopped,
            }
        };
    }
    Update, for<'p> (packages::Ports<'p>, &'p mut Workspace) {
        0, "update.mod", |job| async {
            let (ports, space) = job.ports;
            let program = job.permit.and_then(|permit| permit.program()).map(|name| name.as_str());
            let asker = packages::Asker { permit: job.permit.map(|permit| permit as &dyn Permit), program };
            update::work(job.work, ports, asker, space, job.stop, &job.tell).await
        };
    }
    Diagnostics, for<'p> DiagnosticsPorts<'p> {
        0, "diagnostics.mod", |job| simple(diagnostics::run(job.work, job.change, job.permit, job.ports.own(), job.stop, &job.tell));
        1, "diagnostics-reach.mod", |job| simple(diagnostics::run_reach(job.work, job.permit, job.ports.reach(), job.held, job.stop, &job.tell));
    }
}

/// For a work that only says what went wrong.
async fn simple(work: impl Future<Output = Result<(), ProblemCode>>) -> Ending {
    ended(work.await)
}
