// SPDX-License-Identifier: GPL-3.0-only

//! What the works of each area get from the drivers. The code of most of them is on the card, so here are only its ports
//! and what goes on beside it. The areas whose works are in the flash are called at the end.

use core::{
    array,
    cell::Cell,
    future::pending,
    marker::PhantomData,
    mem::MaybeUninit,
    pin::Pin,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use oxiflipper_app::{Changes, Tell};
use oxiflipper_area_ibutton::Shelf as KeyShelf;
use oxiflipper_area_infrared::{Light, Out};
use oxiflipper_area_pins::Does;
use oxiflipper_firmware_modules::{
    BadusbPorts, ComputerPorts, Curve as Signer, Errand, FilesPorts, FindPorts, IbuttonPorts, InfraredPorts, LoginChip,
    LoginPorts, LookPorts, Marked, ModsPorts, NfcPorts, PinsPorts, RfidPorts, SubghzPorts, UpdatePorts, Works,
};
use oxiflipper_packages::Asker;
use oxiflipper_ports::{
    Card, Files, ImageSlot, Images, Keys, Permit as Allows, Sender, Sheet, Slot, Stop, codes::Cipher, mods::Mods,
    serve_image,
};
use oxiflipper_storage::sd;
use oxiflipper_ui::{
    Area, Beside, Block as _, Cases as _, Ending, Lasting, Needs, NewNames, Order, Permit, Work as _,
    oxi::{Effect, ProblemCode},
    sort,
};

use crate::{
    areas::{Held, Running},
    arena::Arena,
    at_cable::BridgeDriver,
    card::{Keeper, Socket},
    handed,
    header::owner::{Ask, Brings},
    loader,
    people::World,
    piece::{Piece, piece},
    placed::Placed,
    platform::{
        ending,
        sets::{self, Lacks, OnHeader, Which, WithHeader},
    },
    ports::{
        antenna::Antenna,
        backlight::Backlight,
        clock::Ticking,
        codes::Codes,
        curve::Curve,
        ear::InfraredEar,
        ears::Ears,
        emitter::{InfraredLight, Lamp, ModulePin},
        files::{OwnDesk, turn},
        given::Given,
        gps::Receiver,
        key_cable::{KeyCable, packets},
        makers::{BlockByBlock, MakersKey},
        modules::Plugged,
        near,
        nothing::Nothing,
        pins::Kept,
        power,
        radio::{
            SubGhz,
            half::Half,
            wire::{DataWire, Outlets},
        },
        radio_desk::Desk as RadioDesk,
        store::Store,
    },
    radios::{
        outside::{self, Select, Socket as ModuleSocket},
        spi::Wires,
        subghz,
    },
    rooms::refused,
    shared::Shared,
    signals::{Comparator, Dma, Lane, Rings},
    slips::{OnLine, Work},
};

/// How many places the rings have. The most that any of them needs is for a card that turns the phase of the field.
pub const EDGES: usize = 512;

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

/// One work whose code is on the card.
pub struct Doing<'o> {
    pub part: u8,
    pub errand: Errand<'o>,
    pub world: &'static World,
}

impl<'o> Doing<'o> {
    /// None when it is of another area.
    pub fn work<A: Works>(&self) -> Option<&'o A::Work> {
        Marked::look::<A, sort::Work>(self.errand.work)
    }

    /// Does it with these, which are the ports of its area.
    fn go<'j, A: Works>(self, ports: A::Ports<'j>) -> Going<'j>
    where
        'o: 'j,
    {
        Going(self.begin::<A>(ports))
    }

    /// None when there is no memory for what the work has while it goes on.
    fn begin<'j, A: Works>(self, ports: A::Ports<'j>) -> Option<loader::Doing<'j>>
    where
        'o: 'j,
    {
        let Self { part, errand, world } = self;
        world.shelves.begin::<A>(part, errand, ports)
    }
}

/// A work of a part, or none when that had no room for it.
pub struct Going<'j>(pub Option<loader::Doing<'j>>);

