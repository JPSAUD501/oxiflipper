// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use crate::{Permit, Taken};

/// I2C on the header, at 100 kHz: data on pin 15 and clock on pin 16.
pub trait Wires {
    /// What has the pins makes room only when the person said so.
    fn take(&mut self, takes_over: bool) -> Result<(), Taken>;

    /// Calls a chip, gives it some bytes, and then reads as many as there is room for. With neither it only sees whether
    /// the chip is there. It is called with the same things until it is ready, or has to [rest](Self::rest) before others.
    fn poll_talk(
        &mut self,
        cx: &mut Context<'_>,
        address: u8,
        gives: &[u8],
        into: &mut [u8],
    ) -> Poll<Result<(), NoAnswer>>;

    /// Stops where it is, leaves the wires free and lets go of the pins.
    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoAnswer {
    /// No chip has this address, or it does not take what it was given.
    Nobody,
    /// Data or clock never goes up, so nothing can be said on them.
    LinesLow,
}

/// The two wires, until this is dropped.
pub struct Bus<'p> {
    wires: &'p mut dyn Wires,
    /// A talk began and is not over. When there is another one then, somebody dropped it halfway.
    is_talking: bool,
}

impl<'p> Bus<'p> {
    pub fn take(wires: &'p mut dyn Wires, takes_over: bool) -> Result<Self, Taken> {
        wires.take(takes_over)?;
        Ok(Self { wires, is_talking: false })
    }

    async fn talk(&mut self, address: u8, gives: &[u8], into: &mut [u8]) -> Result<(), NoAnswer> {
        if core::mem::replace(&mut self.is_talking, true) {
            self.wires.rest();
            self.wires.take(false).map_err(|_| NoAnswer::Nobody)?;
        }
        let done = poll_fn(|cx| self.wires.poll_talk(cx, address, gives, into)).await;
        self.is_talking = false;
        done
    }

    pub async fn is_there(&mut self, address: u8) -> Result<bool, NoAnswer> {
        match self.talk(address, &[], &mut []).await {
            Ok(()) => Ok(true),
            Err(NoAnswer::Nobody) => Ok(false),
            Err(NoAnswer::LinesLow) => Err(NoAnswer::LinesLow),
        }
    }

    /// Reads from a register, whose number is given as the chip wants it. Without one it reads from where the chip is.
    pub async fn read(&mut self, address: u8, register: &[u8], into: &mut [u8]) -> Result<(), NoAnswer> {
        self.talk(address, register, into).await
    }

    pub async fn write(&mut self, address: u8, bytes: &[u8], _permit: &dyn Permit) -> Result<(), NoAnswer> {
        self.talk(address, bytes, &mut []).await
    }
}

impl Drop for Bus<'_> {
    fn drop(&mut self) {
        self.wires.rest();
    }
}
