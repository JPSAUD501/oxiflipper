// SPDX-License-Identifier: GPL-3.0-only

//! Brings the commands of the cable that are on the card, and gives them the drivers. Which there are is in
//! `modules/src/commands.rs`, and `crates/operations` has the way of a line there and of the answer back.
//!
//! They have memory of the arena only while one of them runs, and for a moment before that, to read its line. All that a
//! driver needs beside the bench is there too, such as the rings of the DMA.

use core::{alloc::Layout, cell::Cell, future::pending, marker::PhantomData, sync::atomic::AtomicU32};

use embassy_futures::{
    join::join_array,
    select::{Either, select},
};
use oxiflipper_app::Needs;
use oxiflipper_app_air::Parts;
use oxiflipper_cc1101::Law;
use oxiflipper_console::Effect;
use oxiflipper_firmware_modules::commands::{self as modules, LentAntenna, LentTests, Serves, Visit};
use oxiflipper_modules::Refusal;
use oxiflipper_operations::{
    Absent, BuzzerDrivers, Calls, ContactsDrivers, Family, InfraredDrivers, InfraredLight, Light, NfcDrivers,
    PinsDrivers, RfidDrivers, SubGhzDrivers, UnpackDrivers, Unpacking, UpdateDrivers, Wanted, serve_updates,
};
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Air, Antenna as From, Card, Pool, Stop};
use oxiflipper_storage::Error;
use oxiflipper_update::Workspace;
use oxiflipper_whole::Kind;

use crate::{
    arena::{Arena, Block},
    card::Keeper,
    kept::Kept,
    loader::{Doing, Loaded},
    platform::{
        ending, guise,
        rooms::OnCard,
        sets::{self, Lacks, Sets},
    },
    ports::{
        antenna::Antenna,
        app_air::{Choices, ForApps},
        buzzer::Buzzer,
        clock::Ticking,
        codes::Codes,
        ear::InfraredEar,
        emitter::{self, Lamp, ModulePin},
        files::{self, OwnDesk},
        makers::Makers,
        near,
        offer::Offer,
        pins,
        power::Given,
        store::Store,
        tester::{Tester, Testing},
        update::Updates,
    },
    power,
    rooms::Shelves,
    shared::Shared,
    signals::{Dma, Lane, Rings},
    speaker::Tones,
    wait_room::{self, WaitRoom},
};

/// How many places the [`Rings`] of a receiver have. A signal of infrared with the shortest pulses, which are of 50 us,
/// takes 25 ms to fill them, a key that talks by itself 30 ms, and the pauses of a reader of ISO15693 10 ms.
const SHORT: usize = 512;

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
    keep(code, drivers, async |asked| in_room!(code.arena, install, asked)).await
}

