// SPDX-License-Identifier: GPL-3.0-only

//! Brings the commands of the cable that are on the card, and gives them the drivers. Which there are is in
//! `modules/src/commands.rs`, and `crates/operations` has the way of a line there and of the answer back.
//!
//! They have memory of the arena only while one of them runs, and for a moment before that, to read its line. All that a
//! driver needs beside the bench is there too, such as the rings of the DMA.

use core::{alloc::Layout, convert::Infallible, future::pending, pin::pin};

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
    Absent, BuzzerDrivers, Calls, CardWork, ContactsDrivers, Family, InfraredDrivers, InfraredLight, NfcDrivers,
    NfcFileDrivers, PinsDrivers, RfidDrivers, SubGhzDrivers, UnpackDrivers, Unpacking, UpdateDrivers, Wanted,
    serve_device, serve_files, serve_updates,
};
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Antenna as From, Card, Pool, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;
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
        sets::{self, Lacks, SHORT, Sets},
    },
    ports::{
        app_air::{Choices, ForApps},
        buzzer::Buzzer,
        clock::Ticking,
        codes::Codes,
        device::{Asked as Asker, Files, Own},
        files::{self, OwnDesk},
        makers::Makers,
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
    speaker::Tones,
    wait_room::{self, WaitRoom},
};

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
        let (file, kind) = part(wanted.family).ok_or(Absent::NoRoom)?;
        let mut ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            ready = ready.reads(kind).await?;
        }
        match kind {
            Of::Infrared => infrared(ready, drivers, wanted).await,
            Of::Rfid => rfid(ready, drivers).await,
            Of::Ibutton => ibutton(ready, drivers).await,
            Of::Nfc => nfc(ready, drivers).await,
            Of::NfcFiles => nfc_files(ready, drivers).await,
            Of::Buzzer => buzzer(ready, drivers).await,
            Of::Pins => pins(ready, wanted).await,
            Of::Bluetooth => bluetooth(ready, drivers).await,
            Of::Subghz => subghz(ready, drivers, wanted).await,
        }
    };
    until_the_end(false, serves).await
}

/// Which [`Kit`] the part of a family is of.
#[derive(Clone, Copy)]
enum Of {
    Infrared,
    Rfid,
    Ibutton,
    Nfc,
    NfcFiles,
    Buzzer,
    Pins,
    Bluetooth,
    Subghz,
}

