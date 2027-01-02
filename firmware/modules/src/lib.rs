// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the SD card: which there are, and where each of them and the firmware meet.
//! docs/architecture/modules.md says how an area gets here.
//!
//! The firmware has this crate with all areas. What is loaded from the card is made of the same source, once for each area:
//! that is a package in firmware/parts, with the feature `code` and one with the name of the area. It has nothing of the
//! others, so a change to them does not make it again.

#![no_std]
#![deny(unsafe_code)]
#![allow(unexpected_cfgs, reason = "a package only has the feature of its own area, and the firmware has none")]

#[macro_use]
mod list;
mod antenna;
mod card_works;
pub mod commands;
mod entry;
mod key_pins;
mod known;
mod login_chip;
mod marked;
mod ports;

#[cfg(feature = "code")]
oxiflipper_modules::borrow_from_the_firmware!();

// Nothing names it, and the linker needs its critical section.
#[cfg(feature = "code")]
use cortex_m as _;

pub use entry::{Begun, Errand, Head, Job, Line, Part, Told, Works, ended};
pub use known::{OwnStack, Stacks};
pub use list::Listed;
pub use marked::{Lent, Marked, Seen};

parts! {
    // The feature of an area, the area from its file in `ports`, and what its works are done with. Below it is a line for
    // each of its parts: the number that `Area::code` knows it by, its file, and what does its works.
    "badusb", badusb::Badusb, for<'p> BadusbPorts<'p> {
        0, "badusb.mod", |job| badusb::work(job.work, job.ports.files, job.ports.random, job.stop, &job.tell);
        1, "badusb-script.mod", |job| badusb::work_script(job.work, job.permit, job.ports.script(), job.held, job.stop, &mut job.change, &job.tell);
    }
    "computer", computer::Computer, for<'p> ComputerPorts<'p> {
        0, "computer.mod", |job| ports::computer::work(job);
    }
    "connection", connection::Connection, for<'p> ConnectionPorts<'p> {
        0, "connection.mod", |job| ports::connection::work(job);
    }
    "diagnostics", diagnostics::Diagnostics, for<'p> DiagnosticsPorts<'p> {
        0, "diagnostics.mod", |job| diagnostics::run(job.work, job.change, job.permit, job.ports.own(), job.stop, &job.tell);
        1, "diagnostics-reach.mod", |job| diagnostics::run_reach(job.work, job.permit, job.ports.reach(), job.held, job.stop, &job.tell);
    }
    "files", files::Files, for<'p> FilesPorts<'p> {
        0, "files.mod", |job| job.ports.worker(job.stop, &job.tell).look(job.work, job.held);
        1, "files-errands.mod", |job| job.ports.worker(job.stop, &job.tell).run_errand(job.work, job.held, job.permit);
        2, "files-jobs.mod", |job| job.ports.worker(job.stop, &job.tell).run_job(job.work, job.permit);
        3, "files-unpack.mod", |job| ports::files::unpack(&mut job);
        4, "files-delete.mod", |job| job.ports.worker(job.stop, &job.tell).run_deleting(job.work, job.permit);
        5, "files-make.mod", |job| job.ports.worker(job.stop, &job.tell).run_making(job.work, job.permit);
        6, "files-answer.mod", |job| job.ports.worker(job.stop, &job.tell).answer(job.work);
    }
    "find", find::Find, for<'p> FindPorts<'p> {
        0, "find.mod", |job| ports::find::work(job);
    }
    "ibutton", ibutton::Ibutton, for<'p> IbuttonPorts<'p> {
        0, "ibutton.mod", |job| ports::ibutton::work(job);
        1, "ibutton-copy.mod", |job| ports::ibutton::copy(job);
    }
    "infrared", infrared::Infrared, for<'p> InfraredPorts<'p> {
        0, "infrared.mod", |job| infrared::run(job.work, job.ports, job.held, job.stop, &job.tell);
        1, "infrared-learn.mod", |job| infrared::run_learning(job.work, job.ports, job.held, job.stop, &job.tell);
        2, "infrared-universal.mod", |job| infrared::run_universal(job.work, job.ports, job.held, job.stop, &job.tell);
        3, "infrared-edit.mod", |job| infrared::run_editing(job.work, job.ports, job.held, job.stop, &job.tell);
        4, "infrared-save.mod", |job| infrared::run_saving(job.work, job.ports, job.held, job.stop, &job.tell);
        5, "infrared-agent.mod", |job| infrared::run_agent(job.work, job.ports, job.held, job.stop, &job.tell);
        6, "infrared-collect.mod", |job| infrared::run_collecting(job.work, job.ports, job.held, job.stop, &job.tell);
    }
    "login", login::Login, for<'p> LoginPorts<'p> {
        0, "login.mod", |job| ports::login::work(job);
    }
    "look", look::Look, for<'p> LookPorts<'p> {
        0, "look.mod", |job| ports::look::work(&mut job);
    }
    "mine", mine::Mine, for<'p> MinePorts<'p> {
        0, "mine.mod", |job| ports::mine::work(job);
        1, "mine-once.mod", |job| ports::mine::work_once(job);
        2, "mine-edit.mod", |job| ports::mine::work(job);
    }
    "mods", mods::Mods, for<'p> ModsPorts<'p> {
        0, "mods.mod", |job| ports::mods::work(job);
    }
    "nfc", nfc::Nfc, for<'p> NfcPorts<'p> {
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
        26, "nfc-act-v.mod", |job| nfc::parts::acts_as_v(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        27, "nfc-act-number.mod", |job| nfc::parts::acts_as_number(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        28, "nfc-copy.mod", |job| nfc::parts::copies(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        29, "nfc-unlock.mod", |job| nfc::parts::unlocks_tags(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        30, "nfc-unlock-slix.mod", |job| nfc::parts::unlocks_slix(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        31, "nfc-unlock-felica.mod", |job| nfc::parts::unlocks_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        32, "nfc-scan.mod", |job| nfc::parts::scans(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        33, "nfc-talk.mod", |job| nfc::parts::talks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        34, "nfc-act-felica.mod", |job| nfc::parts::acts_as_felica(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        35, "nfc-act-type4.mod", |job| nfc::parts::acts_as_type_4(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        36, "nfc-log.mod", |job| nfc::parts::logs(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
        37, "nfc-scan-blocks.mod", |job| nfc::parts::scans_blocks(job.work, job.permit, job.ports.near(), job.held, job.stop, &job.tell);
    }
    "parts", parts::Parts, for<'p> PartsPorts<'p> {
        0, "parts.mod", |job| ports::parts::work(&mut job);
    }
    "pins", pins::Pins, for<'p> PinsPorts<'p> {
        0, "pins.mod", |job| pins::perform(job.work, job.ports.plain(), job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
        1, "pins-wired.mod", |job| pins::perform_wired(job.work, job.ports.wired(), job.held, job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
        2, "pins-serial.mod", |job| pins::perform_uart(job.work, job.ports.uart(job.change), job.permit.map(|permit| permit as &dyn Permit), job.stop, &job.tell);
    }
    "rfid", rfid::Rfid, for<'p> RfidPorts<'p> {
        0, "rfid.mod", |job| rfid::read(job.work, job.ports.with(job.permit), job.stop, &job.tell);
        1, "rfid-keep.mod", |job| rfid::keep(job.work, job.ports.with(job.permit), job.stop, &job.tell);
        2, "rfid-copy.mod", |job| rfid::copy(job.work, job.ports.with(job.permit), job.stop, &job.tell);
        3, "rfid-unlock.mod", |job| rfid::unlock(job.work, job.ports.with(job.permit), job.stop, &job.tell);
        4, "rfid-type.mod", |job| rfid::type_in(job.work, job.ports.with(job.permit), job.stop, &job.tell);
        5, "rfid-record.mod", |job| rfid::record(job.work, job.ports.with(job.permit), job.stop, &job.tell);
    }
    "scripts", scripts::Scripts, for<'p> ScriptsPorts<'p> {
        0, "scripts.mod", |job| ports::scripts::work(job);
    }
    "settings", settings::Settings, for<'p> SettingsPorts<'p> {
        0, "settings.mod", |job| ports::settings::work(&mut job);
        1, "settings-facts.mod", |job| ports::settings::look(&mut job);
    }
    "subghz", subghz::Subghz, for<'p> SubghzPorts<'p> {
        0, "subghz.mod", |job| subghz::begins(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        1, "subghz-listen.mod", |job| subghz::hears(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        2, "subghz-found.mod", |job| subghz::finds(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        3, "subghz-name.mod", |job| subghz::names(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        4, "subghz-record-name.mod", |job| subghz::names_recording(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        5, "subghz-details.mod", |job| subghz::tells(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        6, "subghz-settings.mod", |job| subghz::sets(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        7, "subghz-record.mod", |job| subghz::records(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        8, "subghz-inside.mod", |job| subghz::looks_inside(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        9, "subghz-saved.mod", |job| subghz::opens(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        10, "subghz-counter.mod", |job| subghz::counts(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        11, "subghz-new.mod", |job| subghz::makes(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        12, "subghz-teach.mod", |job| subghz::teaches(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        13, "subghz-learn.mod", |job| subghz::learns(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        14, "subghz-choose.mod", |job| subghz::chooses(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        15, "subghz-search.mod", |job| subghz::searches(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        16, "subghz-agent-send.mod", |job| subghz::sends_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        17, "subghz-agent-listen.mod", |job| subghz::hears_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        18, "subghz-agent-decode.mod", |job| subghz::decodes_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        19, "subghz-agent-new.mod", |job| subghz::makes_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        20, "subghz-agent-look.mod", |job| subghz::looks_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        21, "subghz-kept.mod", |job| subghz::settles(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        22, "subghz-trouble.mod", |job| subghz::fails(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        23, "subghz-draft.mod", |job| subghz::drafts(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        24, "subghz-save.mod", |job| subghz::saves(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        25, "subghz-saved-details.mod", |job| subghz::tells_saved(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        26, "subghz-radio.mod", |job| subghz::tunes(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        27, "subghz-agent-file.mod", |job| subghz::reads_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        28, "subghz-agent-record.mod", |job| subghz::records_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        29, "subghz-agent-save.mod", |job| subghz::writes_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        30, "subghz-agent-teach.mod", |job| subghz::teaches_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
        31, "subghz-agent-keep.mod", |job| subghz::keeps_for_program(job.work, job.ports.tools(job.permit, job.change), job.held, job.stop, &job.tell);
    }
    "update", update::Update, for<'p> UpdatePorts<'p> {
        0, "update.mod", |job| ports::update::look(&mut job);
        1, "update-install.mod", |job| ports::update::install(&mut job);
        2, "update-backup.mod", |job| ports::update::backup(&mut job);
        3, "update-repair.mod", |job| ports::update::repair(&mut job);
    }
}
