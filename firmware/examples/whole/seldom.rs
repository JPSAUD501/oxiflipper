// SPDX-License-Identifier: GPL-3.0-only

//! In the place of `src/platform/seldom.rs`, with what an app has of the radios, the readers, the cable and the pins. All of
//! it is in pieces on the card. What an app uses of the hardware comes when it first asks for that, and is there until the
//! app is gone.

use core::{array, convert::Infallible, future::Future, sync::atomic::AtomicU32};

use embassy_futures::{
    join::join,
    select::{Either, Either3, select, select3},
};
use oxiflipper_app_air::{AppAir, Room as AirRoom, Space};
use oxiflipper_app_bluetooth::Who;
use oxiflipper_app_cable::{AppComputer, AppLeader, NEWS};
use oxiflipper_app_cards::{AppCards, Memory, Room as CardsRoom};
use oxiflipper_app_nfc::Desk;
use oxiflipper_kit::{By, Refusal, nfc::Frame};
use oxiflipper_modules::Refusal as Unused;
use oxiflipper_ports::{Files, mods::Trouble};
use oxiflipper_sandbox::{Can, Done, Errand, Listing, Window, trouble};
use oxiflipper_storage::Error;
use oxiflipper_usb::Serial;

use crate::{
    arena::Arena,
    handed,
    kept::Kept,
    people::{Terminal, World},
    piece::{Loaded, Piece, load, piece},
    platform::cable::{CommandLine, Guest},
    ports::{
        app_air::{Asked, Choices, ForApps},
        app_bluetooth,
        app_cable::{self, Desks, Part, Player},
        app_cards::Device,
        app_nfc,
        app_wires::{AppWires, Room as WiresRoom},
        clock::Ticking,
        codes::Codes,
        files::OwnDesk,
        makers::MakersKey,
    },
    signals::Rings,
    works::EDGES,
};

pub struct Seldom {
    pub world: &'static World,
    pub cable: app_cable::ForApps,
    pub desks: &'static Desks,
}

impl Seldom {
    async fn load<P: Piece>(&self) -> Result<Loaded<P>, Unused<Error>> {
        load(self.world.arena, self.world.keeper).await
    }

    pub async fn list(&self, listing: Listing<'_>) -> Option<Result<u16, Trouble>> {
        Some(match self.load::<List>().await {
            Ok(code) => code.perform(listing).await,
            Err(why) => Err(unread(why)?),
        })
    }

    async fn look_up<P>(&self, errand: Errand<'_>) -> Option<Result<Done, Trouble>>
    where
        P: for<'j> Piece<Job<'j> = Errand<'j>, Done = Result<Done, Trouble>>,
    {
        Some(match self.load::<P>().await {
            Ok(code) => code.perform(errand).await,
            Err(why) => Err(unread(why)?),
        })
    }

    pub async fn errand(&self, errand: Errand<'_>) -> Option<Result<Done, Trouble>> {
        if errand.is_deed() { self.look_up::<Work>(errand).await } else { self.look_up::<Look>(errand).await }
    }

    pub async fn serve(&self, name: &str, window: &Window) -> Infallible {
        let app = App { name, window, seldom: self };
        let cards = Can::RFID.or(Can::CONTACT_KEY).or(Can::ONE_WIRE);
        let radios = select3(app.bring::<Air>(Can::AIR), app.bring::<Cards>(cards), app.bring::<Nfc>(Can::NFC));
        let others = select3(
            app.bring::<Wires>(Can::WIRED),
            app.bring::<Computer>(Can::COMPUTER),
            app.bring::<Bluetooth>(Can::BLUETOOTH),
        );
        match select(radios, others).await {
            Either::First(Either3::First(never) | Either3::Second(never) | Either3::Third(never))
            | Either::Second(Either3::First(never) | Either3::Second(never) | Either3::Third(never)) => never,
        }
    }
}

/// None is that there is no room for it.
fn unread(why: Unused<Error>) -> Option<Trouble> {
    Some(match why {
        Unused::NoRoom => return None,
        Unused::Unread(Error::Gone) => Trouble::NoCard,
        Unused::Unread(_) | Unused::Unknown | Unused::OtherBuild(_) | Unused::Cut | Unused::Changed => Trouble::Failed,
    })
}

/// The app that is open, as a driver knows it.
#[derive(Clone, Copy)]
struct App<'a> {
    name: &'a str,
    window: &'a Window,
    seldom: &'a Seldom,
}

const NO_ROOM: Refusal = Refusal::InUse(By::Other);

