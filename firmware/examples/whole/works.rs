// SPDX-License-Identifier: GPL-3.0-only

//! What the works of each area get from the drivers. The code of most of them is on the card, so here are only its ports
//! and what goes on beside it. The areas whose works are in the flash are called at the end.

use core::{array, cell::Cell, future::pending, mem::MaybeUninit, pin::pin};

use embassy_futures::select::{Either, select};
use oxiflipper_app::{Changes, Hears, Tell};
use oxiflipper_area_ibutton::Shelf as KeyShelf;
use oxiflipper_area_infrared::{Light, Out};
use oxiflipper_firmware_modules::{
    BadusbPorts, ComputerPorts, FilesPorts, FindPorts, IbuttonPorts, InfraredPorts, Job, LoginChip, LoginPorts,
    LookPorts, MinePorts, ModsPorts, NfcPorts, PinsPorts, RfidPorts, SubghzPorts, UpdatePorts, Works,
};
use oxiflipper_packages::Asker;
use oxiflipper_ports::{
    Card, Files, ImageSlot, Images, Keys, Permit as Allows, Sender, Sheet, Slot, Stop, codes::Cipher, mods::Mods,
    serve_image,
};
use oxiflipper_storage::sd;
use oxiflipper_ui::{
    Area as _, Beside, Ending, Lasting, NewNames, Order, Permit,
    oxi::{Effect, ProblemCode},
};

use crate::{
    areas::{Held, Running},
    arena::Arena,
    card::{Keeper, Socket},
    handed,
    header::owner::{Ask, Brings},
    people::World,
    placed::Placed,
    platform::ending,
    ports::{
        antenna::Antenna,
        backlight::Backlight,
        bridge::Wired,
        clock::Ticking,
        codes::Codes,
        coil::{self, RfidCoil},
        contact::IButton,
        curve::Curve,
        ear::InfraredEar,
        ears::Ears,
        emitter::{InfraredLight, Lamp, ModulePin},
        files::{OwnDesk, turn},
        given::Given,
        gps::Receiver,
        key_cable::{KeyCable, packets},
        key_pins::KeyPins,
        makers::{BlockByBlock, MakersKey},
        modules::Plugged,
        near,
        pins::Kept,
        power,
        radio::{
            SubGhz,
            half::Half,
            wire::{DataWire, Outlets},
        },
        radio_desk::Desk as RadioDesk,
        reader::DoorPort,
        serial_ear,
        store::Store,
        wires as chips_of,
        wires::TwoWires,
    },
    radios::{
        outside::{self, Select, Socket as ModuleSocket},
        spi::Wires,
        subghz,
    },
    shared::Shared,
    signals::{self, Comparator, Dma, Lane, Rings, ibutton::Wire},
    slips::Work,
};

/// How many places the rings have. The most that any of them needs is for a card that turns the phase of the field.
pub const EDGES: usize = 512;
const EDGES_OF_RFID: usize = 1024;

pub const NO_ROOM: Ending = Ending::Failed(ProblemCode::Busy);

/// What the task of one place has for its jobs.
pub struct Lent {
    pub world: &'static World,
    pub card: OwnDesk,
}

impl Lent {
    pub fn new(given: Given, store: &'static Store) -> Self {
        let (world, card) = World::new(given, store);
        Self { world, card }
    }

    /// For another place. Which desk each of them has is for `src/start.rs` to say.
    pub fn again(&self) -> Self {
        Self { world: self.world, card: handed() }
    }
}

/// One work of an area, and what is of the order.
pub struct Doing<'o, A: Works> {
    pub part: u8,
    pub work: &'o A::Work,
    pub held: &'o mut A::Held,
    pub permit: Option<&'o Permit>,
    pub stop: &'o Stop,
    pub change: &'o dyn Fn() -> Option<A::Work>,
    pub hears: &'o dyn Hears<A::Found>,
    pub world: &'static World,
}

impl<A: Works> Doing<'_, A> {
    async fn go<'j>(&'j mut self, ports: A::Ports<'j>) -> Ending {
        let Self { part, work, permit, stop, change, hears, world, .. } = *self;
        let job = Job { work, ports, held: self.held, permit, stop, change, tell: Tell::new(hears) };
        match world.shelves.begin::<A>(part, job) {
            Some(doing) => doing.await,
            None => NO_ROOM,
        }
    }
}

