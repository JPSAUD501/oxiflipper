// SPDX-License-Identifier: GPL-3.0-only

//! In the place of `src/platform/seldom.rs`, with what an app has of the radios, the readers, the cable and the pins. All of
//! it is in pieces on the card. What an app uses of the hardware comes when it first asks for that, and is there until the
//! app is gone.

use core::{alloc::Layout, convert::Infallible};

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_app_air::{AppAir, Room as AirRoom, Space};
use oxiflipper_app_bluetooth::Who;
use oxiflipper_app_cable::{AppComputer, AppLeader, NEWS};
use oxiflipper_app_cards::{AppCards, Memory, Room as CardsRoom};
use oxiflipper_app_nfc::Desk;
use oxiflipper_kit::{Refusal, nfc::Frame};
use oxiflipper_modules::Refusal as Unused;
use oxiflipper_ports::{Files, mods::Trouble};
use oxiflipper_sandbox::{Can, Done, Errand, Listing, Window};
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    drivers::{self, Driven, NO_ROOM, both},
    handed,
    kept::Kept,
    people::World,
    piece::{Loaded, Piece, load, piece},
    platform::sets::{PLACES, Space as Edges},
    ports::{
        app_air::{Asked, ForApps},
        app_bluetooth,
        app_cable::{Desks, Roles},
        app_cards::Device,
        app_nfc,
        clock::Ticking,
        codes::Codes,
        files::OwnDesk,
        makers::MakersKey,
    },
    stand::Stack,
};

pub struct Seldom {
    pub world: &'static World,
    /// What an app can be at the cable. The cable keeps these for a while after a driver that asked for one is gone.
    pub roles: Roles,
    pub desks: &'static Desks,
}

impl Seldom {
    fn edges<const PLACES: usize>(&self) -> Result<Edges<PLACES>, Refusal> {
        self.world.sets().rings().ok_or(NO_ROOM)
    }

    async fn load<P: Piece>(&self) -> Result<Loaded<P>, Unused<Error>> {
        load(self.world.arena, self.world.keeper).await
    }

    pub async fn list(&self, listing: Listing<'_>) -> Option<Result<u16, Trouble>> {
        match self.load::<List>().await {
            Ok(code) => code.perform((listing, self.world.arena)).await,
            Err(why) => Some(Err(unread(why)?)),
        }
    }

    async fn look_up<P>(&self, errand: Errand<'_>) -> Option<Result<Done, Trouble>>
    where
        P: for<'j> Piece<Job<'j> = (Errand<'j>, &'static Arena), Done = Option<Result<Done, Trouble>>>,
    {
        match self.load::<P>().await {
            Ok(code) => code.perform((errand, self.world.arena)).await,
            Err(why) => Some(Err(unread(why)?)),
        }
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
        Unused::Unread(error) if error != Error::NotFound => Trouble::Failed,
        _ => Trouble::PartMissing,
    })
}

/// The app that is open, as a driver knows it.
#[derive(Clone, Copy)]
struct App<'a> {
    name: &'a str,
    window: &'a Window,
    seldom: &'a Seldom,
}

impl App<'_> {
    async fn bring<P: for<'j> Piece<Job<'j> = App<'j>, Done = ()>>(self, can: Can) -> Infallible {
        let World { arena, keeper, .. } = *self.seldom.world;
        drivers::bring::<P, _>(self.window, can, (arena, keeper), self).await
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
                let Err(why) = $drive(app).await;
                app.window.cannot(why);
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
    type Job<'j> = (Listing<'j>, &'static Arena);
    type Done = Option<Result<u16, Trouble>>;

    async fn perform((listing, arena): Self::Job<'_>) -> Self::Done {
        let mut block = arena.block(Layout::new::<Stack<1536>>())?;
        Some(Stack::<1536>::place(block.bytes())?.run(|here| listing.make(here)).await)
    }
}

