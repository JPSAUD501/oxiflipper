// SPDX-License-Identifier: GPL-3.0-only

//! Brings the commands of the cable that are on the card, and gives them the drivers. Which there are is in
//! `modules/src/commands.rs`, and `crates/operations` has the way of a line there and of the answer back.
//!
//! They have memory of the arena only while one of them runs, and for a moment before that, to read its line. All that a
//! driver needs beside the bench is there too, such as the rings of the DMA.

use core::{alloc::Layout, cell::Cell, convert::Infallible, future::pending, pin::pin, sync::atomic::AtomicU32};

use embassy_futures::{
    join::join_array,
    select::{Either, select},
};
use oxiflipper_app::Needs;
use oxiflipper_app_air::Parts;
use oxiflipper_area_nfc::{self as nfc, parts::typed::Typed};
use oxiflipper_cc1101::Law;
use oxiflipper_console::Effect;
use oxiflipper_firmware_modules::{
    Begun,
    commands::{self as modules, CardJob, CardWorks, Kit, LentAntenna, LentTests, LentWorks, Serves, Visit},
};
use oxiflipper_modules::Refusal;
use oxiflipper_operations::{
    Absent, BuzzerDrivers, Calls, CardWork, ContactsDrivers, Family, InfraredDrivers, InfraredLight, Light, NfcDrivers,
    NfcFileDrivers, PinsDrivers, RfidDrivers, SubGhzDrivers, UnpackDrivers, Unpacking, UpdateDrivers, Wanted,
    serve_device, serve_files, serve_updates,
};
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Antenna as From, Card, Pool};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;
use oxiflipper_update::Workspace;
use oxiflipper_whole::Kind;

use crate::{
    arena::{Arena, Block},
    card::Keeper,
    kept::Kept,
    loader::Loaded,
    platform::{ending, guise, rooms::OnCard},
    ports::{
        antenna::Antenna,
        app_air::{Choices, ForApps},
        buzzer::Buzzer,
        clock::Ticking,
        codes::Codes,
        coil::{self, RfidCoil},
        contact::IButton,
        device::{Asked as Asker, Files, Own},
        ear::InfraredEar,
        emitter::{self, Lamp, ModulePin},
        files::{self, OwnDesk},
        key_pins::KeyPins,
        makers::Makers,
        near,
        offer::Offer,
        pins,
        power::Given,
        store::Store,
        tester::{Tester, Testing},
        update::Updates,
        wires::{self, TwoWires},
    },
    power,
    rooms::Shelves,
    shared::Shared,
    signals::{Dma, Ear, Lane, Rings, ibutton::Wire},
    speaker::Tones,
    wait_room::{self, WaitRoom},
};

/// How many places the [`Rings`] of a receiver have. A signal of infrared with the shortest pulses, which are of 50 us,
/// takes 25 ms to fill them, a key that talks by itself 30 ms, and the pauses of a reader of ISO15693 10 ms.
const SHORT: usize = 512;
/// A card of 125 kHz that turns the phase of the field asks for the most: one for each 16 us.
const LONG: usize = 1024;

/// The two channels that every radio but Sub-GHz has, with their rings.
macro_rules! dma {
    ($bench:expr, $space:expr) => {
        Dma { first: $bench.dma2_channel_1.reborrow(), second: $bench.dma2_channel_2.reborrow(), rings: $space.rings() }
    };
}

/// What a wait begins with. The wait has the alignment of its largest part, and where what it begins with has less, the
/// compiler puts all of it together on the stack and copies it from there to its place.
#[repr(align(8))]
struct With<T>(T);

/// Waits for this in memory of the arena that is as large as it. Most of the time no command runs, so nobody keeps what the
/// drivers and the wait for the card take.
macro_rules! in_room {
    ($arena:expr, $does:expr, $with:expr) => {{
        const ROOM: usize = wait_room::size($does);
        match WaitRoom::<ROOM>::new($arena) {
            Some(mut room) => room.begin(|| $does(With($with), ())).await,
            None => Absent::NoRoom,
        }
    }};
}