impl Future for Going<'_> {
    type Output = Ending;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Ending> {
        self.0.as_mut().map_or(Poll::Ready(NO_ROOM), |doing| Pin::new(doing).poll(cx))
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
pub(crate) use wires;

/// Does the work of this order with the ports of its area. What it has while it goes on is in the arena, or each task would
/// keep the room for the largest one. So there is one wait here for all of them, whatever they are.
pub async fn work(running: &Running<'_>, order: &Order<Work>, held: Option<&mut Held>, lent: &mut Lent) -> Ending {
    let Lent { world, card } = lent;
    let (world, card) = (*world, card.card());
    let changes = running.changes();
    let change = || Some(changes.take()?.work);
    let line = OnLine { work: &order.work, tell: running.tell(), change: &change };
    let doing = match order.work.seen() {
        None => lasting_work(running, order, world),
        Some(work) => in_flash(running, order, world, card).unwrap_or_else(|| {
            let (held, part) = held.zip(order.work.part()).ok_or(Ending::Failed(ProblemCode::Failed))?;
            let (permit, stop) = (order.permit.as_ref(), running.stop());
            let errand = Errand { work, held: held.open().first, permit, stop, line: &line };
            on_card(Doing { part: part.part, errand, world }, order, card)
        }),
    };
    match doing {
        Ok(doing) => doing.await,
        Err(ending) => ending,
    }
}

/// A work in its place, or how it ended before it began.
type Begun<'j> = Result<Placed<'j, Ending>, Ending>;

fn placed<'j, F: Future<Output = Ending> + 'j>(arena: &'static Arena, make: impl FnOnce() -> F) -> Begun<'j> {
    Placed::new(arena, make).ok_or(NO_ROOM)
}

/// What goes on beside the screen for as long as the person wants it.
fn lasting_work<'j>(running: &'j Running<'_>, order: &'j Order<Work>, world: &'static World) -> Begun<'j> {
    let Work::Lasts(lasting) = &order.work else { return Err(Ending::Failed(ProblemCode::Unsupported)) };
    let (arena, permit, stop) = (world.arena, order.permit.as_ref(), running.stop());
    match order.beside {
        Some(Beside::FiveVolts) => placed(arena, async move || {
            let telling = order.work.telling::<area::Pins>(running.tell());
            five_volts(stop, Tell::new(&telling), permit, world).await
        }),
        Some(Beside::Disk) => {
            let work = area::Files::work_of(lasting).ok_or(Ending::Failed(ProblemCode::Refused))?;
            placed(arena, async move || {
                let telling = order.work.telling::<area::Files>(running.tell());
                lend(&work, stop, Tell::new(&telling), permit, world).await
            })
        }
        Some(Beside::Beacon) => placed(arena, || beacon(lasting, permit, stop, world)),
        _ => Err(Ending::Failed(ProblemCode::Unsupported)),
    }
}

/// A work whose code is always there. There is none when that is on the card.
fn in_flash<'j>(
    running: &'j Running<'_>,
    order: &'j Order<Work>,
    world: &'static World,
    card: &'j dyn Card,
) -> Option<Begun<'j>> {
    let (permit, stop, changes) = (order.permit.as_ref(), running.stop(), running.changes());
    macro_rules! areas {
        ($($(#[$when:meta])* $Area:ident => |$work:ident, $tell:ident| $does:expr;)*) => {
            $($(#[$when])* if let Some($work) = order.work.look::<area::$Area>() {
                return Some(placed(world.arena, async move || {
                    let telling = order.work.telling::<area::$Area>(running.tell());
                    let $tell = Tell::new(&telling);
                    $does.await
                }));
            })*
        };
    }
    areas! {
        Home => |work, tell| home(work, &changes, stop, tell, world, card);
        Settings => |work, tell| settings(work, stop, tell, world, card);
        Connection => |work, tell| connection(work, permit, stop, tell, world);
        Parts => |work, tell| parts(work, permit, stop, tell, world, card);
        #[cfg(feature = "scripts")]
        Scripts => |work, tell| crate::scripts::work(work, permit, &changes, stop, tell, world, card);
    }
    None
}

/// Every work whose code is on the card, with the ports of its area.
fn on_card<'j>(doing: Doing<'j>, order: &Order<Work>, card: &'j dyn Card) -> Begun<'j> {
    let arena = doing.world.arena;
    macro_rules! areas {
        ($($Area:ident => $does:expr;)*) => {
            $(if doing.work::<area::$Area>().is_some() {
                return placed(arena, || $does);
            })*
        };
    }
    areas! {
        Infrared => infrared(doing, card);
        Subghz => subghz(doing, card);
        Nfc => nfc(doing, card);
        Rfid => rfid(doing, card);
        Ibutton => ibutton(doing, card, order.place.opening);
        Files => files(doing, card);
        Badusb => badusb(doing, card);
        Computer => computer(doing, card, order.by);
        Login => login(doing, card);
        Pins => pins(doing, card);
        Mods => mods(doing);
        Find => find(doing, card);
        Look => look(doing, card);
        Update => update(doing, card);
        Diagnostics => crate::diagnostics::work(doing, card);
    }
    Err(Ending::Failed(ProblemCode::Unsupported))
}

mod area {
    pub use oxiflipper_area_badusb::Badusb;
    pub use oxiflipper_area_computer::Computer;
    pub use oxiflipper_area_connection::Connection;
    pub use oxiflipper_area_diagnostics::Diagnostics;
    pub use oxiflipper_area_files::Files;
    pub use oxiflipper_area_find::Find;
    pub use oxiflipper_area_home::Home;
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

/// The latest value of a work whose code is in the flash, once.
pub fn later<A: Area>(changes: &Changes<'_, Order<Work>>) -> impl Fn() -> Option<A::Work> {
    move || changes.take()?.work.copy::<A>()
}

async fn infrared(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let (shared, stop) = (doing.world.shared, doing.errand.stop);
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
    let permit = doing.errand.permit.filter(|permit| permit.effect() == Effect::Sends);
    let out = permit.map(|permit| Out {
        sender: Sender::new(&mut emitter, permit, stop),
        light: &light,
        power: &mut power,
        permit,
    });
    let ports = InfraredPorts { files: Files::new(card), ear: Some(&mut ear), out, pins: &mut &kept, clock: &Ticking };
    match select(doing.go::<area::Infrared>(ports), kept.keep()).await {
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

async fn subghz(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let world = doing.world;
    let World { shared, arena, country, random, .. } = *world;
    let Some(mut cipher) = Makers::open(shared).await else { return NO_ROOM };
    let (mut codes, mut ears, mut gps) = (Codes::default(), Ears::default(), Receiver::new(shared));
    let Some(copies) = doing.work::<area::Subghz>().map(|work| work.copies()) else { return NO_ROOM };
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
        doing.go::<area::Subghz>(ports).await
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

async fn nfc(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let World { shared, arena, random, .. } = *doing.world;
    let Some(rings) = rings::<EDGES>(arena) else { return NO_ROOM };
    let Ok(mut bench) = doing.errand.stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
    let Some(mut antenna) = Antenna::new(near::Parts::new(&mut bench, rings, random), arena) else { return NO_ROOM };
    let files = Files::new(card);
    doing.go::<area::Nfc>(NfcPorts { files, antenna: &mut antenna, clock: &Ticking, ticks: &Ticking, random }).await
}

/// How a work ends that had a set of drivers.
pub fn over(done: sets::Done) -> Ending {
    done.unwrap_or_else(|lacks| match lacks {
        Lacks::Room => NO_ROOM,
        Lacks::Turn | Lacks::Pin => Ending::Stopped,
        Lacks::Code(why) => Ending::Failed(refused(why)),
    })
}

async fn rfid(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let random = sets.random;
    let mut doing = Some(doing);
    let done = sets
        .rfid(stop, &mut |sets::Rfid { coil, .. }| {
            doing.take()?.begin::<area::Rfid>(RfidPorts { files: Files::new(card), coil, clock: &Ticking, random })
        })
        .await;
    over(done)
}

async fn ibutton(doing: Doing<'_>, card: &dyn Card, opening: u32) -> Ending {
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let Some(mut shelf) = crate::kept::Kept::new(sets.arena, KeyShelf::new) else { return NO_ROOM };
    let mut doing = Some((doing, &mut *shelf));
    let done = sets
        .ibutton(stop, &mut |sets::Ibutton { contact: pins, .. }| {
            let (doing, shelf) = doing.take()?;
            let files = Files::new(card);
            doing.begin::<area::Ibutton>(IbuttonPorts { pins, files, clock: &Ticking, shelf, opening })
        })
        .await;
    over(done)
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

async fn files(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let arena = doing.world.arena;
    let mut window = arena.block(core::alloc::Layout::new::<[u8; oxiflipper_archive::WINDOW]>());
    let (sheet, slot) = (Sheet::new(), ImageSlot::new());
    let held = Marked::look::<area::Files, sort::Held>(Marked::peek(&doing.errand.held));
    let may_open = doing.work::<area::Files>().zip(held).is_some_and(|(work, held)| work.may_open_image(held));
    let disk = if may_open { disk_of(arena, &slot, &sheet, doing.world.keeper) } else { None };
    let images = disk.is_some().then_some(&slot as &dyn Images);
    let space = window.as_mut().and_then(|window| window.bytes().as_mut_array());
    let works = doing.go::<area::Files>(FilesPorts { card, images, clock: &Ticking, space });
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

async fn badusb(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let World { keyboard, random, .. } = *doing.world;
    let mut keyboard = keyboard;
    doing
        .go::<area::Badusb>(BadusbPorts { files: Files::new(card), keyboard: &mut keyboard, clock: &Ticking, random })
        .await
}

async fn computer(doing: Doing<'_>, card: &dyn Card, by: oxiflipper_ui::By) -> Ending {
    let World { keyboard, random, .. } = *doing.world;
    let layout = &handed();
    doing.go::<area::Computer>(ComputerPorts { computer: keyboard, clock: &Ticking, random, layout, card, by }).await
}

/// What signs a login. It is large, and nobody else needs it.
struct CurveCode;
piece!(CurveCode, "curve.piece", owns "firmware/src/curve/mod.rs" "firmware/src/ports/curve.rs");

pub struct Signs<'s, 'j> {
    curve: &'s mut dyn Signer,
    longer: PhantomData<&'s &'j ()>,
}

// SAFETY: it only reckons, in memory of its own.
unsafe impl Piece for CurveCode {
    type Job<'j> = (&'static Arena, &'j mut dyn for<'s> FnMut(Signs<'s, 'j>) -> Option<loader::Doing<'s>>);
    type Done = sets::Done;

    async fn perform((arena, does): Self::Job<'_>) -> sets::Done {
        let mut curve = Curve::new(arena).ok_or(Lacks::Room)?;
        Ok(does(Signs { curve: &mut curve, longer: PhantomData }).ok_or(Lacks::Room)?.await)
    }
}

async fn login(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let World { arena, random, users, asking, at_cable, keys, .. } = *doing.world;
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let Some(mut hid) = packets(arena) else { return NO_ROOM };
    let mut cable = KeyCable::new(users, at_cable.login_key.of, &at_cable.login_key.role);
    let mut lends = Some((doing, &mut cable, &mut *hid));
    let begins: <CurveCode as Piece>::Job<'_> = (arena, &mut |Signs { curve, .. }| {
        let (doing, cable, hid) = lends.take()?;
        let chip = LoginChip { keys: Keys::new(keys), random, clock: &Ticking, curve };
        doing.begin::<area::Login>(LoginPorts { cable, files: Files::new(card), chip, clock: &Ticking, hid, asking })
    });
    over(sets.run::<CurveCode>(stop, begins).await)
}

/// The ports of the pins for a work that brings the driver it needs by itself.
struct Idle<'k, 'b> {
    pins: &'k Kept<'b>,
    power: power::Given,
    nothing: [Nothing; 4],
}

impl Idle<'_, '_> {
    fn ports<'p>(&'p mut self, card: &'p dyn Card) -> PinsPorts<'p> {
        let [wires, ear, reader, bridge] = &mut self.nothing;
        PinsPorts {
            pins: &mut self.pins,
            power: &mut self.power,
            modules: &Plugged,
            slot: Slot::new(card),
            wires,
            bridge,
            ear,
            reader,
            files: Files::new(card),
            clock: &Ticking,
        }
    }
}

async fn pins(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let Some(work) = doing.work::<area::Pins>() else { return Ending::Failed(ProblemCode::Failed) };
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let shared = sets.shared;
    // The door takes the bench itself, and no other driver has a pin of it.
    let has = |needs| matches!(work.does, Does::Drive(_)) && work.needs().and(needs).is_none();
    let mut bench = if has(Needs::INFRARED) { Some(shared.bench.take().await) } else { None };
    let mut speaker = if has(Needs::SPEAKER) { Some(shared.speaker.take().await) } else { None };
    let bench = bench.as_mut().map(|bench| Brings::bench(bench));
    let speaker = speaker.as_mut().map(|speaker| Brings::speaker(speaker));
    let brings = match (bench, speaker) {
        (Some(bench), Some(speaker)) => Some(bench.and(speaker)),
        (one, None) | (None, one) => one,
    };
    let kept = Kept::new("Pins", brings);
    let power = power::Given::to_person(shared);
    let adapter = &doing.world.at_cable.adapter;
    let mut idle = Idle { pins: &kept, power, nothing: [Nothing; 4] };
    let which = match work.does {
        Does::FindChips | Does::ReadChip(_) | Does::WriteChip { .. } | Does::FindSfp => Some(Which::Wires),
        Does::Hear { .. } | Does::Talk(_) => Some(Which::Ear),
        Does::HearDoor { .. } => Some(Which::Reader),
        Does::Bridge { .. } => None,
        _ => {
            return match select(doing.go::<area::Pins>(idle.ports(card)), kept.keep()).await {
                Either::First(ending) => ending,
                Either::Second(()) => Ending::Stopped,
            };
        }
    };
    let mut lends = Some((doing, &mut idle));
    let begins: WithHeader<'_> = &mut |sets::Header { driver, .. }| {
        let (doing, idle) = lends.take()?;
        let mut ports = idle.ports(card);
        match driver {
            OnHeader::Wires(wires) => ports.wires = wires,
            OnHeader::Ear(ear) => ports.ear = ear,
            OnHeader::Reader(reader) => ports.reader = reader,
            OnHeader::Bridge(bridge) => ports.bridge = bridge,
        }
        doing.begin::<area::Pins>(ports)
    };
    over(match which {
        Some(which) => sets.header(which, stop, begins).await,
        None => sets.run::<BridgeDriver>(stop, (adapter.of, &adapter.role, begins)).await,
    })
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

async fn mods(doing: Doing<'_>) -> Ending {
    let shelf = doing.world.mods;
    doing.go::<area::Mods>(ModsPorts { shelf }).await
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

async fn find(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let finding = doing.world.finder;
    doing.go::<area::Find>(FindPorts { card, clock: &Ticking, finding, who: handed() }).await
}

async fn look(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let (backlight, fitting) = (Backlight::new(), doing.world.wardrobe.fitting());
    doing.go::<area::Look>(LookPorts { files: Files::new(card), backlight: &backlight, fitting }).await
}

async fn update(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let is_critical = matches!(doing.work::<area::Update>(), Some(oxiflipper_area_update::Work::Restore { .. }));
    let kind = if is_critical { oxiflipper_whole::Kind::Critical } else { oxiflipper_whole::Kind::Job };
    let Some(_working) = ending::begin(kind) else { return Ending::Stopped };
    let updates = doing.world.updates;
    let mut space = updates.space();
    let ports = UpdatePorts { device: updates.ports(card), space: space.as_deref_mut(), program: handed() };
    doing.go::<area::Update>(ports).await
}

/// How many things at once the first screen, the settings and the connections find.
const AT_ONCE: usize = 8;

async fn home(
    work: &oxiflipper_area_home::Work,
    changes: &Changes<'_, Order<Work>>,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_home::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    use oxiflipper_area_home::{Found, Work as Wants, run};
    let mut files = Files::new(card);
    if let Wants::Play(play) = work {
        let later = later::<area::Home>(changes);
        let takes = || if let Wants::Play(play) = later()? { Some(play) } else { None };
        return crate::dolphin::work(play, &takes, &mut files, world.random, stop, &tell).await;
    }
    let mut mods = Mods::new(world.mods);
    let has = |name: &str| catalog_has(name);
    let outbox = oxiflipper_app::Outbox::<Found, AT_ONCE>::new();
    let mut put = |found| outbox.put(found);
    let does = outbox.empty_into(&tell, run(&mut files, &mut mods, work, &has, &mut put));
    match stop.race(|| does).await {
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
    let does = oxiflipper_area_settings::run(work.clone(), handed(), tools, stop, &mut put);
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
