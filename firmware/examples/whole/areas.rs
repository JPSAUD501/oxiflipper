// SPDX-License-Identifier: GPL-3.0-only

//! As `src/areas.rs`, with what the finished firmware has of it.

pub use oxiflipper_catalog::Areas;
use oxiflipper_catalog::System;
use oxiflipper_design::Key;
use oxiflipper_ui::Shapes;

use crate::{
    header::serial::Which,
    rooms::{Erased, Rooms},
};

#[cfg(not(feature = "apps"))]
pub use alone::{App, Over, over, system};
#[cfg(feature = "apps")]
pub use over::{App, Over, over, system};

/// The areas of the device, with the app that is open over them.
#[cfg(feature = "apps")]
mod over {
    use oxiflipper_sandbox::{Beside, Game, catch_up};
    use oxiflipper_ui::Shell;

    use super::{Key, Rooms, System};
    use crate::{handed, platform::app::Host};

    pub type App = Beside<System<Rooms>, &'static Host>;

    /// `src/start.rs` makes the shell before any task, so before `apps.rs` has the host.
    pub fn over(system: System<Rooms>) -> App {
        Beside::new(system, handed())
    }

    pub const fn system(app: &App) -> &System<Rooms> {
        app.system()
    }

    /// Between the shell and the app, for whoever has the shell.
    pub struct Over {
        host: &'static Host,
        game: Game,
    }

    impl Over {
        pub fn new() -> Self {
            Self { host: handed(), game: Game::default() }
        }

        /// Comes back when the app did something, for [`Over::catch_up`].
        pub async fn did(&self) {
            self.host.did().await;
        }

        pub fn catch_up(&self, shell: &mut Shell<App>) {
            catch_up(shell);
        }

        pub fn down(&mut self, shell: &mut Shell<App>, key: Key, now: u32) {
            self.game.down(shell, key, now);
        }

        pub fn up(&mut self, shell: &mut Shell<App>, key: Key, now: u32) {
            self.game.up(shell, key, now);
        }

        pub fn tick(&mut self, shell: &mut Shell<App>, now: u32) {
            self.game.tick(shell, now);
        }
    }
}

/// The same with nothing over them, to weigh the apps.
#[cfg(not(feature = "apps"))]
mod alone {
    use core::future::pending;

    use oxiflipper_ui::Shell;

    use super::{Key, Rooms, System};

    pub type App = System<Rooms>;

    pub const fn over(system: System<Rooms>) -> App {
        system
    }

    pub const fn system(app: &App) -> &System<Rooms> {
        app
    }

    pub struct Over;

    impl Over {
        pub const fn new() -> Self {
            Self
        }

        pub async fn did(&self) {
            pending().await
        }

        pub const fn catch_up(&self, _: &mut Shell<App>) {}

        pub fn down(&mut self, shell: &mut Shell<App>, key: Key, now: u32) {
            shell.down(key, now);
        }

        pub fn up(&mut self, shell: &mut Shell<App>, key: Key, now: u32) {
            shell.up(key, now);
        }

        pub fn tick(&mut self, shell: &mut Shell<App>, now: u32) {
            shell.tick(now);
        }
    }
}

/// What the works of an area keep, in the room of that area.
pub type Held = Erased<()>;

pub const FACTS: usize = Shapes::FACTS;
pub const SIDES: usize = 4;

pub type Running<'f> = oxiflipper_foreman::Running<'f, Areas, Rooms, FACTS>;

pub fn waits_for_modules_on(app: &App) -> Option<Which> {
    oxiflipper_catalog::waits_for_modules_on(system(app)).map(Which::from)
}