/// What commands are done with.
pub struct Drivers {
    pub shared: &'static Shared,
    pub store: &'static Store,
    pub desk: OwnDesk,
    pub random: &'static Pool,
    pub tester: Tester,
    pub identity: &'static Identity,
    /// Where the device may send, whatever asks.
    pub law: &'static Law,
    pub choices: &'static dyn Fn() -> Choices,
    pub updates: &'static Updates,
    pub offer: &'static Offer,
    pub own: &'static Own,
    pub files: &'static Files,
}

/// Where their code comes from.
#[derive(Clone, Copy)]
pub struct Code {
    pub calls: &'static Calls,
    pub shelves: &'static Shelves,
    pub arena: &'static Arena,
    pub keeper: &'static Keeper,
}

/// A family that is wanted, and what it gets.
pub type Asked<'a> = (Code, &'a mut Drivers, Wanted);

#[embassy_executor::task(name = "commands")]
pub async fn run(code: Code, drivers: Drivers) {
    let of_the_program = async |asked: Asked<'_>| match asked.2.family {
        Family::Updates => in_room!(code.arena, install, asked),
        _ => in_room!(code.arena, own, asked),
    };
    keep(code, drivers, of_the_program).await
}

/// `of_the_program` is for the commands whose code is in no part, because they ask the firmware for more than is lent to
/// one.
pub async fn keep(code: Code, mut drivers: Drivers, of_the_program: impl AsyncFn(Asked<'_>) -> Absent) {
    let brings = async |wanted: Wanted| match wanted.family {
        Family::Updates | Family::Files | Family::Device => of_the_program((code, &mut drivers, wanted)).await,
        // Beside the 37 KB for an archive there is no place for what the radios take.
        Family::Copies => in_room!(code.arena, copies, (code, &mut drivers, wanted)),
        _ => in_room!(code.arena, bring, (code, &mut drivers, wanted)),
    };
    code.calls.keep(brings).await
}

/// How many pins they can have at once. Each takes a kilobyte for as long as the device is on, whether a pin is set or not.
const HANDS: usize = 2;

/// Keeps the pins as whoever types and the programs set them, whatever command runs meanwhile.
#[embassy_executor::task(name = "typed pins")]
pub async fn keep_pins(calls: &'static Calls, shared: &'static Shared) {
    let kept = [(); HANDS].map(|()| pins::Kept::new("Pins", None));
    let mut hands = kept.each_ref();
    let power = Given::to_person(shared);
    select(calls.turns.keep_pins(&mut hands, &power, &Ticking), join_array(kept.each_ref().map(pins::Kept::keep)))
        .await;
}

async fn bring(With((code, drivers, wanted)): With<Asked<'_>>, (): ()) -> Absent {
    // Nothing begins once the device ends, and the end waits for what goes on.
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    // The charger is heard on every antenna, and an erase of the flash stops this core for longer than a signal waits.
    let has_bench = wanted.needs.is_some_and(|needs| needs.has_bench());
    let _quiet = has_bench.then(|| (power::pause_charging(), drivers.store.hold_still()));
    let serves = async {
        let ready = code.ready(file(wanted.family)?).await?;
        match wanted.family {
            Family::Infrared | Family::InfraredUniversal | Family::InfraredFiles => {
                infrared(ready, drivers, wanted).await
            }
            Family::Rfid | Family::RfidWrites | Family::RfidActs | Family::RfidRaw => {
                rfid(ready, drivers, wanted).await
            }
            Family::Ibutton => ibutton(ready, drivers, wanted).await,
            Family::Nfc | Family::NfcScan | Family::NfcPages => nfc(ready, drivers, wanted).await,
            Family::NfcFiles => nfc_files(ready, drivers, wanted).await,
            Family::Buzzer => buzzer(ready, drivers, wanted).await,
            Family::Pins => pins(ready, wanted).await,
            Family::Bluetooth => bluetooth(ready, drivers).await,
            Family::Subghz | Family::SubghzSends | Family::SubghzFiles | Family::SubghzChat | Family::SubghzKeys => {
                subghz(ready, drivers, wanted).await
            }
            Family::Files | Family::Device | Family::Updates | Family::Copies => Err(Absent::NoRoom),
        }
    };
    until_the_end(false, serves).await
}

/// The part with the commands of a family.
const fn file(family: Family) -> Result<&'static str, Absent> {
    Ok(match family {
        Family::Infrared => modules::Infrared::FILE,
        Family::InfraredUniversal => modules::InfraredUniversal::FILE,
        Family::InfraredFiles => modules::InfraredFiles::FILE,
        Family::Rfid => modules::Rfid::FILE,
        Family::RfidWrites => modules::RfidWrites::FILE,
        Family::RfidActs => modules::RfidActs::FILE,
        Family::RfidRaw => modules::RfidRaw::FILE,
        Family::Ibutton => modules::Ibutton::FILE,
        Family::Nfc => modules::Nfc::FILE,
        Family::NfcScan => modules::NfcScan::FILE,
        Family::NfcPages => modules::NfcPages::FILE,
        Family::NfcFiles => modules::NfcFiles::FILE,
        Family::Buzzer => modules::Buzzer::FILE,
        Family::Pins => modules::Pins::FILE,
        Family::Bluetooth => modules::Bluetooth::FILE,
        Family::Subghz => modules::Subghz::FILE,
        Family::SubghzSends => modules::SubghzSends::FILE,
        Family::SubghzFiles => modules::SubghzFiles::FILE,
        Family::SubghzChat => modules::SubghzChat::FILE,
        Family::SubghzKeys => modules::SubghzKeys::FILE,
        Family::Copies => modules::Copies::FILE,
        // They are in the program.
        Family::Files | Family::Device | Family::Updates => return Err(Absent::NoRoom),
    })
}

