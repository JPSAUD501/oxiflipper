// SPDX-License-Identifier: GPL-3.0-only

//! In the place of `src/platform/seldom.rs`, with what an app has of the radios, the readers, the cable and the pins. All of
//! it is in pieces on the card. What an app uses of the hardware comes when it first asks for that, and is there until the
//! app is gone.

use core::{
    alloc::Layout,
    cell::RefCell,
    cell::{Cell, OnceCell},
    convert::Infallible,
    future::{Future as _, poll_fn},
    pin::Pin,
    task::{Context, Poll},
};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use oxiflipper_app_air::{
    Air, Comes, Desk as AirDesk, Hears, Knows, Light, Long, Packets, Sends, Short, Tools, part_of,
};
use oxiflipper_app_bluetooth::{AppBluetooth, Who};
use oxiflipper_app_cable::{AppComputer, AppLeader, NEWS, type_for};
use oxiflipper_app_cards::{AppCards, Memory, Room as CardsRoom};
use oxiflipper_app_nfc::{Desk, Reads, Tag};
use oxiflipper_hid::{Name, Pairing, UsbIdentity};
use oxiflipper_kit::{Refusal, Through, nfc::Frame};
use oxiflipper_modules::Refusal as Unused;
use oxiflipper_ports::{Files, Me, codes::Settings, mods::Trouble};
use oxiflipper_sandbox::{Can, Done, Job, Opening, Placed, Window};
use oxiflipper_storage::Error;

