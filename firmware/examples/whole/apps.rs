// SPDX-License-Identifier: GPL-3.0-only

//! The apps: the host of `src/platform/app.rs`, and the drivers that no app has through it yet. Here one work asks each of
//! them for everything.

use core::{future::poll_fn, hint::black_box, sync::atomic::AtomicU32};

use embassy_executor::Spawner;
use embassy_futures::select::select3;
use oxiflipper_app_air::{AppAir, Next, Room as AirRoom, Space};
use oxiflipper_app_bluetooth::Who;
use oxiflipper_app_cable::{AppComputer, AppLeader, NEWS};
use oxiflipper_app_cards::{AppCards, Memory, Room as CardsRoom};
use oxiflipper_app_nfc::{Desk, Held, Room as NfcRoom, Worker};
use oxiflipper_calls::{Writer, answer_bluetooth, put_news};
use oxiflipper_ports::Files;
use oxiflipper_sandbox::Drivers;

use crate::{
    cage::Seat,
    handed,
    kept::Kept,
    people::{Terminal, World},
    pieces,
    platform::{
        self,
        app::{Around, Host, Locks},
    },
    ports::{
        app_air::{Asked, ForApps},
        app_bluetooth,
        app_cable::{AppCableRole, CommandLine, Desks},
        app_cards::{self, Device},
        app_nfc,
        app_secrets::{self, AppSecrets},
        app_wires::{AppWires, Room as WiresRoom},
        clock::Ticking,
        codes::Codes,
        files::OwnDesk,
        makers::MakersKey,
    },
    usb::Serial,
    works::{EDGES, lasting, rings},
};

const NAME: &str = "App";

macro_rules! once {
    ($what:ty, $made:expr) => {
        &*defmt::unwrap!(cortex_m::singleton!(: $what = $made))
    };
}

/// Starts what an app needs.
#[inline(never)]
pub fn start(tasks: Spawner, world: &'static World) {
    let World { arena, shared, store, random, keys, .. } = *world;
    let secrets = once!(AppSecrets, AppSecrets::new(store, random));
    tasks.spawn(defmt::unwrap!(app_secrets::run(secrets)));
    let around = Around { likes: handed(), battery: handed(), did: handed(), serial: handed() };
    let locks = Locks { secrets, slots: oxiflipper_ports::Keys::new(keys) };
    let host = once!(Host, Host::new(arena, shared, handed::<Seat>(), around, locks));
    let secret = defmt::unwrap!(secrets.list_key().ok());
    black_box(platform::app::start(tasks, host, handed(), &Ticking, store, secret));
    tasks.spawn(defmt::unwrap!(drivers(world)));
}

/// The arena has them, and only while an app is open.
#[embassy_executor::task]
async fn drivers(world: &'static World) {
    let arena = world.arena;
    macro_rules! each {
        ($($driver:expr),*) => {$(
            if let Some(mut work) = Kept::new(arena, || $driver) {
                work.pinned().await;
            }
        )*};
    }
    each!(air(world, handed(), handed()), cards(world, handed()), wires(world));
    black_box(pieces::app_nfc(world).await.is_ok());
    each!(computer(world), bluetooth(world));
}

/// Every call of an app that is for a driver.
async fn ask(mut drivers: impl Drivers) {
    let mut answer = [0; 256];
    let to = &mut Writer::new(&mut answer);
    loop {
        let mut into = [0; 256];
        black_box(drivers.air(handed(), to).await.is_ok());
        black_box(drivers.nfc(handed()).await.is_ok());
        black_box(drivers.nfc_exchange(handed(), handed(), &mut into).await.is_ok());
        black_box(drivers.nfc_step(handed(), handed()).await.is_ok());
        black_box(drivers.rfid(handed()).await.is_ok());
        black_box(drivers.contact_key(handed()).await.is_ok());
        black_box(drivers.wired(handed(), to).await.is_ok());
        black_box(drivers.one_wire(handed(), to).await.is_ok());
        black_box(drivers.computer(handed(), to).await.is_ok());
        black_box(drivers.bluetooth(handed(), to).await.is_ok());
        black_box(drivers.keep_sending(handed()).await.is_ok());
        drivers.stop(handed()).await;
        // The host is without this until somebody has news for it.
        black_box(put_news(handed(), to));
    }
}

async fn air(world: &'static World, mut desk: OwnDesk, choices: &'static dyn Fn() -> crate::ports::app_air::Choices) {
    let World { shared, arena, country, .. } = *world;
    let Some(rings) = rings::<512>(arena) else { return };
    let Some(space) = lasting(arena, Space::new) else { return };
    let law = country.law();
    let mut for_apps = ForApps::new(NAME, shared, rings, law, choices);
    let asked = Asked { law, choices };
    let air = &AppAir::new(&asked, &Ticking, space);
    let mut codes = Codes::default();
    let news = async {
        let mut room = AirRoom::Empty;
        loop {
            match air.next(&mut room).await {
                Next::Heard(news) => _ = black_box(news),
                Next::Pulses { part, count: _ } => air.gave(part, handed()),
            }
            match handed::<u8>() {
                0 => air.key_down(),
                1 => air.key_up(),
                2 => _ = black_box(air.leave()),
                _ => air.lock(handed()),
            }
        }
    };
    let key = MakersKey(shared);
    let runs = air.run(&mut for_apps, Files::new(desk.card()), &key, &mut codes);
    select3(ask(air.hand()), runs, news).await;
}

