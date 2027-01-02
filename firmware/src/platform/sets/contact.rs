// SPDX-License-Identifier: GPL-3.0-only

//! The contact for the keys of iButton.

use core::marker::PhantomData;

use oxiflipper_ports::Stop;

use super::{Done, Ibutton, Lacks, PLACES, Sets, WithIbutton, dma, find_room};
use crate::{
    ports::{contact::IButton, key_pins::KeyPins, power::Given},
    signals::{Ear, ibutton::Wire},
    wait_room::WaitRoom,
};

pub async fn drive(sets: Sets, stop: &Stop, does: WithIbutton<'_>) -> Done {
    let mut space = sets.rings::<PLACES>().ok_or(Lacks::Room)?;
    let mut bench = sets.bench(stop).await?;
    let bench = &mut *bench;
    let ear = Ear {
        timer: bench.timer_2.reborrow(),
        dma: dma!(bench, space),
        comparator: bench.rfid_comparator.reborrow(),
        pin: bench.rfid_in.reborrow(),
    };
    let wire = Wire {
        contact: bench.ibutton.reborrow(),
        line: bench.line_14.reborrow(),
        edge: &mut bench.line_14_interrupt,
        timer: bench.timer_1.reborrow(),
        alarm: &mut bench.timer_1_round,
        pull: bench.nfc_or_rfid.reborrow(),
    };
    let room = find_room(sets.shelves, || WaitRoom::new(sets.arena)).ok_or(Lacks::Room)?;
    let mut contact = KeyPins::new(IButton::new(wire, ear), room);
    let mut power = Given::to_person(sets.shared);
    let does = does(Ibutton { contact: &mut contact, power: &mut power, longer: PhantomData });
    Ok(does.ok_or(Lacks::Room)?.await)
}