impl<'a> App<'a> {
    /// Whoever drives it says in the window why it cannot, and after that the app may ask again.
    async fn bring<P: for<'j> Piece<Job<'j> = App<'j>, Done = ()>>(self, can: Can) -> Infallible {
        loop {
            self.window.lacks(can).await;
            match self.seldom.load::<P>().await {
                Ok(code) => code.perform(self).await,
                Err(Unused::NoRoom) => self.window.cannot(NO_ROOM),
                Err(Unused::Unread(error)) => self.window.cannot(Refusal::File(trouble(error))),
                Err(_) => self.window.cannot(Refusal::Broken),
            }
        }
    }
}

/// A driver in a piece of its own.
macro_rules! driver {
    ($Driver:ident, $name:literal, $drive:path, owns $($file:literal)+) => {
        struct $Driver;
        piece!($Driver, $name, owns $($file)+);

        // SAFETY: what stays is in the window and with what the firmware has of the hardware, which both are numbers, bytes
        // and wakers of the executor. What the driver has of the arena and of the hardware it gives back before it ends.
        unsafe impl Piece for $Driver {
            type Job<'j> = App<'j>;
            type Done = ();

            async fn perform(app: Self::Job<'_>) {
                app.window.cannot($drive(app).await);
            }
        }
    };
}

driver!(Air, "app-air.piece", air, owns
    "crates/app-air/src/hand.rs" "crates/app-air/src/hear.rs" "crates/app-air/src/run.rs"
    "crates/app-air/src/send.rs" "crates/app-air/src/state.rs");
driver!(Cards, "app-cards.piece", cards, owns
    "crates/app-cards/src/antenna.rs" "crates/app-cards/src/contact.rs" "crates/app-cards/src/hand.rs"
    "crates/app-cards/src/lib.rs" "crates/app-cards/src/state.rs" "crates/app-cards/src/wire.rs");
driver!(Nfc, "app-nfc.piece", nfc, owns
    "crates/app-nfc/src/desk.rs" "crates/app-nfc/src/port.rs" "crates/app-nfc/src/work.rs" "firmware/src/ports/app_nfc.rs");
driver!(Wires, "app-wires.piece", wires, owns "firmware/src/ports/app_wires.rs");
driver!(Computer, "app-computer.piece", computer, owns
    "crates/app-cable/src/computer.rs" "crates/app-cable/src/guard.rs");
driver!(Bluetooth, "app-bluetooth.piece", bluetooth, owns
    "crates/app-bluetooth/src/guard.rs" "crates/app-bluetooth/src/port.rs" "firmware/src/ports/app_bluetooth.rs");

struct List;
piece!(List, "mods-list.piece", owns "crates/sandbox/src/shelf/make.rs");

// SAFETY: what stays is the list on the card, and how many mods it has.
unsafe impl Piece for List {
    type Job<'j> = Listing<'j>;
    type Done = Result<u16, Trouble>;

    async fn perform(listing: Self::Job<'_>) -> Self::Done {
        listing.make().await
    }
}

/// What a person or the one who opens a mod waits for each time is by itself, so that it is small.
macro_rules! errand {
    ($Errand:ident, $name:literal, $perform:ident, owns $($file:literal)+) => {
        struct $Errand;
        piece!($Errand, $name, owns $($file)+);

        // SAFETY: what stays is what the counter offers and how many the list has, which is letters and numbers, and wakers of
        // the executor.
        unsafe impl Piece for $Errand {
            type Job<'j> = Errand<'j>;
            type Done = Result<Done, Trouble>;

            async fn perform(errand: Self::Job<'_>) -> Self::Done {
                errand.$perform().await
            }
        }
    };
}

errand!(Look, "mods-look.piece", look, owns
    "crates/sandbox/src/shelf/look.rs" "crates/sandbox/src/shelf/old.rs" "crates/sandbox/src/shelf/ready.rs");
errand!(Work, "mods-work.piece", work, owns
    "crates/sandbox/src/shelf/deed.rs" "crates/sandbox/src/shelf/keep.rs");

/// What an app is at the cable comes too, once it is to be something there.
pub struct AtCable {
    pub world: &'static World,
    pub terminal: Terminal,
}

impl CommandLine for AtCable {
    async fn session(&self, port: &mut Serial<'_>, guest: &Guest<'_>) {
        self.terminal.session(port, guest).await;
    }
}

impl Player for AtCable {
    async fn play(&self, part: Part<'_>) {
        // Without the code it is over, and the app hears that it lost the cable.
        if let Ok(code) = load::<Plays>(self.world.arena, self.world.keeper).await {
            code.perform((part, self)).await;
        }
    }
}

struct Plays;
piece!(Plays, "app-cable.piece", owns "firmware/src/ports/app_cable/part.rs");