/// The part with the commands of a family. None for those that are in the program, and for the one that [`copies`] brings.
const fn part(family: Family) -> Option<(&'static str, Of)> {
    Some(match family {
        Family::Infrared => (modules::Infrared::FILE, Of::Infrared),
        Family::InfraredUniversal => (modules::InfraredUniversal::FILE, Of::Infrared),
        Family::InfraredFiles => (modules::InfraredFiles::FILE, Of::Infrared),
        Family::Rfid => (modules::Rfid::FILE, Of::Rfid),
        Family::RfidWrites => (modules::RfidWrites::FILE, Of::Rfid),
        Family::RfidActs => (modules::RfidActs::FILE, Of::Rfid),
        Family::RfidRaw => (modules::RfidRaw::FILE, Of::Rfid),
        Family::Ibutton => (modules::Ibutton::FILE, Of::Ibutton),
        Family::Nfc => (modules::Nfc::FILE, Of::Nfc),
        Family::NfcScan => (modules::NfcScan::FILE, Of::Nfc),
        Family::NfcPages => (modules::NfcPages::FILE, Of::Nfc),
        Family::NfcFiles => (modules::NfcFiles::FILE, Of::NfcFiles),
        Family::Buzzer => (modules::Buzzer::FILE, Of::Buzzer),
        Family::Pins => (modules::Pins::FILE, Of::Pins),
        Family::Bluetooth => (modules::Bluetooth::FILE, Of::Bluetooth),
        Family::Subghz => (modules::Subghz::FILE, Of::Subghz),
        Family::SubghzSends => (modules::SubghzSends::FILE, Of::Subghz),
        Family::SubghzFiles => (modules::SubghzFiles::FILE, Of::Subghz),
        Family::SubghzChat => (modules::SubghzChat::FILE, Of::Subghz),
        Family::SubghzKeys => (modules::SubghzKeys::FILE, Of::Subghz),
        Family::Files | Family::Device | Family::Updates | Family::Copies => return None,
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
    fn begin<'v, K: Kit>(self, drivers: K::Drivers<'v>) -> Doing<'v>
    where
        Self: 'v,
    {
        self.loaded.visit::<K>(self.place, Visit { calls: self.code.calls, drivers })
    }

    /// Has those there that read a line without any driver. The others have to have theirs for it too.
    async fn reads(self, kind: Of) -> Result<Self, Absent> {
        let reads = match kind {
            Of::Infrared => self.begin::<modules::InfraredKit>(None),
            Of::Rfid => self.begin::<modules::RfidKit>(None),
            Of::Ibutton => self.begin::<modules::IbuttonKit>(None),
            Of::Nfc => self.begin::<modules::NfcKit>(None),
            Of::NfcFiles => self.begin::<modules::NfcFilesKit>(None),
            Of::Buzzer => self.begin::<modules::BuzzerKit>(None),
            Of::Pins => self.begin::<modules::PinsKit>(None),
            Of::Subghz => self.begin::<modules::SubghzKit>(None),
            Of::Bluetooth => return Ok(self),
        };
        reads.await;
        Err(Absent::Unread)
    }

    /// Has them there until this is dropped.
    async fn serve<K: Kit>(self, drivers: K::Drivers<'_>) -> Served {
        self.begin::<K>(drivers).await;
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

/// What a command says that had a set of drivers. It never leaves by itself.
const fn said(done: &Result<Ending, Lacks>) -> Served {
    Err(match done {
        Ok(_) => Absent::Unread,
        Err(Lacks::Room) => Absent::NoRoom,
        // Who needs a pin or the bench more gets it, and then this is over.
        Err(Lacks::Turn | Lacks::Pin) => Absent::Busy,
    })
}

async fn infrared(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    let sets = drivers.sets(ready.code);
    let card = drivers.desk.card();
    if wanted.needs.is_none() {
        let kept = pins::Kept::new("Infrared", None);
        let drivers = InfraredDrivers { card, light: None, pins: &mut &kept, clock: &Ticking };
        return ready.serve::<modules::InfraredKit>(Some(drivers)).await;
    }
    let mut ready = Some(ready);
    let done = sets
        .infrared(&Stop::new(), &mut |sets::Infrared { ear, emitter, light, power, pins, .. }| {
            let light = Some(InfraredLight { ear, emitter, light, power });
            let drivers = InfraredDrivers { card, light, pins, clock: &Ticking };
            Some(ready.take()?.begin::<modules::InfraredKit>(Some(drivers)))
        })
        .await;
    said(&done)
}

async fn rfid(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let mut ready = Some(ready);
    let done = sets
        .rfid(&Stop::new(), &mut |sets::Rfid { coil, .. }| {
            let drivers = RfidDrivers { card, coil, random, clock: &Ticking };
            Some(ready.take()?.begin::<modules::RfidKit>(Some(drivers)))
        })
        .await;
    said(&done)
}

async fn ibutton(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let card = drivers.desk.card();
    let mut ready = Some(ready);
    let done = sets
        .ibutton(&Stop::new(), &mut |sets::Ibutton { contact, power, .. }| {
            let drivers = ContactsDrivers { card, contact, power, clock: &Ticking };
            Some(ready.take()?.begin::<modules::IbuttonKit>(Some(drivers)))
        })
        .await;
    said(&done)
}

async fn nfc(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let mut ready = Some(ready);
    let done = sets
        .nfc(&Stop::new(), &mut |sets::Nfc { antenna, .. }| {
            let drivers = NfcDrivers { card, near: LentAntenna(antenna), random, clock: &Ticking, ticks: &Ticking };
            Some(ready.take()?.begin::<modules::NfcKit>(Some(drivers)))
        })
        .await;
    said(&done)
}

/// The card that they read or open is in their memory. What they do with it is in a part for each work, and the largest of
/// those has to find room beside them.
async fn nfc_files(ready: Ready, drivers: &mut Drivers) -> Served {
    let code = ready.code;
    let sets = drivers.sets(code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let room = WaitRoom::new(code.arena).ok_or(Absent::NoRoom)?;
    let mut works = Works { code, card, random, room };
    let mut ready = Some((ready, &mut works));
    let done = sets
        .nfc(&Stop::new(), &mut |sets::Nfc { antenna, .. }| {
            let (ready, works) = ready.take()?;
            let drivers = NfcFileDrivers { card, clock: &Ticking, works: LentWorks { works, antenna } };
            Some(ready.begin::<modules::NfcFilesKit>(Some(drivers)))
        })
        .await;
    said(&done)
}

/// Brings the code for one work with a card after the other.
struct Works<'b> {
    code: Code,
    card: &'b dyn Card,
    random: &'b Pool,
    room: WaitRoom<'b, { wait_room::size(card_work) }>,
}

impl CardWorks for Works<'_> {
    fn perform<'w>(&'w mut self, antenna: &'w mut dyn modules::Antenna, one: CardWork<'w>) -> Begun<'w> {
        let Self { code, card, random, room } = self;
        room.begin(|| card_work((*code, *card, *random, antenna), one))
    }
}

type WorksWith<'w> = (Code, &'w dyn Card, &'w Pool, &'w mut dyn modules::Antenna);

async fn card_work((code, card, random, antenna): WorksWith<'_>, one: CardWork<'_>) -> Ending {
    let Some(typed) = Typed::of(one.work, one.held) else { return Ending::Failed(ProblemCode::Unsupported) };
    let Ok(ready) = one.stop.race(|| code.ready(modules::file_of(typed))).await else { return Ending::Stopped };
    let ready = match ready {
        Ok(ready) => ready,
        Err(absent) => return Ending::Failed(code_of(absent)),
    };
    let files = oxiflipper_ports::Files::new(card);
    let ports = nfc::Ports { files, near: LentAntenna(antenna), clock: &Ticking, ticks: &Ticking, random };
    ready.begin::<modules::CardWorksKit>(CardJob { one, ports }).await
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
    let sets = drivers.sets(ready.code);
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
    let mut space = sets.rings::<SHORT>().ok_or(Absent::NoRoom)?;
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
    fn sets(&self, code: Code) -> Sets {
        Sets { shared: self.shared, shelves: code.shelves, arena: code.arena, random: self.random }
    }

    fn for_updates<'d>(&'d mut self, space: Option<&'d mut Workspace>) -> Option<UpdateDrivers<'d>> {
        let space = space?;
        Some(UpdateDrivers { device: self.updates.ports(self.desk.card()), offers: self.offer, space })
    }
}

async fn bluetooth(ready: Ready, drivers: &mut Drivers) -> Served {
    let Some(mut testing) = Testing::new(&mut drivers.tester, ready.code.arena) else { return Err(Absent::NoRoom) };
    ready.serve::<modules::BluetoothKit>(LentTests(&mut testing)).await
}

async fn buzzer(ready: Ready, drivers: &mut Drivers) -> Served {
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