/// Has commands there until something takes them away, or until the device ends. The end waits for a critical one.
async fn until_the_end(is_critical: bool, serves: impl Future<Output = Served>) -> Absent {
    let ends = async {
        if is_critical {
            pending::<()>().await;
        }
        ending::begun().await;
    };
    match select(ends, serves).await {
        Either::First(()) => Absent::Ends,
        Either::Second(Err(absent)) => absent,
    }
}

/// Takes archives apart for the command line and for programs. It is no command, so it goes on beside one.
#[embassy_executor::task(name = "archives")]
pub async fn take_apart(code: Code, unpacking: &'static Unpacking, mut desk: OwnDesk) {
    unpacking.keep(async || in_room!(code.arena, unpack, (code, unpacking, desk.card()))).await
}

async fn unpack(With((code, unpacking, card)): With<(Code, &Unpacking, &dyn Card)>, (): ()) -> Absent {
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    until_the_end(false, async {
        let mut space = code.workspace()?;
        let ready = code.ready(modules::Unpacking::FILE).await?;
        ready.serve::<modules::UnpackingKit>(UnpackDrivers { unpacking, card, space: &mut space }).await
    })
    .await
}

/// Commands never leave by themselves.
pub type Served = Result<Infallible, Absent>;

/// A part that is in memory with the place for its commands. Only what they are done with is missing.
struct Ready {
    code: Code,
    loaded: Loaded,
    place: Block<'static>,
}

impl Ready {
    /// Has them there until this is dropped.
    async fn serve<K: Kit>(self, drivers: K::Drivers<'_>) -> Served {
        self.loaded.visit::<K>(self.place, Visit { calls: self.code.calls, drivers }).await;
        Err(Absent::Unread)
    }
}

impl Code {
    async fn ready(self, file: &str) -> Result<Ready, Absent> {
        let shelves = &self.shelves.0;
        let part = shelves.find(file).ok_or(Absent::NoFile)?;
        let loaded = shelves.code_beside(part, async || Ok(OnCard(files::turn(self.keeper).await?))).await;
        let loaded: Loaded = loaded.map_err(why)?;
        let place = loaded.room_to_visit().and_then(|room| shelves.block_now(room)).ok_or(Absent::NoRoom)?;
        Ok(Ready { code: self, loaded, place })
    }

    /// The 37 KB to read an archive.
    fn workspace(self) -> Result<Kept<Workspace>, Absent> {
        let block = self.shelves.0.block_now(Layout::new::<Workspace>());
        block.and_then(|block| Kept::inside(block, || const { Workspace::new() })).ok_or(Absent::NoRoom)
    }

