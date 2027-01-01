// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use embassy_futures::select::{Either, select};
use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_infrared::{
    Found, Held, Light, Out, Ports, Work, run, run_agent, run_collecting, run_editing, run_learning, run_saving,
    run_universal,
};
use oxiflipper_ports::{Files, Sender, Stop};
use oxiflipper_ui::{Ending, Permit, Work as _, oxi::Effect};

use crate::{
    ports::{
        clock::Ticking,
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp, ModulePin},
        pins::Kept,
        power::Given,
    },
    shared::Shared,
    signals::{Dma, Lane, Rings},
};

/// How many places its [`Rings`] have. A signal of the shortest pulses, which are of 50 us, takes 25 ms to fill them.
pub const PLACES: usize = 512;

/// What a work takes, for the runner. The pin of a module is not in it: whoever has that is told to the person by name.
pub fn needs(work: &Work) -> Needs {
    if uses_light(work) { Needs::INFRARED } else { Needs::NOTHING }
}

fn uses_light(work: &Work) -> bool {
    matches!(work.effect(), Effect::Listens | Effect::Sends)
}

/// What the task that runs the jobs lends to one of them.
pub struct Lent<'a> {
    pub shared: &'static Shared,
    pub rings: &'a mut Rings<'static>,
    pub files: Files<'a>,
    /// The room of its area.
    pub held: &'a mut Held,
}

/// Does one work of the area, from the moment that it is its turn. All that it takes rests again when this is dropped.
///
/// `part` is the one of the ticket, `permit` that of the order, and `stop` and `tell` are of the job.
pub async fn work(
    part: u8,
    work: &Work,
    permit: Option<&Permit>,
    lent: Lent<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Lent { shared, rings, files, held } = lent;
    let mut turn = None;
    if uses_light(work) {
        let Ok(bench) = stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
        turn = Some(bench);
    }
    let light = Cell::new(Light::Inside);
    let lamp = || match light.get() {
        Light::Inside => Lamp::Inside,
        Light::Module => Lamp::Module,
    };
    let kept = Kept::new("Infrared", None);
    let mut power = Given::to_person(shared);
    let lane;
    let (mut ear, mut emitter) = (None, None);
    if let Some(bench) = turn.as_deref_mut() {
        lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        ear = Some(InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane));
        let (timer, inside) = (bench.timer_1.reborrow(), &mut bench.infrared_out);
        emitter = Some(InfraredLight::new(timer, inside, ModulePin::Kept(&kept), &lane, &lamp));
    }
    let permit = permit.filter(|permit| permit.effect() == Effect::Sends);
    let out = emitter.as_mut().zip(permit).map(|(emitter, permit)| Out {
        sender: Sender::new(emitter, permit, stop),
        light: &light,
        power: &mut power,
        permit,
    });
    let ports = Ports { files, ear: ear.as_mut().map(|ear| ear as _), out, pins: &mut &kept, clock: &Ticking };
    let does = async {
        match part {
            0 => run(work, ports, held, stop, tell).await,
            1 => run_learning(work, ports, held, stop, tell).await,
            2 => run_universal(work, ports, held, stop, tell).await,
            3 => run_editing(work, ports, held, stop, tell).await,
            4 => run_saving(work, ports, held, stop, tell).await,
            6 => run_collecting(work, ports, held, stop, tell).await,
            _ => run_agent(work, ports, held, stop, tell).await,
        }
    };
    match select(does, kept.keep()).await {
        Either::First(ending) => ending,
        Either::Second(()) => Ending::Stopped,
    }
}
