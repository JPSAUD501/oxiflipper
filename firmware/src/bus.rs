// SPDX-License-Identifier: GPL-3.0-only

//! The I2C bus inside the device, with the light, the charger and the gauge on it. Each has a task of its own, and they
//! take turns for one transfer at a time, so that none waits while another thinks.

use embassy_stm32::{
    i2c::{Error, I2c, Master},
    mode::Async,
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};

pub struct Bus(Mutex<NoopRawMutex, I2c<'static, Async, Master>>);

impl Bus {
    pub fn new(i2c: I2c<'static, Async, Master>) -> Self {
        Self(Mutex::new(i2c))
    }

    /// A register, and what goes there.
    pub async fn write(&self, address: u8, bytes: &[u8]) -> Result<(), Error> {
        self.0.lock().await.write(address, bytes).await
    }

    pub async fn read<const LENGTH: usize>(&self, address: u8, register: u8) -> Result<[u8; LENGTH], Error> {
        let mut bytes = [0; LENGTH];
        self.0.lock().await.write_read(address, &[register], &mut bytes).await?;
        Ok(bytes)
    }
}