/// `installs` is for the command that installs a package, whose code is in no part.
pub async fn keep(code: Code, mut drivers: Drivers, installs: impl AsyncFn(Asked<'_>) -> Absent) {
    let brings = async |wanted: Wanted| match wanted.family {
        // Beside the 37 KB for an archive there is no place for what the radios take.
        Family::Updates => installs((code, &mut drivers, wanted)).await,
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
        match wanted.family {
            Family::Infrared => infrared::<modules::Infrared>(code, drivers, wanted).await,
            Family::InfraredUniversal => infrared::<modules::InfraredUniversal>(code, drivers, wanted).await,
            Family::InfraredFiles => infrared::<modules::InfraredFiles>(code, drivers, wanted).await,
            Family::Rfid => rfid::<modules::Rfid>(code, drivers, wanted).await,
            Family::RfidWrites => rfid::<modules::RfidWrites>(code, drivers, wanted).await,
            Family::RfidActs => rfid::<modules::RfidActs>(code, drivers, wanted).await,
            Family::RfidRaw => rfid::<modules::RfidRaw>(code, drivers, wanted).await,
            Family::Ibutton => ibutton(code, drivers, wanted).await,
            Family::Nfc => nfc::<modules::Nfc>(code, drivers, wanted).await,
            Family::NfcScan => nfc::<modules::NfcScan>(code, drivers, wanted).await,
            Family::NfcPages => nfc::<modules::NfcPages>(code, drivers, wanted).await,
            Family::Buzzer => buzzer(code, drivers, wanted).await,
            Family::Pins => pins(code, drivers, wanted).await,
            Family::Bluetooth => bluetooth(code, drivers).await,
            Family::Subghz => subghz::<modules::Subghz>(code, drivers, wanted).await,
            Family::SubghzSends => subghz::<modules::SubghzSends>(code, drivers, wanted).await,
            Family::SubghzFiles => subghz::<modules::SubghzFiles>(code, drivers, wanted).await,
            Family::SubghzChat => subghz::<modules::SubghzChat>(code, drivers, wanted).await,
            Family::SubghzKeys => subghz::<modules::SubghzKeys>(code, drivers, wanted).await,
            // They never get here, because they have less room than this takes.
            Family::Updates | Family::Copies => Absent::NoRoom,
            // In one part they are far larger than the memory for it.
            Family::NfcFiles => Absent::NotYet,
        }
    };
    match select(ending::begun(), serves).await {
        Either::First(()) => Absent::Ends,
        Either::Second(absent) => absent,
    }
}

/// Takes archives apart for the command line and for programs. It is no command, so it goes on beside one.
#[embassy_executor::task(name = "archives")]
pub async fn take_apart(code: Code, unpacking: &'static Unpacking, mut desk: OwnDesk) {
    unpacking.keep(async || in_room!(code.arena, unpack, (code, unpacking, desk.card()))).await
}

async fn unpack(With((code, unpacking, card)): With<(Code, &Unpacking, &dyn Card)>, (): ()) -> Absent {
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    let Some(mut space) = code.workspace() else { return Absent::NoRoom };
    let serves = code.serve::<modules::Unpacking>(UnpackDrivers { unpacking, card, space: &mut space });
    match select(ending::begun(), serves).await {
        Either::First(()) => Absent::Ends,
        Either::Second(absent) => absent,
    }
}

impl Code {
    /// Has them there until this is dropped, or says why it cannot.
    async fn serve<F: Serves + 'static>(self, drivers: F::Drivers<'_>) -> Absent {
        match self.ready::<F>().await {
            Err(absent) => absent,
            Ok(ready) => {
                ready.begin(drivers).await;
                Absent::Unread
            }
        }
    }

    /// Their code is there, and only waits for the drivers.
    async fn ready<F: Serves + 'static>(self) -> Result<Ready<F>, Absent> {
        let shelves = &self.shelves.0;
        let part = shelves.find(F::FILE).ok_or(Absent::NoFile)?;
        let loaded = shelves.code_beside(part, async || Ok(OnCard(files::turn(self.keeper).await?))).await;
        let loaded: Loaded = loaded.map_err(why)?;
        let place = loaded.room_for::<F>().and_then(|room| shelves.block_now(room)).ok_or(Absent::NoRoom)?;
        Ok(Ready { loaded, place, calls: self.calls, _of: PhantomData })
    }

    fn sets(self, drivers: &Drivers) -> Sets {
        let Self { shelves, arena, keeper, .. } = self;
        Sets { shared: drivers.shared, shelves, arena, keeper, random: drivers.random }
    }

    /// The 37 KB to read an archive.
    fn workspace(self) -> Option<Kept<Workspace>> {
        Kept::inside(self.shelves.0.block_now(Layout::new::<Workspace>())?, || const { Workspace::new() })
    }

    /// Memory that the DMA goes round in.
    fn rings<const PLACES: usize>(self) -> Option<Space<PLACES>> {
        let mut block = self.shelves.0.block_now(Layout::new::<Both<PLACES>>())?;
        block.bytes().fill(0);
        Some(Space(block))
    }
}

/// Commands that are in memory, with the place for one visit of them.
struct Ready<F> {
    loaded: Loaded,
    place: Block<'static>,
    calls: &'static Calls,
    _of: PhantomData<F>,
}

impl<F: Serves + 'static> Ready<F> {
    fn begin(self, drivers: F::Drivers<'_>) -> Doing<'_> {
        let Self { loaded, place, calls, .. } = self;
        loaded.visit::<F>(place, Visit { calls, drivers })
    }
}

