// SPDX-License-Identifier: GPL-3.0-only

//! Texts between devices on one frequency, as `subghz chat` of Momentum sends them, so that both understand each other.
//!
//! A text is bytes in a row, in packets of up to 60 that have nothing in them that is not of the text. Nobody answers that
//! a packet came, and none is sent twice, because Momentum would show both. Nothing is secret, and a name is whatever its
//! sender says.
//!
//! A [`Chat`] stands between the job that has the radio, which is in [`Chat::run`], and the command, which calls the
//! others. Only what somebody gives to [`Chat::say`] is ever sent.

#![no_std]
#![forbid(unsafe_code)]

mod ring;

use core::{
    cell::{Cell, RefCell},
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use oxiflipper_design::Signal;
use oxiflipper_ports::{
    Antenna, Barred, Clock, Copies, Exchange, LONGEST_PACKET, Limits, Packet, Packets, Permit, Person, RadioGone, Stop,
    Tuning, Unheard, Untuned, WakerSlot,
};

use ring::Ring;

/// The most that Momentum sends in one packet.
const PIECE: usize = 60;
const _: () = assert!(PIECE <= LONGEST_PACKET);
/// In milliseconds, as the others. After each packet it listens for so long, or two that say much at once would hear
/// nothing of each other.
const LISTENS: u64 = 20;
/// Whoever sent a packet needs a moment until they hear one.
const TURNS: u64 = 5;
/// A packet that is on its way in is over by then. If not, it was none.
const PATIENCE: u64 = 100;
const LOOK_AGAIN: u64 = 2;
/// After so much silence it is a new message, and not more of the last one.
const SILENCE: u64 = 500;

/// GFSK at 9.99 kBaud with 19 kHz to each side, the sync word 46 4C, a length and a checksum. It is what Momentum sets for
/// its chat, as registers and their values, and then the power.
pub const REGISTERS: [u8; 42] = [
    0x02, 0x06, 0x03, 0x47, 0x04, 0x46, 0x05, 0x4C, 0x08, 0x05, 0x0B, 0x06, 0x10, 0xC8, 0x11, 0x93, 0x12, 0x12, 0x15,
    0x34, 0x18, 0x18, 0x19, 0x16, 0x1B, 0x43, 0x1C, 0x40, 0x1D, 0x91, 0x20, 0xFB, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0,
];

/// One conversation. It is over when [`Chat::run`] ends, and the next one is a new value, or this one after
/// [`Chat::renew`].
pub struct Chat {
    state: Cell<State>,
    said: RefCell<Ring<512>>,
    heard: RefCell<Ring<1024>>,
    trouble: Cell<Option<Trouble>>,
    /// The job waits for something to say, or for the end.
    job: WakerSlot,
    /// The command waits for the start, or for the end.
    command: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    New,
    On,
    /// What was said still goes out.
    Leaving,
    Over,
}

/// What the person has to know, because otherwise they would think that others got it, or that nobody spoke.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// It may not send there now, so what was said did not go out.
    Barred(Barred),
    /// Others said more than anybody read, and some of it is lost.
    Lost,
    /// The radio does not answer any more, and the chat is over.
    Gone,
}

/// What the job has besides the radio.
pub struct Around<'a, P> {
    pub clock: &'a dyn Clock,
    /// Hears of each new message.
    pub person: &'a dyn Person,
    /// Of the one who typed the command.
    pub permit: &'a P,
    /// What the person lets it do.
    pub limits: Limits,
    /// Ends it at once, also in the middle of a packet.
    pub stop: &'a Stop,
}

enum Next {
    Heard(Packet),
    Say,
    Leave,
}

impl Chat {
    pub const fn new() -> Self {
        Self {
            state: Cell::new(State::New),
            said: RefCell::new(Ring::new()),
            heard: RefCell::new(Ring::new()),
            trouble: Cell::new(None),
            job: WakerSlot::new(),
            command: WakerSlot::new(),
        }
    }

    /// Makes it a new one, with nothing of the last. Nobody runs it then.
    pub fn renew(&self) {
        self.said.borrow_mut().clear();
        self.heard.borrow_mut().clear();
        self.trouble.set(None);
        self.state.set(State::New);
    }

