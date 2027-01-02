// SPDX-License-Identifier: GPL-3.0-only

//! The secret that each app gets a key of its own from. It is made at the first start, and lies in the memory inside the
//! device until the person deletes everything. The keys inside the chip, for an app that has files from Momentum, come
//! from [`cipher`](super::cipher).

use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Timer};
use oxiflipper_kit::NoKey;
use oxiflipper_ports::{Random, Unkept};
use oxiflipper_sandbox::{Allowed, Kept, Secret, Vault, make_secret, own_key};

use super::store::{Found, Store, table::APP_SECRET, when};
use crate::crash;

/// The random numbers are there a moment after the start. A starting point.
const AGAIN_AFTER: Duration = Duration::from_millis(500);

/// It is made in a task, for tasks of the same executor.
pub struct AppSecrets {
    store: &'static Store,
    random: &'static dyn Random,
    /// An app asked for a key and got none.
    wanted: Signal<NoopRawMutex, ()>,
}

impl AppSecrets {
    pub const fn new(store: &'static Store, random: &'static dyn Random) -> Self {
        Self { store, random, wanted: Signal::new() }
    }

    /// Answers [`Device::own_key`](oxiflipper_kit::Device::own_key) for this app.
    pub fn own_key(&self, app: &Allowed) -> Result<[u8; 32], NoKey> {
        let key = crash::without_registers(|| own_key(self, app));
        if key.is_err() {
            self.wanted.signal(());
        }
        key
    }

    /// See [`Secret::list_key`].
    pub fn list_key(&self) -> Result<[u8; 32], NoKey> {
        crash::without_registers(|| match self.look() {
            Kept::Safe(secret) => Ok(secret.list_key()),
            Kept::Nothing | Kept::Later => Err(NoKey::Silent),
        })
    }
}

impl Vault for AppSecrets {
    fn look(&self) -> Kept {
        match self.store.look_for(&APP_SECRET) {
            Found::Nothing => Kept::Nothing,
            Found::Waits => Kept::Later,
            Found::Written => {
                let mut bytes = [0; Secret::LENGTH];
                let length = self.store.read(&APP_SECRET, &mut bytes).unwrap_or_default();
                // What a later firmware wrote there is not for this one to replace.
                Secret::take(&mut bytes[..length]).map_or(Kept::Later, Kept::Safe)
            }
        }
    }

    fn keep(&self, secret: &[u8; Secret::LENGTH]) -> Result<(), Unkept> {
        self.store.keep(&APP_SECRET, secret).map_err(when)
    }
}

/// Makes the secret when there is none: at the first start, and for the first app after the person deleted everything.
#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(secrets: &'static AppSecrets) -> ! {
    loop {
        match crash::without_registers(|| make_secret(secrets, secrets.random)) {
            Ok(()) => secrets.wanted.wait().await,
            Err(_) => _ = select(Timer::after(AGAIN_AFTER), secrets.wanted.wait()).await,
        }
    }
}
