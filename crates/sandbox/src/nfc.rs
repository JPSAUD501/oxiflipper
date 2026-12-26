// SPDX-License-Identifier: GPL-3.0-only

//! The cards and readers of 13.56 MHz, for an app that nobody trusts.

use oxiflipper_calls::{NfcRequest, Wave, Writer};
use oxiflipper_kit::{
    Ban, Came, LONGEST_COMMAND, Layer, Nature, Refusal, Right, Rights,
    nfc::{Frame, Listen, Send, Step},
};

use crate::{
    cage::Cage,
    guest::{End, with_reply},
};

/// The driver of these, for one app. It is asked only for what the app has the right to and what can be done.
///
/// Whether a key began it is for who has the keys: what [`Sends`](Nature::Sends) begins only while the app hears of a key
/// whose action says so on its screen, and until then all that builds on it is refused with [`Ban::Key`]. The same one
/// refuses while the device is locked or something else has the part, and ends what goes on as Back is pressed, also in the
/// middle of a step.
#[expect(async_fn_in_trait, reason = "the device has one executor, so no future has to cross to another thread")]
pub trait Nfc {
    /// Begins or ends something, or gives what an app has ready. It is never one of the three that have a call of their own
    /// here.
    async fn act(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal>;

    /// [`NfcRequest::Exchange`].
    async fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal>;

    /// [`NfcRequest::Send`] and [`NfcRequest::Reset`]. The step is one that [is done](Came::is_done).
    async fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal>;
}

/// For an app without them.
pub struct NoNfc;

impl Nfc for NoNfc {
    async fn act(&mut self, _: NfcRequest<'_>) -> Result<(), Refusal> {
        Err(Refusal::NotPossible)
    }

    async fn exchange(&mut self, _: Layer, _: &[u8], _: &mut [u8]) -> Result<usize, Refusal> {
        Err(Refusal::NotPossible)
    }

    async fn step(&mut self, _: Step<'_>, _: &mut Frame) -> Result<Came, Refusal> {
        Err(Refusal::NotPossible)
    }
}

/// The driver, and what the app may do with it.
pub struct Cards<N> {
    nfc: N,
    may_listen: bool,
    may_send: bool,
}

impl Cards<NoNfc> {
    pub const NONE: Self = Self { nfc: NoNfc, may_listen: false, may_send: false };
}

impl<N: Nfc> Cards<N> {
    pub const fn new(nfc: N, named: Rights, given: Rights) -> Self {
        // To send, what counts is the key.
        let may_send = named.has(Right::Card);
        Self { nfc, may_listen: may_send && given.has(Right::Card), may_send }
    }

    /// Nothing is allowed any more.
    pub const fn close(&mut self) {
        (self.may_listen, self.may_send) = (false, false);
    }

    fn check(&self, request: &NfcRequest<'_>) -> Result<(), Refusal> {
        let is_let = match nature(request) {
            Nature::Sends => self.may_send,
            _ => self.may_listen,
        };
        if is_let { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Right(Right::Card))) }
    }

    /// Does this, and says how long the answer is that is on the desk now.
    pub async fn answer(&mut self, cage: &mut impl Cage, request: NfcRequest<'_>) -> Result<usize, End> {
        if let Err(refusal) = self.check(&request) {
            return Ok(refused(cage, refusal));
        }
        Ok(match request {
            NfcRequest::Exchange { layer, say, most } => self.exchange(cage, layer, say, most.into()).await,
            NfcRequest::Send { technology, frame: wave, gap, within, receive } => {
                let mut frame = Frame::new();
                wave.put_in(&mut frame);
                let listen = Listen { within, receive };
                self.step(cage, Step::Send(Send { technology, frame: &frame, gap, listen })).await
            }
            NfcRequest::Reset(time) => self.step(cage, Step::Reset(time)).await,
            request => match self.nfc.act(request).await {
                Ok(()) => done(cage, |_| {}),
                Err(refusal) => refused(cage, refusal),
            },
        })
    }

    async fn exchange(&mut self, cage: &mut impl Cage, layer: Layer, say: &[u8], most: usize) -> usize {
        let mut bytes = [0; LONGEST_COMMAND];
        let room = &mut bytes[..most.min(LONGEST_COMMAND)];
        let given = if say.len() > LONGEST_COMMAND {
            Err(Refusal::NotPossible)
        } else {
            self.nfc.exchange(layer, say, room).await
        };
        match given.and_then(|count| room.get(..count).ok_or(Refusal::Broken)) {
            Ok(bytes) => done(cage, |to| to.put(bytes)),
            Err(refusal) => refused(cage, refusal),
        }
    }

    async fn step(&mut self, cage: &mut impl Cage, step: Step<'_>) -> usize {
        if !Came::is_done(&step) {
            return refused(cage, Refusal::NotPossible);
        }
        let mut heard = Frame::new();
        match self.nfc.step(step, &mut heard).await {
            Ok(came @ (Came::Frame | Came::Collision { .. })) => match Wave::new(&heard) {
                Some(wave) => done(cage, |to| {
                    to.put(came);
                    to.put(wave);
                }),
                // More came than a frame can have.
                None => done(cage, |to| to.put(Came::Broken)),
            },
            Ok(came) => done(cage, |to| to.put(came)),
            Err(refusal) => refused(cage, refusal),
        }
    }
}

fn nature(request: &NfcRequest<'_>) -> Nature {
    match request {
        NfcRequest::Read(_) | NfcRequest::Save(_) | NfcRequest::WatchField => Nature::Listens,
        _ => Nature::Sends,
    }
}

fn done(cage: &mut impl Cage, more: impl FnOnce(&mut Writer<'_>)) -> usize {
    with_reply(cage, |to| {
        to.put(None::<Refusal>);
        more(to);
    })
}

fn refused(cage: &mut impl Cage, refusal: Refusal) -> usize {
    with_reply(cage, |to| to.put(Some(refusal)))
}
