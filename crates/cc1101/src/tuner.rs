// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Airtime, Board, Direct, Failed, Frequency, LONGEST_PACKET, Packets, Path, Payload, Preset, Radio, Received,
    Receiving, Rules, Sending, Strength, Trouble, Tuned,
};

/// Where a chip is tuned, and how it listens and sends there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Station<M> {
    pub preset: Preset<M>,
    pub frequency: Frequency,
    /// As [`Tuned::isolate`].
    pub isolated: bool,
}

impl<M> Station<M> {
    pub const fn new(preset: Preset<M>, frequency: Frequency) -> Self {
        Self { preset, frequency, isolated: false }
    }
}

/// The chip for whoever is asked for one thing after another, in any order. Each call goes there from whatever the chip
/// was doing, in as few steps as that takes: another frequency alone costs a millisecond, and another preset two.
///
/// When a step fails, or the chip does not do any more what it was told, it goes to rest, and the next call starts from
/// nothing. So a module that was pulled out and put back needs nobody who knows about it.
///
/// Signals and packets each have a tuner of their own, and [`Tuner::lend`] moves the chip between the two.
pub struct Tuner<'a, B: Board, M> {
    /// `None` while another tuner has the chip, and in the middle of a step.
    doing: Option<Doing<'a, B, M>>,
    /// What the chip has while it does not rest.
    preset: Option<Preset<M>>,
    path: Option<Path>,
}

enum Doing<'a, B: Board, M> {
    Resting(Radio<B>),
    Silent(Tuned<B, M>),
    Listening(Receiving<B, M>),
    Sending(Sending<'a, B, M>),
}

impl<B: Board, M> Doing<'_, B, M> {
    /// Any but a chip that rests, which it says as it is.
    fn silent(self) -> Result<Tuned<B, M>, Failed<B>> {
        match self {
            Self::Resting(radio) => Err(Failed { trouble: Trouble::Stuck, radio }),
            Self::Silent(tuned) => Ok(tuned),
            Self::Listening(receiving) => receiving.stop(),
            Self::Sending(sending) => sending.stop(),
        }
    }

    fn off(self) -> Radio<B> {
        match self {
            Self::Resting(radio) => radio,
            Self::Silent(tuned) => tuned.off(),
            Self::Listening(receiving) => receiving.off(),
            Self::Sending(sending) => sending.off(),
        }
    }
}

impl<'a, B: Board, M: Copy + PartialEq> Tuner<'a, B, M> {
    pub const fn new(radio: Radio<B>) -> Self {
        Self { doing: Some(Doing::Resting(radio)), preset: None, path: None }
    }

    /// One that has no chip yet.
    pub const fn empty() -> Self {
        Self { doing: None, preset: None, path: None }
    }

    /// Stops whatever the chip does, and gives it to the other one, if this one has it.
    pub fn lend<N>(&mut self, other: &mut Tuner<'a, B, N>) {
        if let Some(doing) = self.doing.take() {
            other.doing = Some(Doing::Resting(doing.off()));
        }
    }

    /// As [`Tuned::through`], from the next [`tune`](Self::tune) on.
    pub fn through(&mut self, path: Option<Path>) {
        self.path = path;
    }

    /// The one that this station is heard over. None is the one of its frequency.
    fn path_to(&self, to: &Station<M>) -> Option<Path> {
        if to.isolated { Some(Path::Isolated) } else { self.path }
    }

    /// Goes there and is silent. The chip is asked whether it got there, also when it was there already.
    pub fn tune(&mut self, to: &Station<M>) -> Result<(), Trouble> {
        let path = self.path_to(to);
        let has_preset = self.preset.replace(to.preset) == Some(to.preset);
        self.step(|doing| {
            let radio = match doing.silent() {
                Ok(tuned) if has_preset => match tuned.retune(to.frequency) {
                    Ok(tuned) => return Ok(Doing::Silent(tuned.through(path))),
                    // One that forgot what it knew may take it all again.
                    Err(failed) => failed.radio,
                },
                Ok(tuned) => tuned.off(),
                Err(failed) => failed.radio,
            };
            radio.tune(&to.preset, to.frequency).map(|tuned| Doing::Silent(tuned.through(path)))
        })
    }

    /// Listens there, or goes on with it.
    pub fn listen(&mut self, to: &Station<M>) -> Result<(), Trouble> {
        if let Some(Doing::Listening(receiving)) = &self.doing
            && self.preset == Some(to.preset)
            && receiving.frequency() == to.frequency
            && receiving.path() == self.path_to(to)
        {
            return Ok(());
        }
        self.start(to, |tuned| tuned.receive().map(Doing::Listening))
    }

