// SPDX-License-Identifier: GPL-3.0-only

//! The apps: the host of `src/platform/app.rs`, with what comes for it in `seldom.rs`.

use core::hint::black_box;

use embassy_executor::Spawner;
use oxiflipper_app_cable::NEWS;

use crate::{
    arena::Arena,
    cage::Seat,
    handed,
    header::{one_wire, spy},
    kept::Kept,
    people::World,
    platform::{
        self,
        app::{Around, Host, Locks},
        seldom::Seldom,
    },
    ports::{
        app_cable::{Desks, Roles},
        app_secrets::{self, AppSecrets},
        clock::Ticking,
        pins,
    },
};

macro_rules! once {
    ($what:ty, $made:expr) => {
        &*defmt::unwrap!(cortex_m::singleton!(: $what = $made))
    };
}

/// Starts what an app needs.
#[inline(never)]
pub fn start(tasks: Spawner, world: &'static World) {
    one_wire::stays();
    spy::stays();
    pins::stays();
    let World { arena, shared, store, random, keys, at_cable, .. } = *world;
    let secrets = once!(AppSecrets, AppSecrets::new(store, random));
    tasks.spawn(defmt::unwrap!(app_secrets::run(secrets)));
    // Each is made a `dyn` here and not in a piece, because its table stays with who made it.
    let roles = Roles {
        controls: &at_cable.app_controls.role,
        ports: &at_cable.app_ports.role,
        class: &at_cable.app_class.role,
        card: &at_cable.app_card.role,
        disk: &at_cable.disk.role,
    };
    let desks = once!(Desks, Desks::new(arena));
    let seldom = Seldom { world, roles, desks };
    let around = Around { likes: handed(), battery: handed(), did: handed(), serial: handed(), seldom };
    let locks = Locks { secrets, slots: oxiflipper_ports::Keys::new(keys) };
    let host = once!(Host, Host::new(arena, shared, handed::<Seat>(), around, locks));
    let secret = defmt::unwrap!(secrets.list_key().ok());
    black_box(platform::app::start(tasks, host, handed(), &Ticking, store, secret));
    tasks.spawn(defmt::unwrap!(others(arena, desks)));
}

/// Whoever is at the computer, over the console or a session of the link. What a session says comes into the block that the
/// link has for it, so there is no room for that here.
#[embassy_executor::task]
async fn others(arena: &'static Arena, desks: &'static Desks) {
    if let Some(session) = desks.session.look()
        && let Some(mut into) = Kept::new(arena, || [0; NEWS])
    {
        black_box((session.read(&mut *into).await, session.write(handed()).await));
    }
    if let Some(leader) = desks.leader() {
        black_box(leader.ask(handed()).is_ok());
        black_box(leader.answer(|answer| answer.is_ok()).await);
    }
}