/// How commands are gone that had a set of drivers.
fn over(done: sets::Done) -> Absent {
    match done {
        Ok(_) => Absent::Unread,
        Err(Lacks::Room) => Absent::NoRoom,
        Err(Lacks::Turn | Lacks::Pin) => Absent::Busy,
        Err(Lacks::Code(refusal)) => why(refusal),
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

async fn infrared<F>(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent
where
    F: for<'d> modules::Family<Drivers<'d> = Option<InfraredDrivers<'d>>> + Serves + 'static,
{
    if wanted.begins.is_none() {
        return code.serve::<F>(None).await;
    }
    let shared = drivers.shared;
    let kept = pins::Kept::new("Infrared", None);
    let card = drivers.desk.card();
    if wanted.needs.is_none() {
        let drivers = InfraredDrivers { card, light: None, pins: &mut &kept, clock: &Ticking };
        return code.serve::<F>(Some(drivers)).await;
    }
    let Some(mut space) = code.rings::<SHORT>() else { return Absent::NoRoom };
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
    match select(code.serve::<F>(Some(drivers)), kept.keep()).await {
        Either::First(absent) => absent,
        Either::Second(()) => Absent::Busy,
    }
}

async fn rfid<F>(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent
where
    F: for<'d> modules::Family<Drivers<'d> = Option<RfidDrivers<'d>>> + Serves + 'static,
{
    if wanted.begins.is_none() {
        return code.serve::<F>(None).await;
    }
    let mut ready = match code.ready::<F>().await {
        Ok(ready) => Some(ready),
        Err(absent) => return absent,
    };
    let sets = code.sets(drivers);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let done = sets
        .rfid(&Stop::new(), &mut |sets::Rfid { coil, .. }| {
            Some(ready.take()?.begin(Some(RfidDrivers { card, coil, random, clock: &Ticking })))
        })
        .await;
    over(done)
}

async fn ibutton(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent {
    if wanted.begins.is_none() {
        return code.serve::<modules::Ibutton>(None).await;
    }
    let mut ready = match code.ready::<modules::Ibutton>().await {
        Ok(ready) => Some(ready),
        Err(absent) => return absent,
    };
    let sets = code.sets(drivers);
    let card = drivers.desk.card();
    let done = sets
        .ibutton(&Stop::new(), &mut |sets::Ibutton { contact, power, .. }| {
            Some(ready.take()?.begin(Some(ContactsDrivers { card, contact, power, clock: &Ticking })))
        })
        .await;
    over(done)
}

async fn nfc<F>(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent
where
    F: for<'d> modules::Family<Drivers<'d> = Option<NfcDrivers<'d, LentAntenna<'d>>>> + Serves + 'static,
{
    if wanted.begins.is_none() {
        return code.serve::<F>(None).await;
    }
    let Some(mut space) = code.rings::<SHORT>() else { return Absent::NoRoom };
    let mut bench = drivers.shared.bench.take().await;
    let parts = near::Parts::new(&mut bench, space.rings(), drivers.random);
    let Some(mut antenna) = Antenna::new(parts, code.arena) else { return Absent::NoRoom };
    let near = &mut LentAntenna(&mut antenna);
    let (card, random) = (drivers.desk.card(), drivers.random);
    code.serve::<F>(Some(NfcDrivers { card, near, random, clock: &Ticking, ticks: &Ticking })).await
}

async fn subghz<F>(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent
where
    F: for<'d> modules::Family<Drivers<'d> = Option<SubGhzDrivers<'d>>> + Serves + 'static,
{
    if wanted.begins.is_none() {
        return code.serve::<F>(None).await;
    }
    let Drivers { shared, desk, random, identity, law, choices, .. } = drivers;
    let mut cipher = match wanted.family {
        Family::SubghzKeys => match Makers::to_make(shared).await {
            Some(cipher) => cipher,
            None => return Absent::NoKey,
        },
        _ => Makers::to_read(shared).await,
    };
    let seen = guise::seen(identity);
    let (card, random, name) = (desk.card(), *random, seen.name().unwrap_or("Flipper"));
    let tools = SubGhzTools { card, cipher: &mut cipher, codes: &mut Codes::default(), random, name };
    let Some(needs) = wanted.needs else { return tools.serve::<F>(code, None).await };
    let from = if needs == Needs::SUBGHZ_OUTSIDE { From::Outside } else { From::Inside };
    let Some(mut space) = code.rings::<SHORT>() else { return Absent::NoRoom };
    let mut absent = Absent::Busy;
    let mut parts = ForApps::new("Command line", shared, space.rings(), law, choices);
    // Who needs the radio more gets it, and then this is over.
    let _ = parts.radio(from, async |radio| absent = tools.serve::<F>(code, Some(radio)).await).await;
    absent
}

struct SubGhzTools<'d> {
    card: &'d dyn Card,
    cipher: &'d mut Makers,
    codes: &'d mut Codes,
    random: &'d Pool,
    name: &'d str,
}

impl<'d> SubGhzTools<'d> {
    async fn serve<F>(self, code: Code, radio: Option<&'d mut (dyn Air + 'd)>) -> Absent
    where
        F: for<'a> modules::Family<Drivers<'a> = Option<SubGhzDrivers<'a>>> + Serves + 'static,
    {
        let Self { card, cipher, codes, random, name } = self;
        code.serve::<F>(Some(SubGhzDrivers { card, radio, cipher, codes, random, clock: &Ticking, name })).await
    }
}

/// This one is in the program and not on the card: its code and the 37 KB for an archive are more than the arena has free
/// while a cable is in use.
async fn install(With(asked): With<Asked<'_>>, (): ()) -> Absent {
    let calls = asked.0.calls;
    updates(asked, async |drivers| -> Absent { serve_updates(calls, drivers).await }).await
}

async fn copies(With(asked): With<Asked<'_>>, (): ()) -> Absent {
    let code = asked.0;
    updates(asked, async |drivers| code.serve::<modules::Copies>(drivers).await).await
}

pub async fn updates(
    (code, drivers, wanted): Asked<'_>,
    does: impl AsyncFnOnce(Option<UpdateDrivers<'_>>) -> Absent,
) -> Absent {
    // Settings that come back would be of two times when they are cut.
    let is_critical = wanted.begins == Some(Effect::Replaces);
    let kind = if is_critical { Kind::Critical } else { Kind::Job };
    let Some(_working) = ending::begin(kind) else { return Absent::Ends };
    let serves = async {
        if wanted.begins.is_none() {
            return does(None).await;
        }
        let Some(mut space) = code.workspace() else { return Absent::NoRoom };
        let device = drivers.updates.ports(drivers.desk.card());
        does(Some(UpdateDrivers { device, offers: drivers.offer, space: &mut space })).await
    };
    let ends = async {
        if is_critical {
            pending::<()>().await;
        }
        ending::begun().await;
    };
    match select(ends, serves).await {
        Either::First(()) => Absent::Ends,
        Either::Second(absent) => absent,
    }
}

async fn bluetooth(code: Code, drivers: &mut Drivers) -> Absent {
    let Some(mut testing) = Testing::new(&mut drivers.tester, code.arena) else { return Absent::NoRoom };
    code.serve::<modules::Bluetooth>(LentTests(&mut testing)).await
}

async fn buzzer(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent {
    if wanted.begins.is_none() {
        return code.serve::<modules::Buzzer>(None).await;
    }
    let mut turn = drivers.shared.speaker.take().await;
    let speaker = &mut *turn;
    let mut pin = speaker.pin.lend();
    let mut buzzer = Buzzer::new(Tones::new(speaker.timer.reborrow(), pin.pin()));
    code.serve::<modules::Buzzer>(Some(BuzzerDrivers { speaker: &mut buzzer, clock: &Ticking })).await
}

/// The pins themselves are with who keeps them, and stay as they are when their command is over.
async fn pins(code: Code, drivers: &mut Drivers, wanted: Wanted) -> Absent {
    if wanted.needs.is_none() {
        return code.serve::<modules::Pins>(None).await;
    }
    let mut ready = match code.ready::<modules::Pins>().await {
        Ok(ready) => Some(ready),
        Err(absent) => return absent,
    };
    let sets = code.sets(drivers);
    let done = sets
        .header(sets::Which::Wires, &Stop::new(), &mut |sets::Header { driver, .. }| {
            let sets::OnHeader::Wires(wires) = driver else { return None };
            Some(ready.take()?.begin(Some(PinsDrivers { wires, clock: &Ticking })))
        })
        .await;
    over(done)
}