    /// Has the radio until somebody leaves or stops it, or the radio is gone. Dropped anywhere, it is over too.
    pub async fn run(
        &self,
        radio: &mut dyn Packets,
        hertz: u32,
        from: Antenna,
        around: Around<'_, impl Permit>,
    ) -> Result<(), Untuned> {
        struct Running<'c>(&'c Chat);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.become_(State::Over);
            }
        }

        let _running = Running(self);
        if self.state.get() != State::New {
            return Ok(());
        }
        let exchange = Exchange::new(
            radio,
            Tuning { hertz, registers: &REGISTERS, from, is_isolated: false, copies: Copies::default() },
        )?;
        self.become_(State::On);
        if let Ok(Err(RadioGone)) = around.stop.race(|| self.talk(exchange, &around)).await {
            self.trouble.set(Some(Trouble::Gone));
        }
        Ok(())
    }

    async fn talk(&self, mut exchange: Exchange<'_>, around: &Around<'_, impl Permit>) -> Result<(), RadioGone> {
        let Around { clock, person, permit, limits, stop } = *around;
        let mut packet = [0; LONGEST_PACKET];
        let mut last_heard = None;
        let mut says_from = 0;
        let mut patience = None;
        loop {
            match self.next(&mut exchange, &mut packet, clock, says_from).await? {
                Next::Leave => return Ok(()),
                Next::Heard(Packet { length, .. }) => {
                    patience = None;
                    let now = clock.now();
                    says_from = says_from.max(now + TURNS);
                    if last_heard.replace(now).is_none_or(|last| now - last > SILENCE) {
                        person.signal(Signal::Done);
                    }
                    if !self.heard.borrow_mut().push(&packet[..length]) {
                        self.trouble.set(Some(Trouble::Lost));
                    }
                }
                Next::Say => {
                    let now = clock.now();
                    if now < *patience.get_or_insert(now + PATIENCE) && exchange.is_hearing() {
                        says_from = now + LOOK_AGAIN;
                        continue;
                    }
                    patience = None;
                    let mut piece = [0; PIECE];
                    let length = self.said.borrow().copy(&mut piece);
                    match exchange.send(&piece[..length], limits, permit, stop).await {
                        Ok(()) => self.said.borrow_mut().skip(length),
                        Err(Unheard::Barred(why)) => {
                            // Later it would be out of place, and nobody would expect it.
                            self.said.borrow_mut().clear();
                            self.trouble.set(Some(Trouble::Barred(why)));
                        }
                        // The race around this ends it.
                        Err(Unheard::Stopped) => return Ok(()),
                        Err(Unheard::Gone | Unheard::Length) => return Err(RadioGone),
                    }
                    says_from = clock.now() + LISTENS;
                }
            }
        }
    }

    async fn next(
        &self,
        exchange: &mut Exchange<'_>,
        into: &mut [u8; LONGEST_PACKET],
        clock: &dyn Clock,
        says_from: u64,
    ) -> Result<Next, RadioGone> {
        let mut heard = pin!(exchange.hear(into));
        poll_fn(|cx| {
            if let Poll::Ready(packet) = heard.as_mut().poll(cx) {
                return Poll::Ready(packet.map(Next::Heard));
            }
            self.job.register(cx.waker());
            if self.said.borrow().is_empty() {
                return if self.state.get() == State::Leaving { Poll::Ready(Ok(Next::Leave)) } else { Poll::Pending };
            }
            clock.poll_until(cx, says_from).map(|()| Ok(Next::Say))
        })
        .await
    }

    fn become_(&self, state: State) {
        self.state.set(state);
        self.command.wake();
        self.job.wake();
    }

    /// Waits until the radio listens, and says whether it does.
    pub async fn starts(&self) -> bool {
        self.wait(|state| state != State::New).await;
        self.state.get() != State::Over
    }

    /// Takes all of a text to send, or says false when it has no room for it yet. A chat that is over takes everything and
    /// says that it is [`Gone`](Trouble::Gone), so that nobody waits for it.
    pub fn say(&self, text: &[u8]) -> bool {
        if self.state.get() == State::Over {
            self.trouble.set(Some(Trouble::Gone));
            return true;
        }
        let is_taken = self.said.borrow_mut().push(text);
        self.job.wake();
        is_taken
    }

    /// Gives what others said since the last time, as much as there is room for.
    pub fn hear(&self, into: &mut [u8]) -> usize {
        let mut heard = self.heard.borrow_mut();
        let length = heard.copy(into);
        heard.skip(length);
        length
    }

    /// The last thing that went wrong, once.
    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble.take()
    }

    /// Ends the chat, and waits until all that was said is out, which is less than a second.
    pub async fn leave(&self) {
        match self.state.get() {
            // Nobody may ever run it.
            State::New => self.become_(State::Over),
            State::Over => {}
            State::On | State::Leaving => {
                self.become_(State::Leaving);
                self.wait(|state| state == State::Over).await;
            }
        }
    }

    async fn wait(&self, is_it: impl Fn(State) -> bool) {
        poll_fn(|cx| {
            self.command.register(cx.waker());
            if is_it(self.state.get()) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}

impl Default for Chat {
    fn default() -> Self {
        Self::new()
    }
}
