// SPDX-License-Identifier: GPL-3.0-only

//! Brings the commands of the cable that are on the card, and gives them the drivers. Which there are is in
//! `modules/src/commands.rs`, and `crates/operations` has the way of a line there and of the answer back.
//!
//! They have memory of the arena only while one of them runs, and for a moment before that, to read its line. All that a
//! driver needs beside the bench is there too, such as the rings of the DMA.

use core::{
    alloc::Layout,
    convert::Infallible,
    future::pending,
    pin::{Pin, pin},
};

use embassy_futures::{
    join::join_array,
    select::{Either, select},
};
use oxiflipper_cc1101::Law;
use oxiflipper_console::Effect;
use oxiflipper_firmware_modules::commands::{self as modules, Kit, Serves, Visit};
use oxiflipper_modules::Refusal;
use oxiflipper_operations::{
    Absent, Calls, Family, UnpackDrivers, Unpacking, UpdateDrivers, Wanted, serve_device, serve_files, serve_updates,
};
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Card, Pool};
use oxiflipper_storage::Error;
use oxiflipper_update::Workspace;
use oxiflipper_whole::Kind;

use crate::{
    arena::{Arena, Block},
    card::Keeper,
    errand::errand,
    from_card::{OnCard, gone},
    kept::Kept,
    loader::{Doing, Loaded},
    platform::ending,
    ports::{
        app_air::Choices,
        clock::Ticking,
        device::{Asked as Asker, Files, Own},
        files::{self, OwnDesk},
        offer::Offer,
        pins,
        power::Given,
        store::Store,
        tester::Tester,
        update::Updates,
    },
    rooms::Shelves,
    shared::Shared,
    stand,
    wait_room::{self, WaitRoom},
};

pub mod in_parts;

/// What a wait begins with. The wait has the alignment of its largest part, and where what it begins with has less, the
/// compiler puts all of it together on the stack and copies it from there to its place.
#[repr(align(8))]
struct With<T>(T);

/// Waits for this in memory of the arena that is as large as it. Most of the time no command runs, so nobody keeps what the
/// drivers and the wait for the card take.
macro_rules! in_room {
    ($arena:expr, $does:path, $with:expr) => {
        in_room!($arena, $does, $with, Asked<'_>)
    };
    ($arena:expr, $does:path, $with:expr, $With:ty) => {{
        async fn wait(With(with): With<$With>, (): ()) -> Absent {
            $does(with).await
        }
        const ROOM: usize = wait_room::size(wait);
        match WaitRoom::<ROOM>::new($arena) {
            Some(mut room) => room.begin(|| wait(With($with), ())).await,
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
    let brings = async |asked: Asked<'_>| match asked.2.family {
        Family::Updates => in_room!(code.arena, install, asked),
        Family::Files | Family::Device => in_room!(code.arena, own, asked),
        Family::Infrared | Family::InfraredUniversal | Family::InfraredFiles => {
            in_room!(code.arena, in_parts::infrared::bring, asked)
        }
        Family::Rfid | Family::RfidWrites | Family::RfidActs | Family::RfidRaw => {
            in_room!(code.arena, in_parts::rfid::bring, asked)
        }
        Family::Ibutton => in_room!(code.arena, in_parts::ibutton::bring, asked),
        Family::Nfc | Family::NfcPages | Family::NfcFiles => in_room!(code.arena, in_parts::nfc::bring, asked),
        Family::Subghz | Family::SubghzSends | Family::SubghzFiles | Family::SubghzChat | Family::SubghzKeys => {
            in_room!(code.arena, in_parts::subghz::bring, asked)
        }
        Family::Bluetooth | Family::Buzzer | Family::Pins | Family::Copies => {
            in_room!(code.arena, in_parts::others::bring, asked)
        }
    };
    keep(code, drivers, brings).await
}

/// `brings` has the commands of a family there, and ends when they cannot come.
pub async fn keep(code: Code, mut drivers: Drivers, brings: impl AsyncFn(Asked<'_>) -> Absent) {
    code.calls.keep(async |wanted| brings((code, &mut drivers, wanted)).await).await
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

/// Commands that are there, and that whoever brought them has pinned: given by value they would be in memory twice.
type Serving<'s> = Pin<&'s mut (dyn Future<Output = Served> + 's)>;

/// Has commands there until something takes them away, or until the device ends. The end waits for a critical one.
async fn until_the_end(is_critical: bool, serves: Serving<'_>) -> Absent {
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
    unpacking
        .keep(async || in_room!(code.arena, unpack, (code, unpacking, desk.card()), (Code, &Unpacking, &dyn Card)))
        .await
}

async fn unpack((code, unpacking, card): (Code, &Unpacking, &dyn Card)) -> Absent {
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    let serves = pin!(async {
        let mut space = code.workspace()?;
        let ready = code.ready(modules::Unpacking::FILE).await?;
        ready.serve::<modules::UnpackingKit>(UnpackDrivers { unpacking, card, space: &mut space }).await
    });
    until_the_end(false, serves).await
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
        let loaded: Loaded = errand(|here| {
            shelves.code_beside(part, || {
                let files = here.wait(files::turn(self.keeper)).map_err(gone)??;
                Ok(OnCard::new(files, here))
            })
        })
        .await
        .map_err(why)?;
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

async fn own((code, drivers, wanted): Asked<'_>) -> Absent {
    let (calls, own, files) = (code.calls, Asker(drivers.own), drivers.files);
    beside(pin!(async {
        match wanted.family {
            Family::Files => serve_files(calls, files).await,
            _ => serve_device(calls, own, files).await,
        }
    }))
    .await
}

/// Until the device ends, which waits for nothing of it.
pub async fn beside(serves: Serving<'_>) -> Absent {
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    until_the_end(false, serves).await
}

/// This one is in the program and not on the card: its code and the 37 KB for an archive are more than the arena has free
/// while a cable is in use.
async fn install(asked: Asked<'_>) -> Absent {
    let calls = asked.0.calls;
    updates(asked, async |drivers| serve_updates(calls, drivers, &INSTALLS_ON).await).await
}

/// The stack of that command.
pub const INSTALLS_ON: stand::Own<{ 7168 / 4 }> = stand::Own;

pub async fn updates(
    (code, drivers, wanted): Asked<'_>,
    does: impl AsyncFnOnce(Option<UpdateDrivers<'_>>) -> Served,
) -> Absent {
    // Settings that come back would be of two times when they are cut.
    let is_critical = wanted.begins == Some(Effect::Replaces);
    let Some(_working) = ending::begin(if is_critical { Kind::Critical } else { Kind::Job }) else {
        return Absent::Ends;
    };
    let serves = pin!(async {
        let mut space = code.space_for(wanted)?;
        does(drivers.for_updates(space.as_deref_mut())).await
    });
    until_the_end(is_critical, serves).await
}

impl Drivers {
    fn for_updates<'d>(&'d mut self, space: Option<&'d mut Workspace>) -> Option<UpdateDrivers<'d>> {
        let space = space?;
        Some(UpdateDrivers { device: self.updates.ports(self.desk.card()), offers: self.offer, space })
    }
}