/// Memory for as long as the device is on, as whoever starts the jobs will have it.
pub fn lasting<T>(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<&'static mut T> {
    let place = arena.block(core::alloc::Layout::new::<T>())?.keep().cast::<MaybeUninit<T>>();
    // SAFETY: the block is as large as this and lies as it has to, and it never goes back.
    Some(unsafe { &mut *place.as_ptr() }.write(make()))
}

pub fn rings<const PLACES: usize>(arena: &'static Arena) -> Option<Rings<'static>> {
    lasting(arena, || array::from_fn::<_, 2, _>(|_| [const { core::sync::atomic::AtomicU32::new(0) }; PLACES]))
        .map(Rings::new)
}

macro_rules! dma {
    ($bench:expr, $rings:expr) => {
        Dma {
            first: $bench.dma2_channel_1.reborrow(),
            second: $bench.dma2_channel_2.reborrow(),
            rings: $rings.reborrow(),
        }
    };
}

macro_rules! wires {
    ($bench:expr) => {
        Wires {
            spi: $bench.spi.reborrow(),
            clock: $bench.spi_clock.reborrow(),
            input: $bench.spi_in.reborrow(),
            output: $bench.spi_out.reborrow(),
        }
    };
}
pub(crate) use {dma, wires};

/// Does the work of this order with the ports of its area. What it has while it goes on is in the arena, or each task would
/// keep the room for the largest one.
pub async fn work(running: &Running<'_>, order: &Order<Work>, held: Option<&mut Held>, lent: &mut Lent) -> Ending {
    let Lent { world, card } = lent;
    let (world, card) = (*world, card.card());
    let arena = world.arena;
    let (permit, stop) = (order.permit.as_ref(), running.stop());
    let changes = running.changes();

    if let Work::Lasts(lasting) = &order.work {
        return match order.beside {
            Some(Beside::FiveVolts) => {
                let telling = order.work.telling::<area::Pins>(running.tell());
                placed(arena, || five_volts(stop, Tell::new(&telling), permit, world)).await
            }
            Some(Beside::Disk) => {
                let telling = order.work.telling::<area::Files>(running.tell());
                let Some(work) = area::Files::work_of(lasting) else { return Ending::Failed(ProblemCode::Refused) };
                placed(arena, || lend(&work, stop, Tell::new(&telling), permit, world)).await
            }
            Some(Beside::Beacon) => beacon(lasting, permit, stop, world).await,
            _ => Ending::Failed(ProblemCode::Unsupported),
        };
    }
    macro_rules! on_card {
        ($area:ident, |$doing:ident| $does:expr) => {
            if let Some(work) = order.work.look::<area::$area>() {
                let held = held.and_then(|held| held.held::<area::$area>());
                let Some((held, part)) = held.zip(order.work.part()) else {
                    return Ending::Failed(ProblemCode::Failed);
                };
                let change = later(&changes, |work| work.look::<area::$area>().cloned());
                let telling = order.work.telling::<area::$area>(running.tell());
                let (hears, part) = (&telling, part.part);
                let $doing = Doing::<area::$area> { part, work, held, permit, stop, change: &change, hears, world };
                return placed(arena, || $does).await;
            }
        };
    }
    macro_rules! here {
        ($area:ident, |$work:ident, $tell:ident| $does:expr) => {
            if let Some($work) = order.work.look::<area::$area>() {
                let telling = order.work.telling::<area::$area>(running.tell());
                let $tell = Tell::new(&telling);
                return placed(arena, || $does).await;
            }
        };
    }
    on_card!(Infrared, |doing| infrared(doing, card));
    on_card!(Subghz, |doing| subghz(doing, card));
    on_card!(Nfc, |doing| nfc(doing, card));
    on_card!(Rfid, |doing| rfid(doing, card));
    on_card!(Ibutton, |doing| ibutton(doing, card, order.place.opening));
    on_card!(Files, |doing| files(doing, card));
    on_card!(Badusb, |doing| badusb(doing, card));
    on_card!(Computer, |doing| computer(doing, card, order.by));
    on_card!(Login, |doing| login(doing, card));
    on_card!(Pins, |doing| pins(doing, card));
    on_card!(Mine, |doing| mine(doing, card));
    on_card!(Mods, |doing| mods(doing));
    on_card!(Find, |doing| find(doing, card));
    on_card!(Look, |doing| look(doing, card));
    on_card!(Update, |doing| update(doing, card));
    on_card!(Diagnostics, |doing| crate::diagnostics::work(doing, card));
    if let Some(work) = order.work.look::<area::Home>() {
        let telling = order.work.telling::<area::Home>(running.tell());
        return placed(arena, || home(work, &changes, stop, &telling, world, card)).await;
    }
    here!(Settings, |work, tell| settings(work, stop, tell, world, card));
    here!(Connection, |work, tell| connection(work, permit, stop, tell, world));
    here!(Parts, |work, tell| parts(work, permit, stop, tell, world, card));
    #[cfg(feature = "scripts")]
    here!(Scripts, |work, tell| crate::scripts::work(work, permit, &changes, stop, tell, world, card));
    Ending::Failed(ProblemCode::Unsupported)
}

mod area {
    pub use oxiflipper_area_badusb::Badusb;
    pub use oxiflipper_area_computer::Computer;
    pub use oxiflipper_area_connection::Connection;
    pub use oxiflipper_area_diagnostics::Diagnostics;
    pub use oxiflipper_area_files::Files;
    pub use oxiflipper_area_find::Find;
    pub use oxiflipper_area_home::{Home, Mine};
    pub use oxiflipper_area_ibutton::Ibutton;
    pub use oxiflipper_area_infrared::Infrared;
    pub use oxiflipper_area_login::Login;
    pub use oxiflipper_area_look::Look;
    pub use oxiflipper_area_mods::Mods;
    pub use oxiflipper_area_nfc::Nfc;
    pub use oxiflipper_area_parts::Parts;
    pub use oxiflipper_area_pins::Pins;
    pub use oxiflipper_area_rfid::Rfid;
    #[cfg(feature = "scripts")]
    pub use oxiflipper_area_scripts::Scripts;
    pub use oxiflipper_area_settings::Settings;
    pub use oxiflipper_area_subghz::Subghz;
    pub use oxiflipper_area_update::Update;
}

async fn placed<F: Future<Output = Ending>>(arena: &Arena, make: impl FnOnce() -> F) -> Ending {
    match Placed::new(arena, make) {
        Some(work) => work.await,
        None => NO_ROOM,
    }
}

pub fn later<W>(changes: &Changes<'_, Order<Work>>, of: impl Fn(&Work) -> Option<W>) -> impl Fn() -> Option<W> {
    move || of(&changes.take()?.work)
}

async fn infrared(mut doing: Doing<'_, area::Infrared>, card: &dyn Card) -> Ending {
    let (shared, stop) = (doing.world.shared, doing.stop);
    let Some(mut rings) = rings::<EDGES>(doing.world.arena) else { return NO_ROOM };
    let Ok(mut bench) = stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
    let bench = &mut *bench;
    let light = Cell::new(Light::Inside);
    let lamp = || match light.get() {
        Light::Inside => Lamp::Inside,
        Light::Module => Lamp::Module,
    };
    let kept = Kept::new("Infrared", None);
    let mut power = power::Given::to_person(shared);
    let lane = Lane::new(dma!(bench, rings));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let pin = ModulePin::Kept(&kept);
    let mut emitter = InfraredLight::new(bench.timer_1.reborrow(), &mut bench.infrared_out, pin, &lane, &lamp);
    let permit = doing.permit.filter(|permit| permit.effect() == Effect::Sends);
    let out = permit.map(|permit| Out {
        sender: Sender::new(&mut emitter, permit, stop),
        light: &light,
        power: &mut power,
        permit,
    });
    let ports = InfraredPorts { files: Files::new(card), ear: Some(&mut ear), out, pins: &mut &kept, clock: &Ticking };
    match select(doing.go(ports), kept.keep()).await {
        Either::First(ending) => ending,
        Either::Second(()) => Ending::Stopped,
    }
}

/// The keys of the makers, for the lists of the card and for those that somebody makes here.
pub struct Makers {
    opens: BlockByBlock,
    /// Nobody gives one for this way yet. It is the same chip and the same code.
    seals: BlockByBlock,
}

impl Makers {
    pub async fn open(shared: &'static Shared) -> Option<Self> {
        let opens = oxiflipper_app_air::Vault::open(&MakersKey(shared)).await?;
        Some(Self { opens, seals: handed() })
    }
}

impl Cipher for Makers {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        oxiflipper_app_air::Opens::decrypt(&mut self.opens, block)
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        oxiflipper_app_air::Opens::decrypt(&mut self.seals, block)
    }
}

