// SPDX-License-Identifier: GPL-3.0-only

//! The pins for an iButton as a contact.

#![expect(dead_code, reason = "no job has a key yet")]

use core::{
    convert::Infallible,
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_time::{Duration, with_timeout};
use oxiflipper_edges::Slot;
use oxiflipper_ports::{Answering, Contact, Ear, Fault, Heard, Late, Permit, contact::Pull};
use oxiflipper_signal::Pulse;

use crate::{
    header::five_volts::{Feed, fault},
    signals::{
        self,
        ibutton::{self, Host, Talker, Wire},
    },
};

/// It does one of the four at a time, and each begins by ending the one before.
///
/// While it asks keys, pin 1 has 5 V, as upstream has it: there are keys that cannot be read or written without. They go
/// off when this is dropped, unless somebody else wants them, and before it is a key itself.
pub struct IButton<'b> {
    // Both are gone before what they are made of.
    host: Option<Host<'b>>,
    talker: Option<Talker<'b>>,
    feed: Option<Feed>,
    wire: Wire<'b>,
    ear: signals::Ear<'b>,
}

/// How long to wait for the 5 V. If they do not come, whatever the reason, it goes on: most keys need none.
const FED_WITHIN: Duration = Duration::from_millis(500);

impl<'b> IButton<'b> {
    /// `ear` is for the keys that talk by themselves, and its DMA is for all of it. The places in its rings are how many
    /// edges of such a key fit while nobody comes. They have one every 62 us, so to hear them 64 places last for 4 ms, and
    /// a key that the device is itself is cut off when a picture takes longer than that to draw. 512 last for 30 ms.
    pub fn new(wire: Wire<'b>, ear: signals::Ear<'b>) -> Self {
        Self { host: None, talker: None, feed: None, wire, ear }
    }

    async fn feed(&mut self) {
        if self.feed.is_some() {
            return;
        }
        let feed = self.feed.insert(Feed::new());
        let is_there = |cx: &mut Context<'_>| {
            if feed.is_there(Some(cx.waker())) { Poll::Ready(()) } else { Poll::Pending }
        };
        let _ = with_timeout(FED_WITHIN, poll_fn(is_there)).await;
    }

    fn end(&mut self) {
        (self.host, self.talker) = (None, None);
    }
}

impl Contact for IButton<'_> {
    async fn pull(&mut self, pull: Pull) -> bool {
        self.talker = None;
        self.feed().await;
        let Self { host, wire, ear, .. } = self;
        let host = host.get_or_insert_with(|| {
            let alarm: *mut _ = wire.alarm;
            // SAFETY: only what is made here has any of them. It is dropped before anything else here uses one, and before
            // this is, so nobody else has them meanwhile.
            unsafe {
                Host::new(
                    wire.contact.clone_unchecked(),
                    wire.timer.clone_unchecked(),
                    &mut *alarm,
                    ear.dma.clone_unchecked(),
                )
            }
        });
        let Pull { low, look, rest } = pull;
        host.slot(Slot { low, look, rest }).await
    }

    async fn be(&mut self, _permit: &dyn Permit, key: &mut (dyn Answering + Send)) -> Infallible {
        self.end();
        self.feed = None;
        ibutton::be_key(self.wire.reborrow(), key).await
    }

    async fn talk(&mut self, _permit: &dyn Permit, mut pulses: &mut dyn Iterator<Item = Pulse>) -> Result<(), Late> {
        self.end();
        self.feed = None;
        let Wire { contact, timer, pull, .. } = self.wire.reborrow();
        ibutton::talk(timer, self.ear.dma.reborrow(), contact, pull, &mut pulses).await.map_err(|_| Late)
    }

    fn ear(&mut self) -> &mut dyn Ear {
        self
    }

    fn fault(&self) -> Option<Fault> {
        self.feed.as_ref()?.look(None).map(fault)
    }
}

impl Ear for IButton<'_> {
    fn listen(&mut self, silence: u32) {
        self.end();
        // SAFETY: as with the host.
        let (ear, contact, pull) = unsafe {
            (self.ear.clone_unchecked(), self.wire.contact.clone_unchecked(), self.wire.pull.clone_unchecked())
        };
        self.talker = Some(Talker::new(ear, contact, pull, silence));
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        self.talker.as_mut().map_or(Poll::Pending, |talker| talker.poll_hear(cx, into))
    }

    fn rest(&mut self) {
        self.talker = None;
    }
}
