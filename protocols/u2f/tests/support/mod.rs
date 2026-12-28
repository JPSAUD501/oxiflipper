// SPDX-License-Identifier: GPL-3.0-only

//! A card that is only memory, for a key whose chip is that of `oxiflipper-pretend`.

// Each test takes from here what it needs.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_u2f::{Card, File};

/// Nothing here ever waits.
pub fn run<T>(work: impl Future<Output = T>) -> T {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("nothing here waits"),
    }
}

/// A packet as hex, without the zeros that fill it up.
pub fn short(packet: &[u8]) -> String {
    let end = packet.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
    packet[..end].iter().map(|byte| format!("{byte:02X}")).collect()
}

/// The packet that was written so.
pub fn long(text: &str) -> [u8; 64] {
    let mut packet = [0; 64];
    for (byte, digits) in packet.iter_mut().zip(text.as_bytes().chunks(2)) {
        let digits = str::from_utf8(digits).expect("it is hex");
        *byte = u8::from_str_radix(digits, 16).expect("it is hex");
    }
    packet
}

#[derive(Clone, Default, Debug)]
pub struct Files {
    pub files: BTreeMap<&'static str, Vec<u8>>,
    /// How many times it can still be written. After that, the power is gone.
    pub writes_left: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

impl Files {
    pub fn with(mut self, file: File, text: &[u8]) -> Self {
        self.files.insert(file.path(), text.to_vec());
        self
    }

    pub fn text(&self, file: File) -> &str {
        str::from_utf8(&self.files[file.path()]).expect("it is text")
    }

    fn has_power(&self) -> Result<(), Gone> {
        if self.writes_left == Some(0) { Err(Gone) } else { Ok(()) }
    }

    fn write(&mut self) -> Result<(), Gone> {
        self.has_power()?;
        self.writes_left = self.writes_left.map(|left| left - 1);
        Ok(())
    }
}

impl Card for Files {
    type Fault = Gone;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Gone> {
        self.has_power()?;
        let Some(bytes) = self.files.get(file.path()) else { return Ok(None) };
        let fits = bytes.len().min(into.len());
        into[..fits].copy_from_slice(&bytes[..fits]);
        Ok(Some(bytes.len()))
    }

    /// The last write before the power goes is on the card, and nobody hears that it is.
    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Gone> {
        self.write()?;
        self.files.insert(file.path(), text.to_vec());
        self.has_power()
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Gone> {
        self.write()?;
        self.files.remove(file.path());
        self.has_power()
    }
}