/// What a person or the one who opens a mod waits for each time is by itself, so that it is small.
macro_rules! errand {
    ($Errand:ident, $name:literal, $perform:ident on $size:literal, owns $($file:literal)+) => {
        struct $Errand;
        piece!($Errand, $name, owns $($file)+);

        // SAFETY: what stays is what the counter offers and how many the list has, which is letters and numbers, and wakers of
        // the executor.
        unsafe impl Piece for $Errand {
            type Job<'j> = (Errand<'j>, &'static Arena);
            type Done = Option<Result<Done, Trouble>>;

            async fn perform((errand, arena): Self::Job<'_>) -> Self::Done {
                let mut block = arena.block(Layout::new::<Stack<{ $size / 4 }>>())?;
                Some(Stack::<{ $size / 4 }>::place(block.bytes())?.run(|here| errand.$perform(here)).await)
            }
        }
    };
}

errand!(Look, "mods-look.piece", look on 6144, owns
    "crates/sandbox/src/shelf/look.rs" "crates/sandbox/src/shelf/old.rs" "crates/sandbox/src/shelf/ready.rs");
errand!(Work, "mods-work.piece", work on 8192, owns
    "crates/sandbox/src/shelf/deed.rs" "crates/sandbox/src/shelf/keep.rs");

async fn air(App { name, window, seldom }: App<'_>) -> Driven {
    let World { shared, arena, country, .. } = *seldom.world;
    let mut edges = seldom.edges::<PLACES>()?;
    let mut space = Kept::new(arena, Space::new).ok_or(NO_ROOM)?;
    let asked = Asked { law: country.law(), choices: handed() };
    let mut for_apps = ForApps::new(name, shared, edges.rings(), asked.law, asked.choices);
    let air = &AppAir::new(&asked, &Ticking, &mut space);
    let (mut desk, mut codes, key) = (handed::<OwnDesk>(), Codes::default(), MakersKey(shared));
    let mut room = AirRoom::Empty;
    both(air.serve(window, &mut room), air.run(&mut for_apps, Files::new(desk.card()), &key, &mut codes)).await
}

async fn cards(App { name, window, seldom }: App<'_>) -> Driven {
    let World { shared, arena, .. } = *seldom.world;
    let mut edges = seldom.edges()?;
    let mut memory = Kept::new(arena, || [0; size_of::<Memory>()]).ok_or(NO_ROOM)?;
    // SAFETY: what has it is made after it here, and dropped before it.
    let device = Device::new(name, shared, unsafe { edges.lend() });
    let cards = AppCards::new(device, &mut memory);
    let mut room = CardsRoom::new();
    both(cards.serve(window, &mut room), cards.keep()).await
}

async fn nfc(App { window, seldom, .. }: App<'_>) -> Driven {
    let World { shared, random, .. } = *seldom.world;
    let mut edges = seldom.edges::<PLACES>()?;
    let (desk, mut frame) = (Desk::new(), Frame::new());
    both(desk.serve(window, &mut frame), app_nfc::serve(&desk, &shared.bench, edges.rings(), random)).await
}

async fn wires(App { name, window, seldom }: App<'_>) -> Driven {
    let World { shared, arena, .. } = *seldom.world;
    drivers::wires(name, window, shared, arena).await
}

async fn computer(App { name, window, seldom }: App<'_>) -> Driven {
    let Seldom { world, roles, desks } = *seldom;
    let cable = world.at_cable.app_ports.of.open(roles, name);
    let leader = AppLeader::new(desks.leader());
    // The words of a script are the commands that this shell knows.
    let app = AppComputer::new(cable, desks.terminal(handed()), desks.session(), leader);
    match app.serve(window, &mut [0; NEWS]).await {}
}

async fn bluetooth(App { name, window, seldom }: App<'_>) -> Driven {
    let who = Who { device: handed(), folder: handed(), name, named: handed(), given: handed() };
    match app_bluetooth::open(seldom.world.roles, who).serve(window).await {}
}