use crate::{
    arena::Arena,
    bench::Bench,
    drivers::{self, Driven, Ended, NO_ROOM},
    errand::Worker,
    handed,
    kept::Kept,
    people::World,
    piece::{Like, Performs, Piece, load, piece},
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
        near,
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

    /// Does this on a stack of its own, with code from the card. None is that there is no room for it.
    pub async fn errand(&self, job: Job<'_>) -> Option<Result<Done, Trouble>> {
        let World { arena, keeper, .. } = *self.world;
        let piece = match &job {
            Job::List(_) => Like::<Look>::of::<List>(),
            Job::Errand(errand) if errand.is_deed() => Like::<Look>::of::<Work>(),
            Job::Errand(_) => Like::<Look>::of::<Look>(),
        };
        match piece.load(arena, keeper).await {
            Ok(code) => code.perform((job, arena)).await,
            Err(why) => Some(Err(unread(why)?)),
        }
    }

    /// Puts an app in its memory, which begins at `base`. None is that there is no room for it.
    pub async fn load(&self, opening: &Opening<'_>, into: &mut [u8], base: u32) -> Option<Result<Placed, Trouble>> {
        let World { arena, keeper, .. } = *self.world;
        match load::<Load>(arena, keeper).await {
            Ok(code) => Some(code.perform((opening, into, base)).await),
            Err(why) => Some(Err(unread(why)?)),
        }
    }

    pub async fn serve(&self, name: &str, window: &Window) -> Infallible {
        let (air, nfc) = (OnceCell::new(), OnceCell::new());
        let app = App { name, window, seldom: self, air: &air, nfc: &nfc };
        let serves = Serves { app, at_work: [const { Cell::new(None) }; _] };
        match select(serves.bring(), poll_fn(|cx| serves.poll(cx))).await {
            Either::First(never) | Either::Second(never) => never,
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
    /// From the first time that the app asks for the light or the radio, or for cards of 13.56 MHz.
    air: &'a OnceCell<Kept<Air>>,
    nfc: &'a OnceCell<Kept<Desk>>,
}

/// How many kinds of drivers there are.
const KINDS: usize = 12;

/// One of them. All have the same job, and this is the first.
type Kind = Like<OfLight>;

/// Who does what. The first that can do something of what the app wants is the one.
fn kinds() -> [(Can, Kind); KINDS] {
    [
        (Can::LIGHT, Kind::of::<OfLight>()),
        // What an app keeps sending with the radio is no packet, as far as anybody knows before it sends.
        (Can::SENDS, Kind::of::<OfSends>()),
        (Can::HEARS, Kind::of::<OfHears>()),
        (Can::PACKETS, Kind::of::<OfPackets>()),
        (Can::KNOWS_AIR, Kind::of::<OfKnows>()),
        // What an app keeps sending for is mostly a card that it is.
        (Can::NFC_TAG, Kind::of::<OfTag>()),
        (Can::NFC_READS.or(Can::NFC_ASKS), Kind::of::<OfReads>()),
        (Can::RFID.or(Can::CONTACT_KEY).or(Can::ONE_WIRE), Kind::of::<Cards>()),
        (Can::WIRED, Kind::of::<Wires>()),
        (Can::COMPUTER, Kind::of::<Computer>()),
        (Can::BLUETOOTH, Kind::of::<Bluetooth>()),
        (Can::TYPES, Kind::of::<Typist>()),
    ]
}

/// What has the light or the radio. There is one of these at a time, whichever the app needs. So it is with the two sides of
/// a card of 13.56 MHz.
const ON_AIR: Can = Can::LIGHT.or(Can::RADIO);

/// The drivers of one app, each in its place once the app asked for it. All but those of which there is one at a time stay
/// until the app is gone.
struct Serves<'a> {
    app: App<'a>,
    at_work: [Cell<Option<Performs<'a, Ended>>>; KINDS],
}

impl<'a> Serves<'a> {
    fn poll(&self, cx: &mut Context<'_>) -> Poll<Infallible> {
        for ((can, _), place) in kinds().into_iter().zip(&self.at_work) {
            let Some(mut driver) = place.take() else { continue };
            match Pin::new(&mut driver).poll(cx) {
                Poll::Pending => place.set(Some(driver)),
                Poll::Ready(Ended(why)) => {
                    drop(driver);
                    self.fails(can, why);
                }
            }
        }
        Poll::Pending
    }

    /// Nobody is there for it, and the app hears why, now or when it has nothing to do.
    fn fails(&self, can: Can, why: Refusal) {
        let App { window, air, nfc, .. } = self.app;
        if can == Can::TYPES {
            window.types().cannot(why, "");
        } else if window.close(can) {
            window.cannot(why);
        }
        if let Some(desk) = nfc.get().filter(|_| Can::NFC.has(can)) {
            desk.lose(why);
        }
        self.is_gone(can);
        if let Some(air) = air.get().filter(|_| ON_AIR.has(can)) {
            air.lose(part_of(can), why);
        }
    }

    /// Says so to what the next of its kind goes on with.
    fn is_gone(&self, can: Can) {
        let App { air, nfc, .. } = self.app;
        if let Some(air) = air.get().filter(|_| ON_AIR.has(can)) {
            air.is_gone();
        }
        if let Some(desk) = nfc.get().filter(|_| Can::NFC.has(can)) {
            desk.is_gone();
        }
    }

    /// Who of these is in memory.
    fn there(&self, of: Can) -> Can {
        let mut there = Can::NOTHING;
        for ((can, _), place) in kinds().into_iter().zip(&self.at_work) {
            let driver = place.take();
            if driver.is_some() && of.has(can) {
                there = can;
            }
            place.set(driver);
        }
        there
    }

    /// Gives back the memory of these, if they are there.
    fn leave(&self, which: Can) {
        for ((can, _), place) in kinds().into_iter().zip(&self.at_work) {
            if which.has(can) && place.take().is_some() {
                self.app.window.close(can);
                self.is_gone(can);
            }
        }
    }

    /// What is to be done next that takes another driver than those in memory.
    fn poll_next(&self, cx: &Context<'_>) -> Poll<Either<Comes, Can>> {
        let App { window, air, nfc, .. } = self.app;
        let mut end = None;
        if let Some(air) = air.get() {
            let there = self.there(ON_AIR);
            if let Poll::Ready(comes) = air.poll_comes(cx, there) {
                return Poll::Ready(Either::First(comes));
            }
            if there == Can::NOTHING && window.is_idle() {
                end = air.take_end();
            }
        }
        if let Some(desk) = nfc.get() {
            let there = self.there(Can::NFC);
            if let Poll::Ready(can) = desk.poll_comes(cx, there) {
                return Poll::Ready(Either::First(Comes::ToListen(can)));
            }
            if end.is_none() && there == Can::NOTHING && window.is_idle() {
                end = desk.take_end();
            }
        }
        if let Some((part, end)) = end {
            window.tell_end(part, end);
        }
        if window.types().poll_wanted(cx).is_ready() {
            return Poll::Ready(Either::Second(Can::TYPES));
        }
        window.poll_lacks(cx, Can::ALL).map(Either::Second)
    }

    async fn bring(&self) -> Infallible {
        let App { window, .. } = self.app;
        loop {
            match poll_fn(|cx| self.poll_next(cx)).await {
                // What the app waits for is then what it lacks.
                Either::First(Comes::ToAnswer) => self.leave(ON_AIR),
                Either::First(Comes::ToListen(can)) => {
                    // Until it is there, what the app asks for of it waits.
                    window.open(can);
                    self.load(can).await;
                }
                Either::Second(wanted) => match self.who(wanted) {
                    Ok(can) if can == self.there(can) => window.gives_to(can),
                    Ok(can) => self.load(can).await,
                    Err(why) => window.cannot(why),
                },
            }
        }
    }

    /// Who does what the app wants of this. What several go on with is there from here on.
    fn who(&self, wanted: Can) -> Result<Can, Refusal> {
        let App { air, nfc, seldom, .. } = self.app;
        if ON_AIR.has(wanted) {
            Ok(there(air, seldom, Air::new)?.answers(wanted, self.there(ON_AIR)))
        } else if Can::NFC.has(wanted) {
            Ok(there(nfc, seldom, Desk::new)?.answers(wanted))
        } else {
            Ok(wanted)
        }
    }

    async fn load(&self, wanted: Can) {
        let World { arena, keeper, .. } = *self.app.seldom.world;
        let all = kinds().into_iter().zip(&self.at_work);
        let Some(((can, piece), place)) = all.into_iter().find(|((can, _), _)| can.has(wanted)) else { return };
        // The one that only answers takes little time to come again, and each of the others may need its room.
        self.leave(Can::KNOWS_AIR.or([ON_AIR, Can::NFC].into_iter().find(|one| one.has(can)).unwrap_or(Can::NOTHING)));
        match piece.load(arena, keeper).await {
            Ok(code) => place.set(Some(code.perform(self.app))),
            Err(why) => self.fails(can, drivers::unread(why)),
        }
    }
}

/// What is in this place of the arena, which is made the first time.
fn there<'a, T>(place: &'a OnceCell<Kept<T>>, seldom: &Seldom, make: impl FnOnce() -> T) -> Result<&'a T, Refusal> {
    if place.get().is_none() {
        let _ = place.set(Kept::new(seldom.world.arena, make).ok_or(NO_ROOM)?);
    }
    place.get().map(|kept| &**kept).ok_or(NO_ROOM)
}

