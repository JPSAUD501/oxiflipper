// SPDX-License-Identifier: GPL-3.0-only

//! What the works of each area get from the drivers. The code of most of them is on the card, so here are only its ports
//! and what goes on beside it. The areas whose works are in the flash are called at the end.

use core::{
    array,
    future::pending,
    marker::PhantomData,
    mem::MaybeUninit,
    pin::{Pin, pin},
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use oxiflipper_app::{Changes, Tell};
use oxiflipper_area_ibutton::Shelf as KeyShelf;
use oxiflipper_area_infrared::Out;
use oxiflipper_area_parts as mend;
use oxiflipper_area_pins::Does;
use oxiflipper_firmware_modules::{
    BadusbPorts, ComputerPorts, ConnectionPorts, Curve as Signer, Errand, FilesPorts, FindPorts, IbuttonPorts,
    InfraredPorts, LoginChip, LoginPorts, LookPorts, Marked, MinePorts, ModsPorts, NfcPorts, PartsPorts, PinsPorts,
    RfidPorts, SettingsPorts, SubghzPorts, UpdatePorts, Works,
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
    errand::Worker,
    handed,
    header::owner::{Ask, Brings},
    loader::{self, why_not},
    people::World,
    piece::{Piece, piece},
    placed::Placed,
    platform::{
        ending,
        sets::{self, Lacks, OnHeader, Which, WithHeader},
    },
    ports::{
        backlight::Backlight,
        clock::Ticking,
        codes::Codes,
        curve::Curve,
        ears::Ears,
        files::{OwnDesk, turn},
        given::Given,
        gps::Receiver,
        key_cable::{KeyCable, packets},
        makers::{BlockByBlock, MakersKey},
        modules::Plugged,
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

    /// Begins it with these, which are the ports of its area. None when there is no memory for what it has while it goes on.
    fn begin<'j, A: Works>(self, ports: A::Ports<'j>) -> Option<loader::Doing<'j>>
    where
        'o: 'j,
    {
        let Self { part, errand, world } = self;
        world.shelves.begin::<A>(part, errand, ports)
    }

    fn go<'j, A: Works>(self, ports: A::Ports<'j>) -> Going<'j>
    where
        'o: 'j,
    {
        Going(self.begin::<A>(ports))
    }

    /// For ports that are all there already, so nothing has to wait beside the part.
    fn put<'j, A: Works>(self, ports: A::Ports<'j>) -> Put<'j>
    where
        'o: 'j,
    {
        self.begin::<A>(ports).map(Goes::There).ok_or(NO_ROOM)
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
        Ok(Goes::Here(work)) => work.await,
        Ok(Goes::There(work)) => work.await,
        Err(ending) => ending,
    }
}