// SAFETY: what stays is on the desk of the app, which is bytes, numbers and wakers of the executor. The computer sees
// another device before the wires are somebody else's.
unsafe impl Piece for Plays {
    type Job<'j> = (Part<'j>, &'j AtCable);
    type Done = ();

    async fn perform((part, player): Self::Job<'_>) {
        part.play(player).await;
    }
}

/// What DMA goes round in, for as long as the app is open.
struct Edges<const PLACES: usize>(Kept<[[AtomicU32; PLACES]; 2]>);

impl<const PLACES: usize> Edges<PLACES> {
    fn new(arena: &'static Arena) -> Result<Self, Refusal> {
        Kept::new(arena, || array::from_fn(|_| [const { AtomicU32::new(0) }; PLACES])).map(Self).ok_or(NO_ROOM)
    }

    /// # Safety
    /// Whoever gets it is dropped before this is, and ends DMA then.
    unsafe fn lend(&mut self) -> &'static mut [[AtomicU32; PLACES]; 2] {
        // SAFETY: nobody else has it while this is borrowed, and the caller sees to the rest.
        unsafe { self.0.place().as_mut() }
    }
}

macro_rules! tried {
    ($made:expr) => {
        match $made {
            Ok(made) => made,
            Err(why) => return why,
        }
    };
}

/// The drivers of one kind never end while the app is open.
async fn both(one: impl Future<Output = Infallible>, other: impl Future<Output = Infallible>) -> Refusal {
    match join(one, other).await.0 {}
}

async fn air(App { name, window, seldom }: App<'_>) -> Refusal {
    let World { shared, arena, country, .. } = *seldom.world;
    let mut edges = tried!(Edges::<512>::new(arena));
    let mut space = tried!(Kept::new(arena, Space::new).ok_or(NO_ROOM));
    let (law, choices): (_, &'static dyn Fn() -> Choices) = (country.law(), handed());
    // SAFETY: what has it is made after it here, and dropped before it.
    let rings = Rings::new(unsafe { edges.lend() });
    let mut for_apps = ForApps::new(name, shared, rings, law, choices);
    let asked = Asked { law, choices };
    let air = &AppAir::new(&asked, &Ticking, &mut space);
    let (mut desk, mut codes, key) = (handed::<OwnDesk>(), Codes::default(), MakersKey(shared));
    let mut room = AirRoom::Empty;
    both(air.serve(window, &mut room), air.run(&mut for_apps, Files::new(desk.card()), &key, &mut codes)).await
}

async fn cards(App { name, window, seldom }: App<'_>) -> Refusal {
    let World { shared, arena, .. } = *seldom.world;
    let mut edges = tried!(Edges::<1024>::new(arena));
    let mut memory = tried!(Kept::new(arena, || [0; size_of::<Memory>()]).ok_or(NO_ROOM));
    // SAFETY: what has it is made after it here, and dropped before it.
    let device = Device::new(name, shared, unsafe { edges.lend() });
    let cards = AppCards::new(device, &mut memory);
    let mut room = CardsRoom::new();
    both(cards.serve(window, &mut room), cards.keep()).await
}

async fn nfc(App { window, seldom, .. }: App<'_>) -> Refusal {
    let World { shared, arena, random, .. } = *seldom.world;
    let mut edges = tried!(Edges::<EDGES>::new(arena));
    // SAFETY: what has it is made after it here, and dropped before it.
    let rings = Rings::new(unsafe { edges.lend() });
    let (desk, mut frame) = (Desk::new(), Frame::new());
    both(desk.serve(window, &mut frame), app_nfc::serve(&desk, &shared.bench, rings, random)).await
}

async fn wires(App { name, window, seldom }: App<'_>) -> Refusal {
    let World { shared, arena, .. } = *seldom.world;
    let wires = AppWires::new(name, shared, arena);
    let mut room = WiresRoom::Empty;
    both(wires.serve(window, &mut room), wires.keep()).await
}

async fn computer(App { name, window, seldom }: App<'_>) -> Refusal {
    let Seldom { cable, desks, .. } = *seldom;
    let leader = AppLeader::new(desks.leader());
    // The words of a script are the commands that this shell knows.
    let app = AppComputer::new(cable.open(name), desks.terminal(handed()), desks.session(), leader);
    match app.serve(window, &mut [0; NEWS]).await {}
}

async fn bluetooth(App { name, window, seldom }: App<'_>) -> Refusal {
    let who = Who { device: handed(), folder: handed(), name, named: handed(), given: handed() };
    match app_bluetooth::open(seldom.world.roles, who).serve(window).await {}
}
