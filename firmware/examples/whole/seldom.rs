// SPDX-License-Identifier: GPL-3.0-only

//! In the place of `src/platform/seldom.rs`, with what an app has of the radios, the readers, the cable and the pins. Each
//! of them is there from when an app first asks for it until that app is gone.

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
use oxiflipper_ports::{
    Files,
    mods::{Answer, Trouble},
};
use oxiflipper_sandbox::{Can, Errand, Listing, Window};

use crate::{
    arena::Arena,
    handed,
    kept::Kept,
    people::{Terminal, World},
    ports::{
        app_air::{Asked, ForApps},
        app_bluetooth,
        app_cable::{AppCableRole, Desks},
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
    pub cable: &'static AppCableRole<Terminal>,
    pub desks: &'static Desks,
}

impl Seldom {
    pub async fn list(&self, listing: Listing<'_>) -> Option<Result<u16, Trouble>> {
        Some(Kept::new(self.world.arena, || listing.make())?.pinned().await)
    }

    pub async fn errand(&self, errand: Errand<'_>) -> Option<Result<Answer, Trouble>> {
        Some(Kept::new(self.world.arena, || errand.perform())?.pinned().await)
    }

    pub async fn serve(&self, name: &str, window: &Window) -> Infallible {
        let Self { world, cable, desks } = *self;
        let arena = world.arena;
        let air = bring(window, Can::AIR, arena, || air(name, window, world));
        let cards = Can::RFID.or(Can::CONTACT_KEY).or(Can::ONE_WIRE);
        let cards = bring(window, cards, arena, || self::cards(name, window, world));
        let nfc = bring(window, Can::NFC, arena, || nfc(window, world));
        let wires = bring(window, Can::WIRED, arena, || wires(name, window, world));
        let computer = bring(window, Can::COMPUTER, arena, || computer(name, window, cable, desks));
        let bluetooth = bring(window, Can::BLUETOOTH, arena, || bluetooth(name, window, world));
        match select(select3(air, cards, nfc), select3(wires, computer, bluetooth)).await {
            Either::First(Either3::First(never) | Either3::Second(never) | Either3::Third(never))
            | Either::Second(Either3::First(never) | Either3::Second(never) | Either3::Third(never)) => never,
        }
    }
}

const NO_ROOM: Refusal = Refusal::InUse(By::Other);

/// What a driver takes is in the arena, and only once the app wants something of it.
async fn bring<F: Future<Output = Refusal>>(
    window: &Window,
    can: Can,
    arena: &'static Arena,
    begin: impl Fn() -> F,
) -> Infallible {
    loop {
        window.lacks(can).await;
        let why = match Kept::new(arena, &begin) {
            Some(mut driver) => driver.pinned().await,
            None => NO_ROOM,
        };
        window.cannot(why);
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

async fn air(name: &str, window: &Window, world: &'static World) -> Refusal {
    let World { shared, arena, country, .. } = *world;
    let mut edges = tried!(Edges::<512>::new(arena));
    let mut space = tried!(Kept::new(arena, Space::new).ok_or(NO_ROOM));
    let (law, choices): (_, &'static dyn Fn() -> crate::ports::app_air::Choices) = (country.law(), handed());
    // SAFETY: what has it is made after it here, and dropped before it.
    let rings = Rings::new(unsafe { edges.lend() });
    let mut for_apps = ForApps::new(name, shared, rings, law, choices);
    let asked = Asked { law, choices };
    let air = &AppAir::new(&asked, &Ticking, &mut space);
    let (mut desk, mut codes, key) = (handed::<OwnDesk>(), Codes::default(), MakersKey(shared));
    let mut room = AirRoom::Empty;
    both(air.serve(window, &mut room), air.run(&mut for_apps, Files::new(desk.card()), &key, &mut codes)).await
}

async fn cards(name: &str, window: &Window, world: &'static World) -> Refusal {
    let World { shared, arena, .. } = *world;
    let mut edges = tried!(Edges::<1024>::new(arena));
    let mut memory = tried!(Kept::new(arena, || [0; size_of::<Memory>()]).ok_or(NO_ROOM));
    // SAFETY: what has it is made after it here, and dropped before it.
    let device = Device::new(name, shared, unsafe { edges.lend() });
    let cards = AppCards::new(device, &mut memory);
    let mut room = CardsRoom::new();
    both(cards.serve(window, &mut room), cards.keep()).await
}

async fn nfc(window: &Window, world: &'static World) -> Refusal {
    let World { shared, arena, random, .. } = *world;
    let mut edges = tried!(Edges::<EDGES>::new(arena));
    // SAFETY: what has it is made after it here, and dropped before it.
    let rings = Rings::new(unsafe { edges.lend() });
    let (desk, mut frame) = (Desk::new(), Frame::new());
    both(desk.serve(window, &mut frame), app_nfc::serve(&desk, &shared.bench, rings, random)).await
}

async fn wires(name: &str, window: &Window, world: &'static World) -> Refusal {
    let wires = AppWires::new(name, world.shared, world.arena);
    let mut room = WiresRoom::Empty;
    both(wires.serve(window, &mut room), wires.keep()).await
}

async fn computer(
    name: &str,
    window: &Window,
    cable: &'static AppCableRole<Terminal>,
    desks: &'static Desks,
) -> Refusal {
    let leader = AppLeader::new(desks.leader());
    // The words of a script are the commands that this shell knows.
    let app = AppComputer::new(cable.open(name), desks.terminal(handed()), desks.session(), leader);
    match app.serve(window, &mut [0; NEWS]).await {}
}

async fn bluetooth(name: &str, window: &Window, world: &'static World) -> Refusal {
    let who = Who { device: handed(), folder: handed(), name, named: handed(), given: handed() };
    match app_bluetooth::open(world.roles, who).serve(window).await {}
}