async fn cards(world: &'static World, card: &'static OwnDeskOfApp) {
    let World { shared, arena, .. } = *world;
    let Some(rings) = lasting(arena, || [const { [const { AtomicU32::new(0) }; 1024] }; 2]) else { return };
    let rings: &'static mut app_cards::Memory = rings;
    let Some(memory) = lasting(arena, handed::<Memory>) else { return };
    let cards = AppCards::new(Device::new(NAME, shared, card.0, rings), memory);
    let news = async {
        let mut room = CardsRoom::new();
        loop {
            black_box(cards.next(&mut room).await);
            black_box(cards.sending());
            match handed::<u8>() {
                0 => cards.leave(handed()),
                1 => cards.key_up(),
                _ => cards.lock(handed()),
            }
        }
    };
    select3(ask(cards.hand()), cards.keep(), news).await;
}

/// The desk of the app, for as long as the device is on.
pub struct OwnDeskOfApp(&'static dyn oxiflipper_ports::Card);

pub async fn nfc(world: &'static World, mut card: OwnDesk) {
    let World { shared, arena, random, .. } = *world;
    let Some(rings) = rings::<EDGES>(arena) else { return };
    let Some(held) = lasting(arena, Held::new) else { return };
    let desk = Desk::new();
    let worker = Worker::new(&desk, held, card.card(), &Ticking, random);
    let news = async {
        let mut room = NfcRoom::new();
        loop {
            black_box(desk.news(&mut room).await);
            match handed::<u8>() {
                0 => desk.leave(handed()),
                1 => desk.lock(handed()),
                2 => desk.take_away(handed()),
                3 => desk.give_back(),
                4 => desk.rests().await,
                _ => desk.lose(handed()),
            }
        }
    };
    select3(ask(desk.port()), app_nfc::serve(&desk, worker, &shared.bench, rings, random), news).await;
}

async fn wires(world: &'static World) {
    let wires = AppWires::new(NAME, world.shared, world.arena);
    let news = async {
        let mut room = WiresRoom::Empty;
        loop {
            black_box(wires.next(&mut room).await);
            if handed() {
                wires.key_up();
            } else {
                wires.lock(handed());
            }
        }
    };
    select3(ask(wires.hand()), wires.keep(), news).await;
}

impl CommandLine for Terminal {
    async fn session(&self, port: &mut Serial<'_>, guest: &crate::platform::cable::Guest<'_>) {
        crate::ports::bridge::CommandLine::session(self, port, guest).await;
    }
}

async fn computer(world: &'static World) {
    let World { arena, users, disk, reader, console, .. } = *world;
    let role = AppCableRole::new(users, arena, disk, reader, handed(), Terminal(console));
    let role = once!(AppCableRole<Terminal>, role);
    let desks = once!(Desks, Desks::new(arena));
    let leader = AppLeader::new(desks.leader());
    // The words of a script are the commands that this shell knows.
    let app = AppComputer::new(role.open(NAME), desks.terminal(handed()), desks.session(), leader);
    let news = async {
        let mut into = [0; NEWS];
        loop {
            black_box(poll_fn(|cx| app.poll_news(cx, &mut into).map(|news| core::ptr::from_ref(&news).addr())).await);
            match handed::<u8>() {
                0 => app.take_over(),
                1 => _ = black_box(app.in_the_way()),
                2 => _ = black_box(app.is_sending()),
                _ => app.leave(handed()),
            }
        }
    };
    // Whoever is at the computer, over the console or a session of the link.
    let others = async {
        let mut into = [0; 256];
        if let Some(session) = desks.session.look() {
            black_box((session.read(&mut into).await, session.write(handed()).await));
        }
        if let Some(leader) = desks.leader() {
            black_box(leader.ask(handed()).is_ok());
            black_box(leader.answer(|answer| answer.is_ok()).await);
        }
    };
    select3(ask(app.port()), news, others).await;
}

async fn bluetooth(world: &'static World) {
    let who = Who { device: handed(), folder: handed(), name: NAME, named: handed(), given: handed() };
    let mut app = app_bluetooth::open(world.roles, who);
    let mut answer = [0; 256];
    loop {
        black_box(poll_fn(|cx| app.poll_news(cx).map(|news| core::ptr::from_ref(&news).addr())).await);
        black_box(answer_bluetooth(&mut app, handed(), &mut Writer::new(&mut answer)).is_ok());
        match handed::<u8>() {
            0 => app.stop(handed()),
            1 => app.set_key(handed()),
            2 => app.set_locked(handed()),
            _ => app.leave(handed()),
        }
    }
}