async fn subghz(mut doing: Doing<'_, area::Subghz>, card: &dyn Card) -> Ending {
    let world = doing.world;
    let World { shared, arena, country, random, .. } = *world;
    let Some(mut cipher) = Makers::open(shared).await else { return NO_ROOM };
    let (mut codes, mut ears, mut gps) = (Codes::default(), Ears::default(), Receiver::new(shared));
    let copies = doing.work.copies();
    let work = async |radio: &mut dyn oxiflipper_ports::Radio| {
        let ports = SubghzPorts {
            files: Files::new(card),
            clock: &Ticking,
            radio,
            gps: &mut gps,
            cipher: &mut cipher,
            codes: &mut codes,
            ears: &mut ears,
            random,
            names: NewNames::START,
        };
        doing.go(ports).await
    };
    // Whether a module is on top is in the options of the area, which an order does not say yet.
    if handed::<bool>() {
        return with_module(world, work).await;
    }
    let edges = lasting(arena, || array::from_fn(|_| [const { core::sync::atomic::AtomicU32::new(0) }; 512]));
    let samples = lasting(arena, || [const { core::sync::atomic::AtomicU16::new(0) }; 512]);
    let Some((edges, samples)) = edges.zip(samples) else { return NO_ROOM };
    RadioDesk::new(edges, samples).lend(&shared.bench, &shared.speaker, country.law(), copies, work).await
}

