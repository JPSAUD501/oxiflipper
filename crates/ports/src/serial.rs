// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use crate::{Permit, Pin, Taken};

/// One of the two serial ports of the header.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Uart {
    /// It sends on pin 13 and hears on pin 14.
    First,
    /// It sends on pin 15 and hears on pin 16.
    Second,
}

/// How each byte is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct ByteFormat {
    /// From 6 to 9.
    pub bits: u8,
    pub parity: Parity,
    pub stop: StopBits,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Parity {
    None,
    Even,
    Odd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum StopBits {
    Half,
    One,
    OneAndHalf,
    Two,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct SerialLine {
    pub uart: Uart,
    /// In baud, from 100 to 4,000,000.
    pub speed: u32,
    pub format: ByteFormat,
    /// On pin 4, for a transceiver of RS-485: whether it sends while the pin is high.
    pub sends_high: Option<bool>,
    /// Where RTS and DTR go, for [`SerialEar::tell`]. Neither is pin 4 with [`sends_high`](Self::sends_high), nor one of the
    /// port's own.
    pub lines: Option<[Pin; 2]>,
    /// RTS and DTR are upside down.
    pub inverts: bool,
}

/// Listens to a serial output.
pub trait SerialEar {
    /// What has the pins makes room only when the person said so. It drives no pin until something is sent, but for the one
    /// that says who sends: that one says from here on that nobody does.
    fn begin(&mut self, line: &SerialLine, takes_over: bool) -> Result<(), Taken>;

    /// Gives what came since the last time, in its order.
    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<HeardByte>;

    /// Takes the bytes that go out next, at least one. Somebody can have taken the port away meanwhile, and that is said once,
    /// here or in [`HeardByte::Taken`].
    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<Result<usize, Taken>>;

    /// Raises or lowers RTS and DTR, where the [`SerialLine`] has pins for them. As on any adapter, one that is raised is low.
    /// Before the first time nobody drives them.
    fn tell(&mut self, rts: bool, dtr: bool);

    fn rest(&mut self);
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HeardByte {
    /// So many, at the start of the buffer. It is never zero.
    Bytes(usize),
    Broken(Broken),
    /// Something else has the port now. It hears again by itself once the port is free.
    Taken(Taken),
}

/// What went wrong on a serial line, where it did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Broken {
    /// No stop bit where one had to be.
    Frame,
    Noise,
    /// At least so many were not read in time.
    Missed(u32),
    Parity,
    /// Nothing went wrong: the line went quiet.
    Quiet,
}

/// Listens until it is dropped.
pub struct SerialListening<'p> {
    ear: &'p mut dyn SerialEar,
}

impl<'p> SerialListening<'p> {
    pub fn begin(ear: &'p mut dyn SerialEar, line: &SerialLine, takes_over: bool) -> Result<Self, Taken> {
        ear.begin(line, takes_over)?;
        Ok(Self { ear })
    }

    pub async fn hear(&mut self, into: &mut [u8]) -> HeardByte {
        poll_fn(|cx| self.ear.poll_hear(cx, into)).await
    }

    /// All of them, unless somebody takes the port away before.
    pub async fn send(&mut self, bytes: &[u8], _permit: &dyn Permit) -> Result<(), Taken> {
        let mut left = bytes;
        while !left.is_empty() {
            let count = poll_fn(|cx| self.ear.poll_send(cx, left)).await?;
            left = left.get(count..).unwrap_or_default();
        }
        Ok(())
    }

    /// As [`SerialEar::tell`]. A board that is reset with them needs each for a while, so the job waits in between.
    pub fn tell(&mut self, rts: bool, dtr: bool, _permit: &dyn Permit) {
        self.ear.tell(rts, dtr);
    }
}

impl Drop for SerialListening<'_> {
    fn drop(&mut self) {
        self.ear.rest();
    }
}

/// How the adapter from serial to USB works.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Bridge {
    pub uart: Uart,
    /// There is none while it is the one that the computer asks for.
    pub speed: Option<u32>,
    /// The same.
    pub format: Option<ByteFormat>,
    /// Where RTS and DTR go.
    pub lines: Option<[Pin; 2]>,
    /// RTS and DTR are upside down.
    pub inverts: bool,
    /// On pin 4, for a transceiver of RS-485: whether it sends while the pin is high.
    pub sends_high: Option<bool>,
    /// It comes beside the command line, and does not take its place.
    pub is_second: bool,
}

/// The adapter. Bytes go from one side to the other in the driver, and a job only hears how many.
pub trait SerialBridge {
    /// What has the pins or the cable makes room only when the person said so.
    fn begin(&mut self, how: &Bridge, takes_over: bool) -> Result<(), Taken>;

    /// Ready when something went through or the computer changed.
    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<BridgeNews>;

    /// Takes the bytes that go out to the pin next, at least one, between those of the computer. They count as what went
    /// there. While the pins rest it takes none.
    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize>;

    /// Gives the pins and the cable back.
    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BridgeNews {
    /// Since the last time.
    Passed(Passed),
    Computer(Computer),
}

/// In bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Passed {
    pub to_pin: u32,
    pub from_pin: u32,
    /// Those that the computer did not take in time.
    pub lost: u32,
}

/// The other end of the adapter.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Computer {
    #[default]
    Unplugged,
    /// No program opened the port yet.
    Closed,
    /// The speed that the program asks for.
    Open(u32),
}

/// Is an adapter until it is dropped.
pub struct Bridging<'p> {
    bridge: &'p mut dyn SerialBridge,
    _permit: &'p dyn Permit,
}

impl<'p> Bridging<'p> {
    pub fn begin(
        bridge: &'p mut dyn SerialBridge,
        how: &Bridge,
        takes_over: bool,
        permit: &'p dyn Permit,
    ) -> Result<Self, Taken> {
        bridge.begin(how, takes_over)?;
        Ok(Self { bridge, _permit: permit })
    }

    pub fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<BridgeNews> {
        self.bridge.poll_news(cx)
    }

    /// See [`SerialBridge::poll_send`].
    pub fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        self.bridge.poll_send(cx, bytes)
    }
}

impl Drop for Bridging<'_> {
    fn drop(&mut self) {
        self.bridge.rest();
    }
}