    /// The same for an update. None is needed only to read a line.
    fn space_for(self, wanted: Wanted) -> Result<Option<Kept<Workspace>>, Absent> {
        wanted.begins.map(|_| self.workspace()).transpose()
    }

    /// Memory that the DMA goes round in.
    fn rings<const PLACES: usize>(self) -> Result<Space<PLACES>, Absent> {
        let mut block = self.shelves.0.block_now(Layout::new::<Both<PLACES>>()).ok_or(Absent::NoRoom)?;
        block.bytes().fill(0);
        Ok(Space(block))
    }
}

pub const fn why(refusal: Refusal<Error>) -> Absent {
    match refusal {
        Refusal::Unknown | Refusal::OtherBuild(_) | Refusal::Changed | Refusal::Unread(Error::NotFound) => {
            Absent::NoFile
        }
        Refusal::Unread(Error::Gone) => Absent::NoCard,
        Refusal::Unread(Error::InUse) => Absent::Busy,
        Refusal::NoRoom => Absent::NoRoom,
        Refusal::Cut | Refusal::Unread(_) => Absent::Unread,
    }
}

type Both<const PLACES: usize> = [[AtomicU32; PLACES]; 2];

struct Space<const PLACES: usize>(Block<'static>);

impl<const PLACES: usize> Space<PLACES> {
    fn rings(&mut self) -> Rings<'_> {
        // SAFETY: the block has the size and the alignment of them, nobody else has it, and every bit in it is one that they
        // can have.
        let both = unsafe { self.0.start().cast::<Both<PLACES>>().as_mut() };
        // SAFETY: whoever has them here is dropped with its future, and the turn with the bench, which stops the DMA, ends
        // before the block goes back.
        unsafe { Rings::lent(both) }
    }
}

async fn infrared(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::InfraredKit>(None).await;
    }
    let shared = drivers.shared;
    let kept = pins::Kept::new("Infrared", None);
    let card = drivers.desk.card();
    if wanted.needs.is_none() {
        let drivers = InfraredDrivers { card, light: None, pins: &mut &kept, clock: &Ticking };
        return ready.serve::<modules::InfraredKit>(Some(drivers)).await;
    }
    let mut space = ready.code.rings::<SHORT>()?;
    let mut bench = shared.bench.take().await;
    let bench = &mut *bench;
    let lane = Lane::new(dma!(bench, space));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let light = Cell::new(Light::Inside);
    let lamp = || match light.get() {
        Light::Inside => Lamp::Inside,
        Light::Module => Lamp::Module,
    };
    let (inside, pin) = (&mut bench.infrared_out, ModulePin::Kept(&kept));
    let mut emitter = emitter::InfraredLight::new(bench.timer_1.reborrow(), inside, pin, &lane, &lamp);
    let mut power = Given::to_person(shared);
    let light = InfraredLight { ear: &mut ear, emitter: &mut emitter, light: &light, power: &mut power };
    let drivers = InfraredDrivers { card, light: Some(light), pins: &mut &kept, clock: &Ticking };
    match select(ready.serve::<modules::InfraredKit>(Some(drivers)), kept.keep()).await {
        Either::First(served) => served,
        Either::Second(()) => Err(Absent::Busy),
    }
}

async fn rfid(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::RfidKit>(None).await;
    }
    let mut space = ready.code.rings::<LONG>()?;
    let mut bench = drivers.shared.bench.take().await;
    let bench = &mut *bench;
    let lane = Lane::new(dma!(bench, space));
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
    let (card, random) = (drivers.desk.card(), drivers.random);
    ready.serve::<modules::RfidKit>(Some(RfidDrivers { card, coil: &mut coil, random, clock: &Ticking })).await
}

async fn ibutton(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::IbuttonKit>(None).await;
    }
    let mut space = ready.code.rings::<SHORT>()?;
    let mut bench = drivers.shared.bench.take().await;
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
    let Some(mut pins) = KeyPins::new(IButton::new(wire, ear), ready.code.arena) else { return Err(Absent::NoRoom) };
    let mut power = Given::to_person(drivers.shared);
    let (card, contact) = (drivers.desk.card(), &mut (&mut pins as &mut dyn oxiflipper_firmware_modules::KeyPins));
    ready
        .serve::<modules::IbuttonKit>(Some(ContactsDrivers { card, contact, power: &mut power, clock: &Ticking }))
        .await
}

