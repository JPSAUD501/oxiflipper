// SPDX-License-Identifier: GPL-3.0-only

//! The scripts: the engine of the area, over the arena and the parts on the card. The two halves that read and run a
//! script are parts too, so nothing of them is counted here.

use embassy_futures::select::{Either3, select3};
use oxiflipper_app::Tell;
use oxiflipper_area_scripts::{
    Scripts,
    engine::{Console, Drivers, Engine, PATHS, Ports, Standing},
};
use oxiflipper_firmware_modules::ScriptsPorts;
use oxiflipper_modules::{FOLDER, Listed, Source};
use oxiflipper_ports::{Card, Files, ImageSlot, Permit as Allows, Sheet, Stand};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::Device;
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, Order};

use crate::{
    areas::Running,
    card::Keeper,
    engine::{InArena, Shelf},
    from_card::OnCard,
    handed,
    made::MANIFEST,
    people::World,
    ports::{
        battery, beacons::OfGuest, clock::Ticking, codes::Codes, person::Person, pins::Kept, serial_ear,
        wires as chips_of, wires::TwoWires,
    },
    slips::Work,
    stand::Stack,
    works::{Doing, Makers, NO_ROOM, disk_of, lasting, later},
};

/// How much of what a script prints is kept.
const PRINTED: usize = 4 * 1024;

/// In words, for the engine of the area. scripts/script-test/run.py says what is left of it.
const STACK: usize = 6 * 1024 / 4;

/// These have no place for what they ask, so the firmware will have to keep a random number and the zone ready for them.
static DEVICE: Device = Device { random: handed, now: handed, ahead: |_| handed() };

/// The files of the engine and of the library, on the card.
struct Parts(&'static Keeper);

impl Shelf for Parts {
    type Error = Error;

    fn open<T>(
        &self,
        here: Stand<'_>,
        listed: &'static Listed,
        reads: impl FnOnce(&mut dyn Source<Error = Error>) -> T,
    ) -> Result<T, ProblemCode> {
        let mut card = OnCard::take(self.0, here).map_err(|_| ProblemCode::Busy)?;
        let mut file = card.open(FOLDER, listed.name).map_err(|_| ProblemCode::NotFound)?;
        Ok(reads(&mut file))
    }
}

/// What stays between two works. Nobody has a place for it yet.
struct Host {
    stack: &'static mut Stack<STACK>,
    engine: &'static mut Engine<'static, InArena<Parts>>,
    console: &'static Console,
    standing: &'static mut Standing,
}

impl Host {
    fn of(&World { arena, keeper, .. }: &World) -> Option<Self> {
        let printed = lasting(arena, || [0; PRINTED])?;
        let machine = InArena::new(arena, &MANIFEST, Parts(keeper));
        Some(Self {
            stack: lasting(arena, Stack::new)?,
            engine: lasting(arena, || Engine::new(machine, &DEVICE, printed))?,
            console: lasting(arena, Console::default)?,
            standing: lasting(arena, Standing::default)?,
        })
    }
}

/// Does a work of the area. What is read of the card without running anything is done by the part that has those screens, and
/// stands on the stack of the engine, which has nothing to do meanwhile.
pub async fn work(doing: Doing<'_>, running: &Running<'_>, order: &Order<Work>, card: &dyn Card) -> Ending {
    let (world, stop) = (doing.world, running.stop());
    let Some(work) = doing.work::<Scripts>() else { return Ending::Failed(ProblemCode::Failed) };
    let Some(Host { stack, engine, console, standing }) = Host::of(world) else { return NO_ROOM };
    if work.looks() {
        let looks = stack.run(|here| {
            let here = Stand::new(here, stop);
            here.end(doing.go::<Scripts>(ScriptsPorts { files: Files::new(card), standing: &mut *standing, here }))
        });
        let ending = looks.await.unwrap_or(Ending::Stopped);
        if ending != Ending::Done || !work.runs() {
            return ending;
        }
    }

    let World { arena, shared, random, roles, keeper, .. } = *world;
    let telling = order.work.telling::<Scripts>(running.tell());
    let (tell, changes) = (Tell::new(&telling), running.changes());
    let permit = order.permit.as_ref().map(|permit| permit as &dyn Allows);
    let kept = Kept::new("Script", None);
    let mut pins = &kept;
    let mut serial = serial_ear::Ear::default();
    let chips = chips_of::Desk::new();
    let work_of_chips = core::pin::pin!(None);
    let mut wires = TwoWires::new(&chips, work_of_chips, chips_of::work);
    let mut keyboard = world.keyboard;
    let beacons = OfGuest::new(roles);
    let mut disk = world.lender.borrow_mut();
    let (mut cipher, mut codes) = (Makers::open(shared).await, Codes::default());
    let (slot, sheet) = (ImageSlot::new(), Sheet::new());
    let person = Person::new();
    let later = later::<Scripts>(&changes);
    let served = async {
        match disk_of(arena, &slot, &sheet, keeper) {
            Some(disk) => disk.await,
            None => core::future::pending().await,
        }
    };
    let does = stack.run(|here| {
        let mut ports = Ports {
            files: Files::new(card),
            images: &slot,
            clock: &Ticking,
            paths: PATHS,
            battery: &battery::Kept,
            random,
            person: &person,
            name: handed(),
            language: handed(),
            console,
            standing,
            here: Stand::new(here, stop),
            drivers: Drivers {
                permit,
                pins: Some(&mut pins),
                serial: Some(&mut serial),
                wires: Some(&mut wires),
                keyboard: Some(&mut keyboard),
                beacons: Some(&beacons),
                disk: Some(&mut *disk),
                // It is only there with the bench, which a script does not always want.
                radio: handed(),
                cipher: cipher.as_mut().map(|cipher| cipher as _),
                codes: Some(&mut codes),
                limits: handed(),
            },
        };
        let ending = engine.work(work, &mut ports, &later, &tell);
        // Something else wants the memory, or the person comes back to what is paused.
        core::hint::black_box(engine.put_away(ports.files.at(ports.here)).is_ok());
        ending
    });
    match select3(does, kept.keep(), served).await {
        Either3::First(ending) => ending,
        Either3::Second(()) | Either3::Third(()) => Ending::Stopped,
    }
}