/// Both radios at once, for whoever has a module on the header.
async fn with_module(world: &World, work: impl AsyncFnOnce(&mut dyn oxiflipper_ports::Radio) -> Ending) -> Ending {
    let World { shared, arena, country, .. } = *world;
    let (select, law) = (handed::<Select>(), country.law());
    let Some(mut rings) = rings::<EDGES>(arena) else { return NO_ROOM };
    let mut bench = shared.bench.take().await;
    let bench = &mut *bench;
    let Ok(wish) = Ask::new("Sub-GHz", select.pins()).lend() else { return NO_ROOM };
    let Ok(loan) = wish.await else { return NO_ROOM };
    let mut supply = shared.supply.take().await;
    let Ok(mut pins) = ModuleSocket::of(&loan, select) else { return NO_ROOM };
    let (bus, other_bus) = wires!(bench).for_both(pins.bus.wires());
    let (module, answer) = outside::open(other_bus, &mut pins.select, pins.data.pin(), &mut supply).await;
    if answer.is_err() {
        return Ending::Failed(ProblemCode::NotFound);
    }
    let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
    let lane = Lane::new(dma!(bench, rings));
    let outlets = Outlets::default();
    let (timer, data) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
    let (wire, other_wire) = DataWire::both(timer, data, (pins.data.pin(), &comparator), &lane, &outlets);
    let chip = subghz::inside(bus, &mut bench.subghz_select, &mut bench.subghz_antenna);
    let mut inside = Half::new("inside", chip, wire, law);
    let mut outside = Half::new("outside", module, other_wire, law);
    work(&mut SubGhz::new(&mut inside, Some(&mut outside), law)).await
}

async fn nfc(mut doing: Doing<'_, area::Nfc>, card: &dyn Card) -> Ending {
    let World { shared, arena, random, .. } = *doing.world;
    let Some(rings) = rings::<EDGES>(arena) else { return NO_ROOM };
    let Ok(mut bench) = doing.stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
    let Some(mut antenna) = Antenna::new(near::Parts::new(&mut bench, rings, random), arena) else { return NO_ROOM };
    let files = Files::new(card);
    doing.go(NfcPorts { files, antenna: &mut antenna, clock: &Ticking, ticks: &Ticking, random }).await
}

