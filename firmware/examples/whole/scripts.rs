// SPDX-License-Identifier: GPL-3.0-only

//! The scripts: the engine of the area, over the arena and the parts on the card. The two halves that read and run a
//! script are parts too, so nothing of them is counted here.

use core::{cell::RefMut, future::pending};

use embassy_futures::select::{Either3, select3};
use oxiflipper_app::Tell;
use oxiflipper_area_scripts::{
    Scripts, Use, Uses,
    engine::{Drivers, Engine, Lent, PATHS, Ports, Standing, Stored, Typing, Wired},
};
use oxiflipper_firmware_modules::ScriptsPorts;
use oxiflipper_modules::{FOLDER, Listed, Source};
use oxiflipper_ports::{Card, Files, ImageSlot, Permit as Allows, Sheet, Stand, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::Device;
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, Order};

use crate::{
    areas::Running,
    arena::Movable,
    card::Keeper,
    engine::{InArena, Shelf},
    from_card::OnCard,
    handed,
    kept::Kept,
    made::MANIFEST,
    people::World,
    ports::{
        battery, beacons::OfGuest, clock::Ticking, codes::Codes, person::Person, pins::Kept as Pins, serial_ear,
        wires::TwoWires,
    },
    slips::Work,
    stand::Stack,
    works::{Doing, Makers, NO_ROOM, disk_of, later},
};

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

/// What stays of the scripts between two works. Once none is paused it is only there for who wants to read on, and goes when
/// something else needs the memory.
struct Host {
    engine: Engine<InArena<Parts>>,
    standing: Standing,
}

static HOST: Movable<Host> = Movable::new();

/// The rest of the engine, for as long as there is a script that needs it.
static STORED: Movable<Stored> = Movable::new();
static WIRED: Movable<Wired> = Movable::new();
static TYPING: Movable<Typing> = Movable::new();

impl Host {
    fn of(&World { arena, keeper, .. }: &World) -> Option<RefMut<'static, Self>> {
        if HOST.open().is_none() {
            HOST.begin(|| Self {
                engine: Engine::new(InArena::new(arena, &MANIFEST, Parts(keeper)), &DEVICE),
                standing: Standing::default(),
            });
            HOST.may_go(true);
        }
        HOST.open()
    }

    /// The job is over, also one that was dropped.
    #[inline(never)]
    fn rests(&mut self) {
        self.engine.lend(Lent::default());
        let is_spare = self.standing.paused.is_none();
        HOST.may_go(is_spare);
        STORED.may_go(is_spare);
        WIRED.may_go(is_spare);
        TYPING.may_go(is_spare);
        if self.engine.is_empty() {
            STORED.end();
            WIRED.end();
            TYPING.end();
        }
    }
}

/// Does a work of the area. What is read of the card without running anything is done by the part that has those screens, and
/// stands on the stack of the engine, which has nothing to do meanwhile.
pub async fn work(doing: Doing<'_>, running: &Running<'_>, order: &Order<Work>, card: &dyn Card) -> Ending {
    let world = doing.world;
    let Some(mut host) = Host::of(world) else { return NO_ROOM };
    let Some(mut stack) = Kept::beside(world.arena, Stack::new) else { return NO_ROOM };
    match looks(&mut stack, &mut host.standing, doing, running.stop(), card).await {
        Ok(work) => {
            runs(&mut stack, &mut host, work, (world, running, order), card).await.unwrap_or_else(|ending| ending)
        }
        Err(ending) => ending,
    }
}

/// Gives the work back if the engine has something to do for it.
async fn looks<'o>(
    stack: &mut Stack<STACK>,
    standing: &mut Standing,
    doing: Doing<'o>,
    stop: &Stop,
    card: &dyn Card,
) -> Result<&'o oxiflipper_area_scripts::Work, Ending> {
    let work = doing.work::<Scripts>().ok_or(Ending::Failed(ProblemCode::Failed))?;
    if work.looks() {
        let looks = stack.run(|here| {
            let here = Stand::new(here, stop);
            here.end(doing.go::<Scripts>(ScriptsPorts { files: Files::new(card), standing, here }))
        });
        let ending = looks.await.unwrap_or(Ending::Stopped);
        if ending != Ending::Done || !work.runs() {
            return Err(ending);
        }
    }
    Ok(work)
}

/// What this script has only when it uses it. The error is that there is no room for it.
fn wanted<T>(is_wanted: bool, make: impl FnOnce() -> Option<T>) -> Result<Option<T>, Ending> {
    if is_wanted { make().map(Some).ok_or(NO_ROOM) } else { Ok(None) }
}