/// A driver in a piece of its own.
macro_rules! driver {
    ($Driver:ident, $name:literal, $drive:path, owns $($file:literal)+) => {
        struct $Driver;
        piece!($Driver, $name, owns $($file)+);

        // SAFETY: what stays is in the window, in `Air` and with what the firmware has of the hardware, which all are numbers,
        // bytes and wakers of the executor. What the driver has of the arena and of the hardware it gives back before it ends.
        unsafe impl Piece for $Driver {
            type Job<'j> = App<'j>;
            type Done = Ended;

            async fn perform(app: Self::Job<'_>) -> Ended {
                $drive(app).await.into()
            }
        }
    };
}

driver!(OfLight, "app-light.piece", light, owns "crates/app-air/src/light.rs");
driver!(OfHears, "app-hears.piece", hears, owns "crates/app-air/src/hears.rs");
driver!(OfPackets, "app-packets.piece", packets, owns "crates/app-air/src/packets.rs");
driver!(OfSends, "app-sends.piece", sends, owns "crates/app-air/src/sends.rs");
driver!(OfKnows, "app-knows.piece", knows, owns "crates/app-air/src/knows.rs");
driver!(Cards, "app-cards.piece", cards, owns
    "crates/app-cards/src/antenna.rs" "crates/app-cards/src/contact.rs" "crates/app-cards/src/hand.rs"
    "crates/app-cards/src/lib.rs" "crates/app-cards/src/state.rs" "crates/app-cards/src/wire.rs");
driver!(OfTag, "app-tag.piece", tag, owns "crates/app-nfc/src/tag.rs");
driver!(OfReads, "app-reads.piece", reads, owns "crates/app-nfc/src/read.rs");
driver!(Wires, "app-wires.piece", wires, owns "firmware/src/ports/app_wires.rs");
driver!(Computer, "app-computer.piece", computer, owns
    "crates/app-cable/src/computer.rs" "crates/app-cable/src/guard.rs");