async fn rfid(mut doing: Doing<'_, area::Rfid>, card: &dyn Card) -> Ending {
    let World { shared, arena, random, .. } = *doing.world;
    let Some(mut rings) = rings::<EDGES_OF_RFID>(arena) else { return NO_ROOM };
    let Ok(mut bench) = doing.stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
    let bench = &mut *bench;
    let lane = Lane::new(dma!(bench, rings));
    let parts = coil::Parts {
        timer_1: bench.timer_1.reborrow(),
        timer_2: bench.timer_2.reborrow(),
        out: &mut bench.rfid_out,
        pull: bench.nfc_or_rfid.reborrow(),
        contact: bench.ibutton.reborrow(),
        clock: bench.rfid_carrier.reborrow(),
        comparator: bench.rfid_comparator.reborrow(),
        input: bench.rfid_in.reborrow(),
    };
    let mut coil = RfidCoil::new(parts, &lane);
    doing.go(RfidPorts { files: Files::new(card), coil: &mut coil, clock: &Ticking, random }).await
}

async fn ibutton(mut doing: Doing<'_, area::Ibutton>, card: &dyn Card, opening: u32) -> Ending {
    let World { shared, arena, .. } = *doing.world;
    let Some(mut rings) = rings::<EDGES>(arena) else { return NO_ROOM };
    let Some(mut shelf) = crate::kept::Kept::new(arena, KeyShelf::new) else { return NO_ROOM };
    let Ok(mut bench) = doing.stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
    let bench = &mut *bench;
    let wire = Wire {
        contact: bench.ibutton.reborrow(),
        line: bench.line_14.reborrow(),
        edge: &mut bench.line_14_interrupt,
        timer: bench.timer_1.reborrow(),
        alarm: &mut bench.timer_1_round,
        pull: bench.nfc_or_rfid.reborrow(),
    };
    let ear = signals::Ear {
        timer: bench.timer_2.reborrow(),
        dma: dma!(bench, rings),
        comparator: bench.rfid_comparator.reborrow(),
        pin: bench.rfid_in.reborrow(),
    };
    let Some(mut pins) = KeyPins::new(IButton::new(wire, ear), arena) else { return NO_ROOM };
    let files = Files::new(card);
    doing.go(IbuttonPorts { pins: &mut pins, files, clock: &Ticking, shelf: &mut shelf, opening }).await
}

/// Answers for the disk image that a job has open.
pub fn disk_of<'a>(
    arena: &'a Arena,
    slot: &'a ImageSlot<'a>,
    sheet: &'a Sheet,
    keeper: &'static Keeper,
) -> Option<Placed<'a>> {
    Placed::new(arena, || async move {
        serve_image::<sd::Card<Socket>, _, _>(slot, async || turn(keeper).await, sheet, &Ticking).await
    })
}

async fn files(mut doing: Doing<'_, area::Files>, card: &dyn Card) -> Ending {
    let arena = doing.world.arena;
    let mut window = arena.block(core::alloc::Layout::new::<[u8; oxiflipper_archive::WINDOW]>());
    let (sheet, slot) = (Sheet::new(), ImageSlot::new());
    let disk =
        if doing.work.may_open_image(doing.held) { disk_of(arena, &slot, &sheet, doing.world.keeper) } else { None };
    let images = disk.is_some().then_some(&slot as &dyn Images);
    let space = window.as_mut().and_then(|window| window.bytes().as_mut_array());
    let works = doing.go(FilesPorts { card, images, clock: &Ticking, space });
    let Some(disk) = disk else { return works.await };
    match select(works, disk).await {
        Either::First(ending) => ending,
        Either::Second(()) => Ending::Stopped,
    }
}

async fn lend(
    work: &oxiflipper_area_files::Work,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_files::Found>,
    permit: Option<&Permit>,
    world: &World,
) -> Ending {
    oxiflipper_area_files::Lends { clock: &Ticking, stop, tell: &tell, disk: world.lender }.run(work, permit).await
}