/// A work in its place.
enum Goes<'j> {
    /// With what has to be there beside it.
    Here(Placed<'j, Ending>),
    /// A part does all of it with ports that are there anyway.
    There(loader::Doing<'j>),
}

/// Or how it ended before it began.
type Put<'j> = Result<Goes<'j>, Ending>;

fn placed<'j, F: Future<Output = Ending> + 'j>(arena: &'static Arena, make: impl FnOnce() -> F) -> Put<'j> {
    Placed::new(arena, make).map(Goes::Here).ok_or(NO_ROOM)
}

/// What goes on beside the screen for as long as the person wants it.
fn lasting_work<'j>(running: &'j Running<'_>, order: &'j Order<Work>, world: &'static World) -> Put<'j> {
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
) -> Option<Put<'j>> {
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
    // The settings that are there without a card do no more than this.
    if let Some(oxiflipper_area_settings::Work::Restart(start)) = order.work.look::<area::Settings>() {
        return Some(placed(world.arena, async move || {
            let telling = order.work.telling::<area::Settings>(running.tell());
            restart(*start, stop, Tell::new(&telling), world).await
        }));
    }
    // What brings a part back is there without the part that says so.
    if let Some(work @ (mend::Work::Seek { .. } | mend::Work::PutBack { .. })) = order.work.look::<area::Parts>() {
        return Some(placed(world.arena, async move || {
            let telling = order.work.telling::<area::Parts>(running.tell());
            put_back(work, permit, stop, Tell::new(&telling), world, card).await
        }));
    }
    areas! {
        Home => |work, tell| home(work, &changes, stop, tell, world, card);
        #[cfg(feature = "scripts")]
        Scripts => |work, tell| crate::scripts::work(work, permit, &changes, stop, tell, world, card);
    }
    None
}

/// Every work whose code is on the card, with the ports of its area.
fn on_card<'j>(doing: Doing<'j>, order: &Order<Work>, card: &'j dyn Card) -> Put<'j> {
    let arena = doing.world.arena;
    macro_rules! ports {
        ($($Area:ident => $ports:ident($($more:expr),*);)*) => {
            $(if doing.work::<area::$Area>().is_some() {
                let ports = $ports(doing.world, $($more),*);
                return doing.put::<area::$Area>(ports);
            })*
        };
    }
    ports! {
        Computer => computer(card, order.by);
        Mine => mine(card);
        Mods => mods();
        Find => find(card);
        Settings => settings(card);
        Connection => connection();
        Parts => parts(card);
    }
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
        Login => login(doing, card);
        Pins => pins(doing, card);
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

/// The latest value of a work whose code is in the flash, once.
pub fn later<A: Area>(changes: &Changes<'_, Order<Work>>) -> impl Fn() -> Option<A::Work> {
    move || changes.take()?.work.copy::<A>()
}

async fn infrared(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let (sets, permit, stop) = (doing.world.sets(), doing.errand.permit, doing.errand.stop);
    let permit = permit.filter(|permit| permit.effect() == Effect::Sends);
    let mut doing = Some(doing);
    let done = sets
        .infrared(stop, &mut |sets::Infrared { ear, emitter, light, power, pins, .. }| {
            let out = permit.map(|permit| Out { sender: Sender::new(emitter, permit, stop), light, power, permit });
            doing.take()?.begin::<area::Infrared>(InfraredPorts {
                files: Files::new(card),
                ear: Some(ear),
                out,
                pins,
                clock: &Ticking,
            })
        })
        .await;
    over(done)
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
    let (sets, stop) = (doing.world.sets(), doing.errand.stop);
    let (files, random) = (Files::new(card), sets.random);
    let mut doing = Some((doing, files));
    let done = sets
        .nfc(stop, &mut |sets::Nfc { antenna, .. }| {
            let (doing, files) = doing.take()?;
            doing.begin::<area::Nfc>(NfcPorts { files, antenna, clock: &Ticking, ticks: &Ticking, random })
        })
        .await;
    over(done)
}

/// How a work ends that had a set of drivers.
pub fn over(done: sets::Done) -> Ending {
    done.unwrap_or_else(|lacks| match lacks {
        Lacks::Room => NO_ROOM,
        Lacks::Turn | Lacks::Pin => Ending::Stopped,
        Lacks::Code(why) => Ending::Failed(why_not(why)),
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

fn computer<'p>(world: &'static World, card: &'p dyn Card, by: oxiflipper_ui::By) -> ComputerPorts<'p> {
    let World { keyboard, random, .. } = *world;
    ComputerPorts { computer: keyboard, clock: &Ticking, random, layout: handed(), card, by }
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

fn mods(world: &'static World) -> ModsPorts<'static> {
    ModsPorts { shelf: world.mods }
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

fn find<'p>(world: &'static World, card: &'p dyn Card) -> FindPorts<'p> {
    FindPorts { card, clock: &Ticking, finding: world.finder, who: handed() }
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

/// How many things at once the first screen finds.
const AT_ONCE: usize = 8;

fn mine<'p>(world: &'static World, card: &'p dyn Card) -> MinePorts<'p> {
    MinePorts { files: Files::new(card), shelf: world.mods, has: &catalog_has }
}

async fn home(
    work: &oxiflipper_area_home::Work,
    changes: &Changes<'_, Order<Work>>,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_home::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    use oxiflipper_area_home::{Found, Work as Wants, run};
    if let Wants::Play(first) = work {
        let later = later::<area::Home>(changes);
        let takes = || if let Wants::Play(play) = later()? { Some(play) } else { None };
        let job = crate::dolphin::Job { first, takes: &takes, card, random: world.random, stop, tell };
        return crate::dolphin::work(job, world.arena, world.keeper).await;
    }
    let (mut files, mut mods) = (Files::new(card), Mods::new(world.mods));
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

fn settings<'p>(world: &'static World, card: &'p dyn Card) -> SettingsPorts<'p> {
    SettingsPorts { files: Files::new(card), clock: &Ticking, machine: world.machine }
}

async fn restart(
    start: oxiflipper_ports::machine::Start,
    stop: &Stop,
    tell: Tell<'_, oxiflipper_area_settings::Found>,
    world: &World,
) -> Ending {
    let mut trouble = None;
    let mut put = |told| {
        if let oxiflipper_ui::Told::Found(found) = told {
            trouble = Some(found);
        }
    };
    let ending = oxiflipper_area_settings::restart(start, world.machine, stop, &mut put).await;
    if let Some(found) = trouble {
        tell.fact(found).await;
    }
    ending
}

fn connection(world: &'static World) -> ConnectionPorts<'static> {
    ConnectionPorts { links: world.links, clock: &Ticking }
}

async fn put_back(
    work: &mend::Work,
    permit: Option<&Permit>,
    stop: &Stop,
    tell: Tell<'_, mend::Found>,
    world: &World,
    card: &dyn Card,
) -> Ending {
    let asker = Asker { permit: permit.map(|permit| permit as &dyn Allows), program: handed() };
    // Nobody says yet how each part on the card is.
    mend::mend(work, world.updates.ports(card), handed(), asker, &Worker, stop, &tell).await
}

fn parts<'p>(world: &'static World, card: &'p dyn Card) -> PartsPorts<'p> {
    PartsPorts { device: world.updates.ports(card), parts: handed() }
}