/// The same for what stays while the script is paused. Says whether there is room for it.
#[inline(never)]
fn lends(uses: Uses) -> bool {
    fn lent<T: Default>(place: &'static Movable<T>, is_wanted: bool) -> bool {
        !is_wanted || place.open().is_some() || place.begin(T::default)
    }
    lent(&STORED, uses.have_any(&Stored::USES))
        && lent(&WIRED, uses.have_any(&Wired::USES))
        && lent(&TYPING, uses.have_any(&Typing::USES))
}

/// The engine does this work. What only some scripts use is in the memory only for those, because the script gets what is
/// left.
async fn runs(
    stack: &mut Stack<STACK>,
    host: &mut Host,
    work: &oxiflipper_area_scripts::Work,
    (world, running, order): (&World, &Running<'_>, &Order<Work>),
    card: &dyn Card,
) -> Result<Ending, Ending> {
    let World { arena, shared, random, roles, keeper, .. } = *world;
    host.standing.begins(work);
    let (uses, stop) = (host.standing.uses, running.stop());
    let telling = order.work.telling::<Scripts>(running.tell());
    let (tell, changes) = (Tell::new(&telling), running.changes());
    let permit = order.permit.as_ref().map(|permit| permit as &dyn Allows);
    if !lends(uses) {
        return Err(NO_ROOM);
    }
    let has_pins = uses.have_any(&[Use::Pins, Use::Power]);
    let pins = wanted(has_pins, || Kept::beside(arena, || Pins::new("Script", None)))?;
    let mut serial = wanted(has_pins, || Kept::beside(arena, serial_ear::Ear::default))?;
    let mut wires = has_pins.then(TwoWires::default);
    let mut keyboard = world.keyboard;
    let beacons = OfGuest::new(roles);
    let mut disk = world.lender.borrow_mut();
    let has_radio = uses.have_any(&[Use::Radio, Use::Listening]);
    let mut cipher = if has_radio { Makers::open(shared).await } else { None };
    let mut codes = wanted(has_radio, || Kept::beside(arena, Codes::default))?;
    let sheet = wanted(uses.opens_image(), || Kept::beside(arena, Sheet::new))?;
    let slot = ImageSlot::new();
    let person = Person::new();
    let later = later::<Scripts>(&changes);
    let served = match &sheet {
        Some(sheet) => Some(disk_of(arena, &slot, sheet, keeper).ok_or(NO_ROOM)?),
        None => None,
    };
    let images = served.is_some().then_some(&slot as _);
    let mut lent_pins = pins.as_deref();
    let does = stack.run(|here| {
        host.engine.lend(Lent { stored: STORED.open(), wired: WIRED.open(), typing: TYPING.open() });
        let mut ports = Ports {
            files: Files::new(card),
            images,
            clock: &Ticking,
            paths: PATHS,
            battery: &battery::Kept,
            random,
            person: &person,
            name: handed(),
            language: handed(),
            // No command runs a script yet. The one that does brings its own.
            console: None,
            standing: &mut host.standing,
            here: Stand::new(here, stop),
            drivers: Drivers {
                permit,
                pins: lent_pins.as_mut().map(|pins| pins as _),
                serial: serial.as_deref_mut().map(|serial| serial as _),
                wires: wires.as_mut().map(|wires| wires as _),
                keyboard: Some(&mut keyboard),
                beacons: Some(&beacons),
                disk: Some(&mut *disk),
                // It is only there with the bench, which a script does not always want.
                radio: handed(),
                cipher: cipher.as_mut().map(|cipher| cipher as _),
                codes: codes.as_deref_mut().map(|codes| codes as _),
                limits: handed(),
            },
        };
        let ending = host.engine.work(work, &mut ports, &later, &tell);
        // Something else wants the memory, or the person comes back to what is paused.
        core::hint::black_box(host.engine.put_away(ports.files.at(ports.here)).is_ok());
        host.rests();
        ending
    });
    let keeps = async {
        match &pins {
            Some(pins) => pins.keep().await,
            None => pending().await,
        }
    };
    let serves = async {
        match served {
            Some(served) => served.await,
            None => pending().await,
        }
    };
    Ok(match select3(does, keeps, serves).await {
        Either3::First(ending) => ending,
        Either3::Second(()) | Either3::Third(()) => Ending::Stopped,
    })
}