async fn badusb(mut doing: Doing<'_, area::Badusb>, card: &dyn Card) -> Ending {
    let World { keyboard, random, .. } = *doing.world;
    let mut keyboard = keyboard;
    doing.go(BadusbPorts { files: Files::new(card), keyboard: &mut keyboard, clock: &Ticking, random }).await
}

async fn computer(mut doing: Doing<'_, area::Computer>, card: &dyn Card, by: oxiflipper_ui::By) -> Ending {
    let World { keyboard, random, .. } = *doing.world;
    let layout = &handed();
    doing.go(ComputerPorts { computer: keyboard, clock: &Ticking, random, layout, card, by }).await
}

async fn login(mut doing: Doing<'_, area::Login>, card: &dyn Card) -> Ending {
    let World { arena, random, users, .. } = *doing.world;
    let (Some(mut hid), Some(mut curve)) = (packets(arena), Curve::new(arena)) else { return NO_ROOM };
    let chip = LoginChip { keys: Keys::new(doing.world.keys), random, clock: &Ticking, curve: &mut curve };
    let mut cable = KeyCable::new(users, doing.world.login_key);
    let asking = doing.world.asking;
    let files = Files::new(card);
    doing.go(LoginPorts { cable: &mut cable, files, chip, clock: &Ticking, hid: &mut hid, asking }).await
}

async fn pins(mut doing: Doing<'_, area::Pins>, card: &dyn Card) -> Ending {
    let shared = doing.world.shared;
    let mut bench = shared.bench.take().await;
    let mut speaker = shared.speaker.take().await;
    // The first part has the pins and the second one what is on them, so each work has only one of the two.
    let (first, second) = if doing.part == 0 {
        (Some(Brings::bench(&mut bench).and(Brings::speaker(&mut speaker))), None)
    } else {
        (None, Some(Brings::bench(&mut bench)))
    };
    let kept = Kept::new("Pins", first);
    let mut power = power::Given::to_person(shared);
    let chips = chips_of::Desk::new();
    let work_of_chips = pin!(None);
    let mut bridge = Wired::new(doing.world.adapter);
    let ports = PinsPorts {
        pins: &mut &kept,
        power: &mut power,
        modules: &Plugged,
        slot: Slot::new(card),
        wires: &mut TwoWires::new(&chips, work_of_chips, chips_of::work),
        bridge: &mut bridge,
        ear: &mut serial_ear::Ear::default(),
        reader: &mut DoorPort::new(second),
        files: Files::new(handed()),
        clock: &Ticking,
    };
    match select(doing.go(ports), kept.keep()).await {
        Either::First(ending) => ending,
        Either::Second(()) => Ending::Stopped,
    }
}

async fn five_volts(
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_pins::Found>,
    permit: Option<&Permit>,
    world: &World,
) -> Ending {
    let permit = permit.map(|permit| permit as &dyn Allows);
    let mut power = power::Given::to_person(world.shared);
    oxiflipper_area_pins::keep_five_volts(&mut power, permit, stop, &Ticking, &tell).await.into()
}

async fn mods(mut doing: Doing<'_, area::Mods>) -> Ending {
    let shelf = doing.world.mods;
    doing.go(ModsPorts { shelf }).await
}

/// The device sends by itself, and whoever has the shell ends it.
async fn beacon(lasting: &Lasting, permit: Option<&Permit>, stop: &Stop, world: &World) -> Ending {
    let (Lasting::Beacon { every, strength }, Some(permit)) = (lasting, permit) else {
        return Ending::Failed(ProblemCode::Refused);
    };
    match oxiflipper_area_find::begin(world.finder, *every, *strength, permit, handed()) {
        Err(code) => Ending::Failed(code),
        Ok(()) => stop.race(pending::<Ending>).await.unwrap_or(Ending::Stopped),
    }
}

async fn find(mut doing: Doing<'_, area::Find>, card: &dyn Card) -> Ending {
    let finding = doing.world.finder;
    doing.go(FindPorts { card, clock: &Ticking, finding, who: handed() }).await
}