driver!(Bluetooth, "app-bluetooth.piece", bluetooth, owns
    "crates/app-bluetooth/src/guard.rs" "crates/app-bluetooth/src/port.rs" "firmware/src/ports/app_bluetooth.rs");

driver!(Typist, "app-types.piece", types, owns "crates/app-cable/src/typing.rs");

/// What is done with the mods, each in a piece of its own. What a person or the one who opens a mod waits for each time is
/// by itself, so that it is small.
macro_rules! errand {
    ($Errand:ident, $name:literal, $job:pat => $perform:expr, on $size:literal, owns $($file:literal)+) => {
        struct $Errand;
        piece!($Errand, $name, owns $($file)+);

        // SAFETY: what stays is the list on the card, what the counter offers and how many the list has, which is letters and
        // numbers, and wakers of the executor.
        unsafe impl Piece for $Errand {
            type Job<'j> = (Job<'j>, &'static Arena);
            type Done = Option<Result<Done, Trouble>>;

            async fn perform((job, arena): Self::Job<'_>) -> Self::Done {
                // It is only brought for these.
                let $job = job else { return Some(Err(Trouble::Failed)) };
                let mut block = arena.block(Layout::new::<Stack<{ $size / 4 }>>())?;
                Some(Stack::<{ $size / 4 }>::place(block.bytes())?.run($perform).await)
            }
        }
    };
}

errand!(List, "mods-list.piece", Job::List(listing) => |here| listing.make(here).map(Done::Listed), on 6144, owns
    "crates/sandbox/src/shelf/make.rs");
errand!(Look, "mods-look.piece", Job::Errand(errand) => |here| errand.look(here), on 6144, owns
    "crates/sandbox/src/shelf/look.rs" "crates/sandbox/src/shelf/old.rs" "crates/sandbox/src/shelf/ready.rs");
errand!(Work, "mods-work.piece", Job::Errand(errand) => |here| errand.work(here), on 8192, owns
    "crates/sandbox/src/shelf/deed.rs" "crates/sandbox/src/shelf/keep.rs");

struct Load;
piece!(Load, "app-load.piece", owns "crates/sandbox/src/shelf/load.rs");

// SAFETY: what stays is the app in its memory, which is bytes.
unsafe impl Piece for Load {
    type Job<'j> = (&'j Opening<'j>, &'j mut [u8], u32);
    type Done = Result<Placed, Trouble>;

    async fn perform((opening, into, base): Self::Job<'_>) -> Self::Done {
        opening.load(&Worker, into, base).await
    }
}

/// What each driver of the light or the radio has.
async fn with_air(app: App<'_>, work: impl AsyncFnOnce(&Air, &mut ForApps<'_>, &Asked<'_>) -> Infallible) -> Driven {
    let World { shared, country, .. } = *app.seldom.world;
    let mut edges = app.seldom.edges::<PLACES>()?;
    let air = app.air.get().ok_or(NO_ROOM)?;
    let asked = Asked { law: country.law(), choices: handed() };
    let mut for_apps = ForApps::new(app.name, shared, edges.rings(), asked.law, asked.choices);
    match work(air, &mut for_apps, &asked).await {}
}

async fn light(app: App<'_>) -> Driven {
    let mut long = Kept::new(app.seldom.world.arena, || Long::EMPTY).ok_or(NO_ROOM)?;
    with_air(app, async |air, for_apps, _| {
        let mut short = Short::EMPTY;
        let desk = AirDesk::new(air, &Ticking, Some(&mut *long), Some(&mut short));
        Light::serve(&desk, app.window, for_apps).await
    })
    .await
}

async fn hears(app: App<'_>) -> Driven {
    with_air(app, async |air, for_apps, _| {
        let (mut short, mut codes) = (Short::EMPTY, Codes::default());
        Hears::serve(&AirDesk::new(air, &Ticking, None, Some(&mut short)), app.window, for_apps, &mut codes).await
    })
    .await
}

async fn packets(app: App<'_>) -> Driven {
    with_air(app, async |air, for_apps, asked| {
        Packets::serve(&AirDesk::new(air, &Ticking, None, None), app.window, for_apps, asked).await
    })
    .await
}