async fn nfc(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::NfcKit>(None).await;
    }
    let mut space = ready.code.rings::<SHORT>()?;
    let mut bench = drivers.shared.bench.take().await;
    let parts = near::Parts::new(&mut bench, space.rings(), drivers.random);
    let Some(mut antenna) = Antenna::new(parts, ready.code.arena) else { return Err(Absent::NoRoom) };
    let near = &mut LentAntenna(&mut antenna);
    let (card, random) = (drivers.desk.card(), drivers.random);
    ready.serve::<modules::NfcKit>(Some(NfcDrivers { card, near, random, clock: &Ticking, ticks: &Ticking })).await
}

/// The card that they read or open is in their memory. What they do with it is in a part for each work, and the largest of
/// those has to find room beside them.
async fn nfc_files(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::NfcFilesKit>(None).await;
    }
    let code = ready.code;
    let mut space = code.rings::<SHORT>()?;
    let mut bench = drivers.shared.bench.take().await;
    let parts = near::Parts::new(&mut bench, space.rings(), drivers.random);
    let Some(antenna) = Antenna::new(parts, code.arena) else { return Err(Absent::NoRoom) };
    let (card, random) = (drivers.desk.card(), drivers.random);
    let Some(room) = WaitRoom::new(code.arena) else { return Err(Absent::NoRoom) };
    let works = LentWorks(&mut Works { with: WorksWith { code, antenna, card, random }, room });
    ready.serve::<modules::NfcFilesKit>(Some(NfcFileDrivers { card, clock: &Ticking, works })).await
}

/// Brings the code for one work with a card after the other.
struct Works<'b> {
    with: WorksWith<'b>,
    room: WaitRoom<'b, { wait_room::size(card_work) }>,
}

struct WorksWith<'b> {
    code: Code,
    antenna: Antenna<'b>,
    card: &'b dyn Card,
    random: &'b Pool,
}

impl CardWorks for Works<'_> {
    fn perform<'w>(&'w mut self, one: CardWork<'w>) -> Begun<'w> {
        let Self { with, room } = self;
        room.begin(|| card_work(with, one))
    }
}

async fn card_work(with: &mut WorksWith<'_>, one: CardWork<'_>) -> Ending {
    let WorksWith { code, antenna, card, random } = with;
    let Some(typed) = Typed::of(one.work, one.held) else { return Ending::Failed(ProblemCode::Unsupported) };
    let Ok(ready) = one.stop.race(|| code.ready(modules::file_of(typed))).await else { return Ending::Stopped };
    let Ready { code, loaded, place } = match ready {
        Ok(ready) => ready,
        Err(absent) => return Ending::Failed(code_of(absent)),
    };
    let files = oxiflipper_ports::Files::new(*card);
    let ports = nfc::Ports { files, near: LentAntenna(antenna), clock: &Ticking, ticks: &Ticking, random: *random };
    loaded.visit::<modules::CardWorksKit>(place, Visit { calls: code.calls, drivers: CardJob { one, ports } }).await
}

/// Why the code for a part of a command is not there, as the command says it.
const fn code_of(absent: Absent) -> ProblemCode {
    match absent {
        Absent::NoCard => ProblemCode::NoCard,
        Absent::NoFile | Absent::NotYet | Absent::NoKey => ProblemCode::NotFound,
        Absent::NoRoom | Absent::Busy => ProblemCode::Busy,
        Absent::Unread | Absent::Ends => ProblemCode::Failed,
    }
}