async fn look(mut doing: Doing<'_, area::Look>, card: &dyn Card) -> Ending {
    let (backlight, fitting) = (Backlight::new(), doing.world.wardrobe.fitting());
    doing.go(LookPorts { files: Files::new(card), backlight: &backlight, fitting }).await
}

async fn update(mut doing: Doing<'_, area::Update>, card: &dyn Card) -> Ending {
    let is_critical = matches!(doing.work, oxiflipper_area_update::Work::Restore { .. });
    let kind = if is_critical { oxiflipper_whole::Kind::Critical } else { oxiflipper_whole::Kind::Job };
    let Some(_working) = ending::begin(kind) else { return Ending::Stopped };
    let updates = doing.world.updates;
    let mut space = updates.space();
    let ports = UpdatePorts { device: updates.ports(card), space: space.as_deref_mut(), program: handed() };
    doing.go(ports).await
}

/// How many things at once the first screen, the settings and the connections find.
const AT_ONCE: usize = 8;

async fn mine(mut doing: Doing<'_, area::Mine>, card: &dyn Card) -> Ending {
    let shelf = doing.world.mods;
    doing.go(MinePorts { files: Files::new(card), shelf, has: &catalog_has }).await
}

async fn home(
    work: &oxiflipper_area_home::Work,
    changes: &Changes<'_, Order<Work>>,
    stop: &Stop,
    hears: &dyn Hears<oxiflipper_area_home::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    use oxiflipper_area_home::{Found, Work as Wants, run};
    if let Wants::Play(first) = work {
        let takes = later(changes, |work| match work.look::<area::Home>()? {
            Wants::Play(play) => Some(play.clone()),
            _ => None,
        });
        let job = crate::dolphin::Job { first, takes: &takes, card, random: world.random, stop, hears };
        return crate::dolphin::work(job, world.arena, world.keeper).await;
    }
    let (mut files, tell) = (Files::new(card), Tell::new(hears));
    let mut mods = Mods::new(world.mods);
    let has = |name: &str| catalog_has(name);
    let outbox = oxiflipper_app::Outbox::<Found, AT_ONCE>::new();
    let mut put = |found| outbox.put(found);
    let does = pin!(run(&mut files, &mut mods, work, &has, &mut put));
    match stop.race(|| outbox.empty_into(&tell, does)).await {
        Ok(done) => done.into(),
        Err(_) => Ending::Stopped,
    }
}

/// Whether there is an area with this name.
fn catalog_has(name: &str) -> bool {
    oxiflipper_shortcuts::find(name).is_some()
}

async fn settings(
    work: &oxiflipper_area_settings::Work,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_settings::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    let outbox = oxiflipper_app::Outbox::<_, AT_ONCE>::new();
    let mut put = |told| match told {
        oxiflipper_ui::Told::Found(found) => outbox.put(found),
        oxiflipper_ui::Told::Progress { done, total } => tell.progress(done, total),
        oxiflipper_ui::Told::Over(_) => {}
    };
    // It wants the permit itself, and an order only lends it.
    let tools: (&dyn oxiflipper_ports::Clock, &dyn oxiflipper_ports::machine::Machine, _) =
        (&Ticking, world.machine, &mut Files::new(card));
    let does = pin!(oxiflipper_area_settings::run(work.clone(), handed(), tools, stop, &mut put));
    outbox.empty_into(&tell, does).await
}

async fn connection(
    work: &oxiflipper_area_connection::Work,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_connection::Found>,
    world: &World,
) -> Ending {
    let permit = permit.map(|permit| permit as &dyn Allows);
    let found = async |found| tell.fact(found).await;
    let does = oxiflipper_area_connection::work(work, permit, world.links, &Ticking, found);
    stop.race(|| does).await.unwrap_or(Ending::Stopped)
}

async fn parts(
    work: &oxiflipper_area_parts::Work,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_parts::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    let asker = Asker { permit: permit.map(|permit| permit as &dyn Allows), program: handed() };
    // Nobody says yet how each part on the card is.
    let parts = handed::<&'static dyn oxiflipper_ports::parts::Parts>();
    oxiflipper_area_parts::work(work, world.updates.ports(card), parts, asker, stop, &tell).await
}