async fn sends(app: App<'_>) -> Driven {
    let World { shared, arena, .. } = *app.seldom.world;
    let mut long = Kept::new(arena, || Long::EMPTY).ok_or(NO_ROOM)?;
    with_air(app, async |air, for_apps, asked| {
        let (mut card, mut codes) = (handed::<OwnDesk>(), Codes::default());
        let tools = Tools { files: Files::new(card.card()), vault: MakersKey(shared), codes: &mut codes, rules: asked };
        Sends::serve(&AirDesk::new(air, &Ticking, Some(&mut *long), None), app.window, for_apps, tools).await
    })
    .await
}

async fn knows(app: App<'_>) -> Driven {
    let World { arena, country, .. } = *app.seldom.world;
    let air = app.air.get().ok_or(NO_ROOM)?;
    let mut settings = Kept::new(arena, Settings::default).ok_or(NO_ROOM)?;
    let asked = Asked { law: country.law(), choices: handed() };
    let mut card = handed::<OwnDesk>();
    match Knows::new(air, &asked, Files::new(card.card()), &mut settings).serve(app.window).await {}
}

async fn cards(App { name, window, seldom, .. }: App<'_>) -> Driven {
    let World { shared, arena, .. } = *seldom.world;
    let mut edges = seldom.edges()?;
    let mut memory = Kept::new(arena, || [0; size_of::<Memory>()]).ok_or(NO_ROOM)?;
    // SAFETY: what has it is made after it here, and dropped before it.
    let device = Device::new(name, shared, unsafe { edges.lend() });
    let cards = AppCards::new(device, &mut memory);
    let mut room = CardsRoom::new();
    match join(cards.serve(window, &mut room), cards.keep()).await.0 {}
}

async fn tag(App { window, seldom, nfc, .. }: App<'_>) -> Driven {
    let World { shared, random, .. } = *seldom.world;
    let mut edges = seldom.edges::<PLACES>()?;
    let desk = nfc.get().ok_or(NO_ROOM)?;
    let (tag, mut frame, mut rings) = (Tag::new(desk), Frame::new(), edges.rings());
    let work = async |bench: &mut Bench| {
        tag.work(&mut near::Antenna::new(near::Parts::new(bench, rings.reborrow(), random))).await;
    };
    match join(tag.serve(window, &mut frame), app_nfc::serve(desk, Can::NFC_TAG, &shared.bench, work)).await.0 {}
}

async fn reads(App { window, seldom, nfc, .. }: App<'_>) -> Driven {
    let desk = nfc.get().ok_or(NO_ROOM)?;
    let reads = Reads::new(desk);
    let work = async |bench: &mut Bench| reads.work(&mut near::Reads::new(bench)).await;
    match join(reads.serve(window), app_nfc::serve(desk, Can::NFC_READS, &seldom.world.shared.bench, work)).await.0 {}
}

async fn wires(App { name, window, seldom, .. }: App<'_>) -> Driven {
    let World { shared, arena, .. } = *seldom.world;
    drivers::wires(name, window, shared, arena).await
}

async fn computer(App { name, window, seldom, .. }: App<'_>) -> Driven {
    let Seldom { world, roles, desks } = *seldom;
    let cable = world.at_cable.app_ports.of.open(roles, name);
    let leader = AppLeader::new(desks.leader());
    // The words of a script are the commands that this shell knows.
    let app = AppComputer::new(cable, desks.terminal(handed()), desks.session(), leader);
    match app.serve(window, &mut [0; NEWS]).await {}
}

async fn bluetooth(App { name, window, seldom, .. }: App<'_>) -> Driven {
    let who = Who { device: handed(), folder: handed(), name, named: handed(), given: handed() };
    let bluetooth = RefCell::new(app_bluetooth::open(seldom.world.roles, who));
    match AppBluetooth::serve(&bluetooth, window).await {}
}

/// It is gone when that is typed, and comes again for the next.
async fn types(App { window, seldom, .. }: App<'_>) -> Driven {
    let me = |through| match through {
        Through::Cable => Me::Cable(UsbIdentity::default()),
        Through::Bluetooth => {
            Me::Bluetooth { address: None, name: Name::EMPTY, pairing: Pairing::CompareCodes, remembers: true }
        }
    };
    let mut keyboard = seldom.world.keyboard;
    type_for(window, &mut keyboard, &me, &Ticking, &handed()).await;
    Err(Refusal::Broken)
}