    /// Back to silence where it is. A chip that rests goes on with that.
    pub fn stop(&mut self) -> Result<(), Trouble> {
        self.step(|doing| {
            Ok(match doing {
                Doing::Resting(_) => doing,
                _ => Doing::Silent(doing.silent()?),
            })
        })
    }

    /// Stops whatever it does, and puts the chip to sleep.
    pub fn rest(&mut self) {
        self.doing = self.doing.take().map(|doing| Doing::Resting(doing.off()));
    }

    fn start(
        &mut self,
        to: &Station<M>,
        start: impl FnOnce(Tuned<B, M>) -> Result<Doing<'a, B, M>, Failed<B>>,
    ) -> Result<(), Trouble> {
        let is_there = matches!(&self.doing, Some(Doing::Silent(tuned)) if tuned.frequency() == to.frequency);
        if !is_there || self.preset != Some(to.preset) {
            self.tune(to)?;
        }
        let path = self.path_to(to);
        self.step(|doing| start(doing.silent()?.through(path)))
    }

    fn step(
        &mut self,
        step: impl FnOnce(Doing<'a, B, M>) -> Result<Doing<'a, B, M>, Failed<B>>,
    ) -> Result<(), Trouble> {
        let (doing, result) = match step(self.doing.take().ok_or(Trouble::Stuck)?) {
            Ok(doing) => (doing, Ok(())),
            Err(Failed { trouble, radio }) => (Doing::Resting(radio), Err(trouble)),
        };
        self.doing = Some(doing);
        result
    }

    /// A chip that is in trouble rests.
    fn or_rest<T>(&mut self, answer: Result<T, Trouble>) -> Result<T, Trouble> {
        if answer.is_err() {
            self.rest();
        }
        answer
    }
}

impl<'a, B: Board> Tuner<'a, B, Direct> {
    /// Goes on the air there until it is asked for something else, if the rules allow it and there is time left. The data
    /// pin is the processor's from when this returns, and has to be let go before the next call, as with [`Sending`].
    pub fn send(&mut self, to: &Station<Direct>, rules: &Rules<'_>, airtime: &'a Airtime) -> Result<(), Trouble> {
        self.start(to, |tuned| tuned.send(rules, airtime).map(Doing::Sending))
    }

    /// `None` when it does not listen, or does not any more.
    pub fn strength(&mut self) -> Option<Strength> {
        let Some(Doing::Listening(receiving)) = &mut self.doing else { return None };
        let strength = receiving.confirm().and_then(|()| receiving.strength());
        self.or_rest(strength).ok()
    }

    /// Whether it still sends, and still may. Whoever sends asks a few times a second. It does not go to rest by itself
    /// here, because the pin has to be let go first.
    pub fn confirm(&mut self) -> Result<(), Trouble> {
        match &mut self.doing {
            Some(Doing::Sending(sending)) => sending.confirm(),
            _ => Err(Trouble::Stuck),
        }
    }
}

impl<'a, B: Board> Tuner<'a, B, Packets> {
    /// As [`Receiving::look`], and only while it listens.
    pub fn look(&mut self, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Option<Received>, Trouble> {
        let Some(Doing::Listening(receiving)) = &mut self.doing else { return Err(Trouble::Stuck) };
        let received = receiving.look(buffer);
        self.or_rest(received)
    }

    /// As [`Receiving::is_hearing`]. To send now would cut that packet.
    pub fn is_hearing(&mut self) -> Result<bool, Trouble> {
        let Some(Doing::Listening(receiving)) = &mut self.doing else { return Ok(false) };
        let is_hearing = receiving.is_hearing();
        self.or_rest(is_hearing)
    }

    /// Sends a packet off, if the rules allow it and there is time left.
    pub fn send(
        &mut self,
        to: &Station<Packets>,
        rules: &Rules<'_>,
        airtime: &'a Airtime,
        payload: Payload<'_>,
    ) -> Result<(), Trouble> {
        self.start(to, |tuned| tuned.send(rules, airtime, payload).map(Doing::Sending))
    }

    /// As [`Sending::is_gone`]. A chip that sends nothing has nothing left to send.
    pub fn is_gone(&mut self) -> Result<bool, Trouble> {
        let Some(Doing::Sending(sending)) = &mut self.doing else { return Ok(true) };
        let is_gone = sending.is_gone();
        self.or_rest(is_gone)
    }
}