async fn subghz(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::SubghzKit>(None).await;
    }
    let Drivers { shared, desk, random, identity, law, choices, .. } = drivers;
    let mut cipher = match wanted.family {
        Family::SubghzKeys => Makers::to_make(shared).await.ok_or(Absent::NoKey)?,
        _ => Makers::to_read(shared).await,
    };
    let seen = guise::seen(identity);
    let (card, random, name) = (desk.card(), *random, seen.name().unwrap_or("Flipper"));
    let (cipher, codes, clock) = (&mut cipher, &mut Codes::default(), &Ticking);
    let Some(needs) = wanted.needs else {
        let with = SubGhzDrivers { card, radio: None, cipher, codes, random, clock, name };
        return ready.serve::<modules::SubghzKit>(Some(with)).await;
    };
    let from = if needs == Needs::SUBGHZ_OUTSIDE { From::Outside } else { From::Inside };
    let mut space = ready.code.rings::<SHORT>()?;
    let mut served = Err(Absent::Busy);
    let mut parts = ForApps::new("Command line", shared, space.rings(), law, choices);
    // Who needs the radio more gets it, and then this is over.
    let _ = parts
        .radio(from, async |radio| {
            let with = SubGhzDrivers { card, radio: Some(radio), cipher, codes, random, clock, name };
            served = ready.serve::<modules::SubghzKit>(Some(with)).await;
        })
        .await;
    served
}

async fn own(With((code, drivers, wanted)): With<Asked<'_>>, (): ()) -> Absent {
    let (calls, own, files) = (code.calls, Asker(drivers.own), drivers.files);
    beside(async {
        match wanted.family {
            Family::Files => serve_files(calls, files).await,
            _ => serve_device(calls, own, files).await,
        }
    })
    .await
}

/// Until the device ends, which waits for nothing of it.
pub async fn beside(serves: impl Future<Output = Served>) -> Absent {
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    until_the_end(false, serves).await
}

/// This one is in the program and not on the card: its code and the 37 KB for an archive are more than the arena has free
/// while a cable is in use.
async fn install(With(asked): With<Asked<'_>>, (): ()) -> Absent {
    let calls = asked.0.calls;
    updates(asked, async |drivers| serve_updates(calls, drivers).await).await
}

async fn copies(With(asked): With<Asked<'_>>, (): ()) -> Absent {
    let code = asked.0;
    updates(asked, async |drivers| code.ready(modules::Copies::FILE).await?.serve::<modules::CopiesKit>(drivers).await)
        .await
}

pub async fn updates(
    (code, drivers, wanted): Asked<'_>,
    does: impl AsyncFnOnce(Option<UpdateDrivers<'_>>) -> Served,
) -> Absent {
    // Settings that come back would be of two times when they are cut.
    let is_critical = wanted.begins == Some(Effect::Replaces);
    let Some(_working) = ending::begin(if is_critical { Kind::Critical } else { Kind::Job }) else {
        return Absent::Ends;
    };
    until_the_end(is_critical, async {
        let mut space = code.space_for(wanted)?;
        does(drivers.for_updates(space.as_deref_mut())).await
    })
    .await
}

impl Drivers {
    fn for_updates<'d>(&'d mut self, space: Option<&'d mut Workspace>) -> Option<UpdateDrivers<'d>> {
        let space = space?;
        Some(UpdateDrivers { device: self.updates.ports(self.desk.card()), offers: self.offer, space })
    }
}

async fn bluetooth(ready: Ready, drivers: &mut Drivers) -> Served {
    let Some(mut testing) = Testing::new(&mut drivers.tester, ready.code.arena) else { return Err(Absent::NoRoom) };
    ready.serve::<modules::BluetoothKit>(LentTests(&mut testing)).await
}

async fn buzzer(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::BuzzerKit>(None).await;
    }
    let mut turn = drivers.shared.speaker.take().await;
    let speaker = &mut *turn;
    let mut pin = speaker.pin.lend();
    let mut buzzer = Buzzer::new(Tones::new(speaker.timer.reborrow(), pin.pin()));
    ready.serve::<modules::BuzzerKit>(Some(BuzzerDrivers { speaker: &mut buzzer, clock: &Ticking })).await
}

/// The pins themselves are with who keeps them, and stay as they are when their command is over.
async fn pins(ready: Ready, wanted: Wanted) -> Served {
    if wanted.needs.is_none() {
        return ready.serve::<modules::PinsKit>(None).await;
    }
    let desk = wires::Desk::new();
    let room = pin!(None);
    let mut wires = TwoWires::new(&desk, room, wires::work);
    ready.serve::<modules::PinsKit>(Some(PinsDrivers { wires: &mut wires, clock: &Ticking })).await
}
