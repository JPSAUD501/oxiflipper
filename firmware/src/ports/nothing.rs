// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_ports::{
    Bridge, BridgeNews, DoorNews, DoorReader, Ear, Emitter, Heard, HeardByte, Late, NoAnswer, Permit, SerialBridge,
    SerialEar, SerialLine, Taken, Wires,
    bench::{Air, Body, Cable, Coil, Field, Look, Panel, Plug, Reader, Refused, Rgb, Sample, Wave},
};
use oxiflipper_signal::{Carrier, Pulse};

/// The parts that a work does not use. It hears nothing, does nothing, and says no to all that can be refused.
#[derive(Clone, Copy)]
pub struct Nothing;

impl Body for Nothing {
    fn light(&mut self, _: Rgb) {}
    fn blink(&mut self, _: Rgb) {}
    fn display(&mut self, _: u8) {}
    fn motor(&mut self, _: bool) {}
    fn tone(&mut self, _: Option<(u16, u8)>) {}
    fn panel(&mut self, _: Panel) {}

    fn check(&mut self) -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    fn rest(&mut self) {}
}

impl Air for Nothing {
    fn listen(&mut self, _: &Wave) -> Result<u32, Refused> {
        Err(Refused::Unsupported)
    }

    fn send(&mut self, _: &Wave, _: &dyn Permit) -> Result<u32, Refused> {
        Err(Refused::Unsupported)
    }

    fn poll_end(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Refused>> {
        Poll::Ready(Err(Refused::Unsupported))
    }

    fn sample(&mut self) -> Sample {
        Sample::default()
    }

    fn poll_count(&mut self, _: &mut Context<'_>) -> Poll<u32> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}

impl Coil for Nothing {
    fn field(&mut self, _: Field, _: &dyn Permit) -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    fn poll_lost(&mut self, _: &mut Context<'_>) -> Poll<Refused> {
        Poll::Ready(Refused::Unsupported)
    }

    fn rest(&mut self) {}
}

impl Cable for Nothing {
    fn look(&self) -> Look {
        Look { role: None, has_cable: false, is_connected: false, is_seen: false, user: None }
    }

    fn set(&mut self, _: Plug) -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    fn check(&self) -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    fn rest(&mut self) {}
}

impl Reader for Nothing {
    fn insert(&mut self, _: &'static [u8], _: &dyn Permit) -> Result<(), Refused> {
        Err(Refused::Unsupported)
    }

    fn poll_command(&mut self, _: &mut Context<'_>, _: &mut [u8]) -> Poll<usize> {
        Poll::Pending
    }

    fn answer(&mut self, _: &[u8]) {}

    fn rest(&mut self) {}
}

impl Ear for Nothing {
    fn listen(&mut self, _: u32) {}

    fn poll_hear(&mut self, _: &mut Context<'_>, _: &mut [Pulse]) -> Poll<Heard> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}

impl Emitter for Nothing {
    fn start(&mut self, _: Carrier) {}

    fn poll_play(&mut self, _: &mut Context<'_>, _: &[Pulse]) -> Poll<Result<usize, Late>> {
        Poll::Ready(Err(Late))
    }

    fn poll_left(&mut self, _: &mut Context<'_>, _: u32) -> Poll<Result<(), Late>> {
        Poll::Ready(Err(Late))
    }

    fn rest(&mut self) {}
}

impl Wires for Nothing {
    fn take(&mut self, _: bool) -> Result<(), Taken> {
        Err(Taken::default())
    }

    fn poll_talk(&mut self, _: &mut Context<'_>, _: u8, _: &[u8], _: &mut [u8]) -> Poll<Result<(), NoAnswer>> {
        Poll::Ready(Err(NoAnswer::Nobody))
    }

    fn rest(&mut self) {}
}

impl SerialEar for Nothing {
    fn begin(&mut self, _: &SerialLine, _: bool) -> Result<(), Taken> {
        Err(Taken::default())
    }

    fn poll_hear(&mut self, _: &mut Context<'_>, _: &mut [u8]) -> Poll<HeardByte> {
        Poll::Pending
    }

    fn poll_send(&mut self, _: &mut Context<'_>, _: &[u8]) -> Poll<Result<usize, Taken>> {
        Poll::Pending
    }

    fn tell(&mut self, _: bool, _: bool) {}

    fn rest(&mut self) {}
}

impl DoorReader for Nothing {
    fn begin(&mut self, _: bool) -> Result<(), Taken> {
        Err(Taken::default())
    }

    fn poll_news(&mut self, _: &mut Context<'_>) -> Poll<DoorNews> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}

impl SerialBridge for Nothing {
    fn begin(&mut self, _: &Bridge, _: bool) -> Result<(), Taken> {
        Err(Taken::default())
    }

    fn poll_news(&mut self, _: &mut Context<'_>) -> Poll<BridgeNews> {
        Poll::Pending
    }

    fn poll_send(&mut self, _: &mut Context<'_>, _: &[u8]) -> Poll<usize> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}
