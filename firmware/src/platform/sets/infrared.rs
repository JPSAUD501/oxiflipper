// SPDX-License-Identifier: GPL-3.0-only

//! The ear and the light of infrared, also that of a module on the header.

use core::{cell::Cell, marker::PhantomData};

use embassy_futures::select::{Either, select};
use oxiflipper_area_infrared::Light;
use oxiflipper_ports::Stop;

use super::{Done, Infrared, Lacks, PLACES, Sets, WithInfrared, dma};
use crate::{
    ports::{
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp, ModulePin},
        pins::Kept,
        power::Given,
    },
    signals::Lane,
};

pub async fn drive(sets: Sets, stop: &Stop, does: WithInfrared<'_>) -> Done {
    let mut space = sets.rings::<PLACES>().ok_or(Lacks::Room)?;
    let mut bench = sets.bench(stop).await?;
    let bench = &mut *bench;
    let lane = Lane::new(dma!(bench, space));
    let light = Cell::new(Light::Inside);
    let lamp = || match light.get() {
        Light::Inside => Lamp::Inside,
        Light::Module => Lamp::Module,
    };
    let kept = Kept::new("Infrared", None);
    let mut power = Given::to_person(sets.shared);
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let (inside, pin) = (&mut bench.infrared_out, ModulePin::Kept(&kept));
    let mut emitter = InfraredLight::new(bench.timer_1.reborrow(), inside, pin, &lane, &lamp);
    let mut pins = &kept;
    let does = does(Infrared {
        ear: &mut ear,
        emitter: &mut emitter,
        light: &light,
        power: &mut power,
        pins: &mut pins,
        longer: PhantomData,
    });
    match select(does.ok_or(Lacks::Room)?, kept.keep()).await {
        Either::First(ending) => Ok(ending),
        Either::Second(()) => Err(Lacks::Pin),
    }
}
