// SPDX-License-Identifier: GPL-3.0-only

//! The scripts: the engine of the area, over the arena and the parts on the card. The two halves that read and run a
//! script are parts too, so nothing of them is counted here.

use core::fmt::Write as _;

use embassy_futures::select::{Either3, select3};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_app::{Changes, Tell};
use oxiflipper_area_scripts::{
    Found, Scripts,
    engine::{Console, Drivers, Engine as Runs, Library, Machine, Ports},
};
use oxiflipper_card::Files as OnCard;
use oxiflipper_design::Text;
use oxiflipper_modules::{Bytes, FOLDER, Listed, Refusal};
use oxiflipper_ports::{Card, Files, ImageSlot, Permit as Allows, Sheet, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Code, Device, FileDoor, Language, Object, Part, ScriptDoor};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Ending, Order, Permit};

use crate::{
    arena::Arena,
    card::{Keeper, Socket},
    engine::{Engine, reader_for},
    handed,
    made::MANIFEST,
    people::World,
    ports::{
        battery, beacons::OfGuest, clock::Ticking, codes::Codes, person::Person, pins::Kept, serial_ear,
        wires as chips_of, wires::TwoWires,
    },
    slips::Work,
    works::{Makers, NO_ROOM, disk_of, lasting, later},
};

/// How much of what a script prints is kept.
const PRINTED: usize = 4 * 1024;

/// These have no place for what they ask, so the firmware will have to keep a random number and the zone ready for them.
static DEVICE: Device = Device { random: handed, now: handed, ahead: |_| handed() };

/// One script, and the engine in the arena.
struct InArena {
    arena: &'static Arena,
    parts: Parts,
    engine: Option<Engine<'static>>,
}

/// The files of the engine and of the library, on the card.
struct Parts(&'static Keeper);

struct OnePart {
    files: OnCard<'static, CriticalSectionRawMutex, Socket>,
    file: File,
    at: u64,
}

impl Bytes for OnePart {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(&mut self.file, self.at, into).await?;
        self.at += count as u64;
        Ok(count)
    }
}

fn listed(name: &str) -> Option<&'static Listed> {
    MANIFEST.modules.iter().find(|module| module.name.strip_suffix(".mod") == Some(name))
}

fn problem(refusal: Refusal<Error>) -> ProblemCode {
    match refusal {
        Refusal::NoRoom => ProblemCode::Full,
        Refusal::Unknown => ProblemCode::NotFound,
        Refusal::OtherBuild(_) | Refusal::Cut | Refusal::Changed => ProblemCode::Damaged,
        Refusal::Unread(_) => ProblemCode::NoCard,
    }
}

impl Parts {
    async fn open(&self, name: &str) -> Result<OnePart, ProblemCode> {
        let listed = listed(name).ok_or(ProblemCode::NotFound)?;
        let mut path = Text::<48>::default();
        _ = write!(path, "{FOLDER}/{}", listed.name);
        let mut files = self.0.files().await;
        let file = files.open(path.as_str()).await.map_err(|_| ProblemCode::NotFound)?;
        Ok(OnePart { files, file, at: 0 })
    }
}

impl Library for Parts {
    fn size(&self, part: Part) -> Option<usize> {
        listed(part.file()).map(Listed::room)
    }

    async fn read(&mut self, part: Part, into: &mut [u8]) -> Result<(), ProblemCode> {
        let listed = listed(part.file()).ok_or(ProblemCode::NotFound)?;
        let mut file = self.open(part.file()).await?;
        // It has no address in it, so it is all the same where it is.
        oxiflipper_modules::read(&MANIFEST, listed, &mut file, into, 0).await.map_err(problem)
    }
}

impl InArena {
    fn engine(&mut self, language: Language) -> Result<&mut Engine<'static>, ProblemCode> {
        self.engine = None;
        let engine = Engine::take(self.arena, &MANIFEST, language).ok_or(ProblemCode::Full)?;
        Ok(self.engine.insert(engine))
    }
}

impl Machine for InArena {
    type Library = Parts;

