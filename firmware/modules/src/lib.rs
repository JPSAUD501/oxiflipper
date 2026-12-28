// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the SD card: which there are, and where each of them and the firmware meet.
//! docs/architecture/modules.md says how an area gets here.

#![no_std]
#![deny(unsafe_code)]

#[macro_use]
mod list;
mod entry;
mod key_pins;
mod login_chip;
#[cfg(feature = "code")]
mod panic;
mod ports;

// Nothing names it, and the linker needs its critical section.
#[cfg(feature = "code")]
use cortex_m as _;
use oxiflipper_area_badusb::{self as badusb, Badusb};
use oxiflipper_area_nfc::{self as nfc, Nfc};
use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_ports::Permit;

pub use entry::{Begun, Head, Job, Panicked, Part, Works, ended};
pub use key_pins::KeyPins;
pub use list::Listed;
pub use login_chip::{Curve, LoginChip};
pub use ports::{Antenna, BadusbPorts, NfcPorts, PinsPorts};

parts! {
    // An area, and what its works are done with. Below it is a line for each of its parts: the number that `Area::code`
    // knows it by, its file, and what does its works.
    Badusb, for<'p> BadusbPorts<'p> {
        0, "badusb.mod", |job| badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell);
        1, "badusb-script.mod", |job| badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut || (job.change)(), &job.tell);
    }
    Nfc, for<'p> NfcPorts<'p> {
        0, "nfc.mod", |job| nfc::parts::reads_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        1, "nfc-read-blocks.mod", |job| nfc::parts::reads_blocks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        2, "nfc-read-other.mod", |job| nfc::parts::reads_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        3, "nfc-begin.mod", |job| nfc::parts::begins(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        4, "nfc-open.mod", |job| nfc::parts::opens(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        5, "nfc-tag.mod", |job| nfc::parts::knows_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        6, "nfc-ticket.mod", |job| nfc::parts::knows_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        7, "nfc-desfire.mod", |job| nfc::parts::knows_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        8, "nfc-felica.mod", |job| nfc::parts::knows_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        9, "nfc-tag-more.mod", |job| nfc::parts::tells_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        10, "nfc-ticket-more.mod", |job| nfc::parts::tells_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        11, "nfc-desfire-more.mod", |job| nfc::parts::tells_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        12, "nfc-felica-more.mod", |job| nfc::parts::tells_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        13, "nfc-tag-facts.mod", |job| nfc::parts::facts_of_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        14, "nfc-ticket-facts.mod", |job| nfc::parts::facts_of_tickets(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        15, "nfc-desfire-facts.mod", |job| nfc::parts::facts_of_desfire(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        16, "nfc-felica-facts.mod", |job| nfc::parts::facts_of_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        17, "nfc-tag-memory.mod", |job| nfc::parts::shows_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        18, "nfc-memory.mod", |job| nfc::parts::shows_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        19, "nfc-draft.mod", |job| nfc::parts::drafts_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        20, "nfc-draft-other.mod", |job| nfc::parts::drafts_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        21, "nfc-save.mod", |job| nfc::parts::saves_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        22, "nfc-save-other.mod", |job| nfc::parts::saves_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        23, "nfc-change.mod", |job| nfc::parts::changes_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        24, "nfc-change-other.mod", |job| nfc::parts::changes_others(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        25, "nfc-act.mod", |job| nfc::parts::acts_as_tag(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        26, "nfc-act-other.mod", |job| nfc::parts::acts_as_other(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        27, "nfc-act-number.mod", |job| nfc::parts::acts_as_number(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        28, "nfc-copy.mod", |job| nfc::parts::copies(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        29, "nfc-unlock.mod", |job| nfc::parts::unlocks_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        30, "nfc-unlock-slix.mod", |job| nfc::parts::unlocks_slix(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        31, "nfc-unlock-felica.mod", |job| nfc::parts::unlocks_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        32, "nfc-scan.mod", |job| nfc::parts::scans(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        33, "nfc-talk.mod", |job| nfc::parts::talks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
    }
    Pins, for<'p> PinsPorts<'p> {
        0, "pins.mod", |job| pins::perform(job.work, job.ports.plain(), job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
        1, "pins-wired.mod", |job| pins::perform_wired(job.work, job.ports.wired(job.change), job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
    }
}