    async fn begin(&mut self, language: Language) -> Result<(), ProblemCode> {
        self.engine(language)?;
        let Self { engine: Some(engine), parts, .. } = self else { return Err(ProblemCode::Failed) };
        let mut file = parts.open(reader_for(language)).await?;
        let mut reader = engine.reader(language, &mut file).await.map_err(problem)?;
        reader.prepare().map_err(|_| ProblemCode::Failed)
    }

    async fn take(&mut self, language: Language, size: usize) -> Result<&mut [u8], ProblemCode> {
        let engine = self.engine(language)?;
        if !engine.shrink(size) {
            return Err(ProblemCode::Full);
        }
        Ok(engine.block())
    }

    async fn read<T>(
        &mut self,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: impl AsyncFnOnce(&mut dyn FileDoor) -> T,
    ) -> Result<T, ProblemCode> {
        let Self { engine: Some(engine), parts, .. } = self else { return Err(ProblemCode::Failed) };
        let mut file = parts.open(reader_for(language)).await?;
        let mut reader = engine.reader(language, &mut file).await.map_err(problem)?;
        // A script reads other files meanwhile.
        drop(file);
        let mut opened = reader.open(name, names).ok_or(ProblemCode::Failed)?;
        Ok(with(opened.door()).await)
    }

    async fn run<T>(
        &mut self,
        classes: &Classes,
        with: impl AsyncFnOnce(&mut dyn ScriptDoor, &mut Parts) -> T,
    ) -> Result<T, ProblemCode> {
        let Self { engine: Some(engine), parts, .. } = self else { return Err(ProblemCode::Failed) };
        let mut file = parts.open("script_runner").await?;
        let mut runner = engine.runner(&mut file).await.map_err(problem)?;
        drop(file);
        let mut opened = runner.resume(classes).ok_or(ProblemCode::Failed)?;
        Ok(with(opened.door(), parts).await)
    }

    async fn bring(&mut self, code: Code) -> Result<(), ProblemCode> {
        let Self { engine: Some(engine), parts, .. } = self else { return Err(ProblemCode::Failed) };
        let mut file = parts.open(code.module()).await?;
        engine.bring(code, &mut file).await.map_err(problem)
    }

    fn block(&mut self) -> &mut [u8] {
        self.engine.as_mut().map(Engine::block).unwrap_or_default()
    }

    fn free(&mut self) {
        self.engine = None;
    }
}

/// A job of the area. The engine stays between two of them, and nobody has a place for it yet.
#[allow(clippy::too_many_arguments, reason = "each of them is of the order or of the place")]
pub async fn work(
    work: &oxiflipper_area_scripts::Work,
    permit: Option<&Permit>,
    changes: &Changes<'_, Order<Work>>,
    stop: &Stop,
    tell: Tell<'_, Found>,
    world: &'static World,
    card: &dyn Card,
    image: &dyn Card,
) -> Ending {
    let World { arena, shared, random, roles, keeper, .. } = *world;
    let Some(printed) = lasting(arena, || [0; PRINTED]) else { return NO_ROOM };
    let machine = InArena { arena, parts: Parts(keeper), engine: None };
    let Some(engine) = lasting(arena, || Runs::new(machine, &DEVICE, printed)) else { return NO_ROOM };
    let Some(console) = lasting(arena, Console::default) else { return NO_ROOM };

    let permit = permit.map(|permit| permit as &dyn Allows);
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
    let mut ports = Ports {
        files: Files::new(card),
        images: &slot,
        clock: &Ticking,
        battery: &battery::Kept,
        random,
        person: &person,
        name: handed(),
        language: handed(),
        console,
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
    let later = later(changes, |work| work.look::<Scripts>().cloned());
    let served = async {
        match disk_of(arena, &slot, &sheet, image) {
            Some(disk) => disk.await,
            None => core::future::pending().await,
        }
    };
    let does = engine.work(work.clone(), &mut ports, later, stop, &tell);
    let ending = match select3(does, kept.keep(), served).await {
        Either3::First(ending) => ending,
        Either3::Second(()) | Either3::Third(()) => Ending::Stopped,
    };
    // Something else wants the memory, or the person comes back to what is paused.
    let mut files = Files::new(card);
    if engine.holds() {
        core::hint::black_box(engine.put_away(&mut files).await.is_ok());
    }
    ending
}
