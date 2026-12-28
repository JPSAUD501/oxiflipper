// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embedded_hal::spi::SpiDevice;
use oxiflipper_nfc::a::{Identity, Uid};
use oxiflipper_nfc::{Card, Cycles, Frame, Reply};

use crate::bus::{Bus, Waiting};
use crate::load::Coding;
use crate::registers::{Command, Interrupts, Register, display, operation, passive_target, timers};
use crate::settings::Settings;
use crate::{Event, Fault, Job, LOOK, Line, Load, Moment, Radio, Wires, v};

/// Longer than any answer takes. 256 bytes of type A take 22 ms.
const LONGEST: Cycles = Cycles::millis(30);

/// How long the receiver does not listen after an answer of ours, in the steps of the chip. It takes this for the least
/// that it can do, which is 19 microseconds.
const MASK: u8 = 2;

/// The first moment for an answer of type A when the last bit of the question was a one, and the time to the next one.
const FIRST_ANSWER: Cycles = Cycles(1236);
const NEXT_ANSWER: u32 = 128;

/// How many bytes of an answer of type A are in the FIFO before the chip is told to send it. The first moment for that comes
/// before a long one is there, and then these take 340 microseconds on the air, more than the rest needs on the SPI. ST's
/// library fills the FIFO while the chip sends, too.
const HEAD: usize = 4;

/// How long an ISO15693 reader is silent before the driver looks whether its field is still there.
const SILENT: Cycles = Cycles::millis(50);

/// What the chip has to know about a card before a reader comes. There is none of type B, because the chip cannot be one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Guise {
    /// The chip lets itself be chosen, and then says so with [`Card::chosen`]. It cannot with a number of ten bytes: the
    /// card is told every question then.
    A(Identity),
    /// The chip answers the question who is there, and then says so with [`Card::chosen`].
    F {
        /// As it goes over the air, with the high byte first.
        system: [u8; 2],
        /// Its number, which the standard calls IDm.
        number: [u8; 8],
        /// What it can do and how fast, which the standard calls PMm.
        abilities: [u8; 8],
    },
    V,
}

/// Who gets what a reader says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// The chip, as long as nobody chose the card.
    Chip,
    Card {
        /// The card was asleep before it was chosen, and is again when the reader lets it go.
        was_asleep: bool,
    },
}

/// What a question left the card in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    Listening,
    /// The reader started from the beginning, and this card did not answer that. The next time, it does.
    Unchosen,
    Asleep,
    NoField,
}

impl<S: SpiDevice, L: Line> Radio<S, L> {
    /// Is a card, for every reader that comes, until it is dropped. While there is no field, the chip needs next to
    /// nothing. The future can go to an interrupt when all that it is given can.
    pub async fn emulate(
        &mut self,
        guise: &Guise,
        card: &mut (impl Card + ?Sized),
        wires: &mut impl Wires,
    ) -> Result<Infallible, Fault> {
        let mut job = Job(self);
        job.prepare().await?;
        let radio = &mut *job.0;
        radio.turn_on(0).await?;
        radio.dress(guise)?;
        loop {
            radio.find_reader().await?;
            match guise {
                Guise::A(_) | Guise::F { .. } => radio.answer(guise, card, wires).await?,
                Guise::V => radio.answer_by_wire(card, wires).await?,
            }
            card.field_lost();
        }
    }

    fn dress(&mut self, guise: &Guise) -> Result<(), Fault> {
        match guise {
            Guise::A(identity) => {
                self.bus.load_memory_a(&memory_a(identity))?;
                Settings::card_a(matches!(identity.uid, Uid::Seven(_))).apply(&mut self.bus)
            }
            Guise::F { system, number, abilities } => {
                let mut memory = [0; 21];
                memory[..2].copy_from_slice(system);
                // The name of the answer, and at the end that the card does 212 and 424 kbit/s, as the reader likes.
                memory[2] = 0x01;
                memory[3..11].copy_from_slice(number);
                memory[11..19].copy_from_slice(abilities);
                memory[20] = 0x83;
                self.bus.load_memory_f(&memory)?;
                Settings::CARD_F.apply(&mut self.bus)
            }
            Guise::V => Settings::CARD_V.apply(&mut self.bus),
        }
    }

    /// Waits for a field with everything off but what looks for one, as ST's library does. Momentum keeps the
    /// oscillator running.
    async fn find_reader(&mut self) -> Result<(), Fault> {
        loop {
            self.bus.command(Command::Stop)?;
            // Before the first question, the chip only knows the long steps for this one.
            self.bus.write(Register::MaskReceiveTimer, &[MASK, 0, 0, timers::LONG_MASK])?;
            self.bus.listen_for(Interrupts::FIELD_ON)?;
            self.bus.write(Register::Operation, &[operation::DETECTOR])?;
            while self.display()? & display::OTHER_FIELD == 0 && self.attend().await?.is_none() {}
            self.turn_on(operation::RECEIVER | operation::DETECTOR).await?;
            self.bus.write(Register::MaskReceiveTimer, &[MASK, 0, 0, 0])?;
            if self.display()? & display::OTHER_FIELD != 0 {
                return Ok(());
            }
        }
    }

    /// Is a card of which the chip knows the coding, until the field is gone.
    async fn answer(
        &mut self,
        guise: &Guise,
        card: &mut (impl Card + ?Sized),
        wires: &mut impl Wires,
    ) -> Result<(), Fault> {
        const CHOSEN: Interrupts = Interrupts::CHOSEN.or(Interrupts::CHOSEN_ASLEEP);
        const ALL: Interrupts =
            CHOSEN.or(Interrupts::CHOSEN_F).or(Interrupts::RECEIVED).or(Interrupts::SENT).or(Interrupts::FIELD_OFF);
        // The chip chooses a card of type A. With a number that it has no room for, that is left to the card.
        let chip_chooses = matches!(guise, Guise::A(Identity { uid: Uid::Four(_) | Uid::Seven(_), .. }));
        let mut turn = if chip_chooses { Turn::Chip } else { Turn::Card { was_asleep: false } };
        self.set_turn(guise, turn)?;
        self.bus.listen_for(ALL)?;
        self.bus.command(Command::GoToSense)?;
        // It can have gone before anybody listened for that.
        if self.display()? & display::OTHER_FIELD == 0 {
            return Ok(());
        }

        let mut since = Interrupts::NONE;
        loop {
            // What `attend` does, without a future between that hands the event on: from here on a reader waits.
            let Some(Event { happened, at, waiting }) = self.next(self.line.now().plus(LOOK)).await? else {
                self.bus.identify()?;
                continue;
            };
            if happened.has(Interrupts::FIELD_OFF) {
                return Ok(());
            }
            if happened.has(CHOSEN) {
                turn = Turn::Card { was_asleep: happened.has(Interrupts::CHOSEN_ASLEEP) };
                self.set_turn(guise, turn)?;
            }
            if happened.has(CHOSEN.or(Interrupts::CHOSEN_F)) {
                card.chosen();
            }
            since = since.or(happened);
            if !happened.has(Interrupts::RECEIVED) {
                continue;
            }
            // A parity that is not the odd one is no damage: a reader of MIFARE Classic encrypts it. The chip only says
            // that there was one, and not where, so the card has its checksum to tell the two apart.
            let is_damaged = core::mem::take(&mut since).has(Interrupts::FRAMING);
            // What the chip answers by itself does not come here, and what does during its turn is for nobody. In FeliCa
            // it can: ST's library drops a question that comes together with this.
            let is_for_card = turn != Turn::Chip && !happened.has(Interrupts::CHOSEN_F);
            let was_asleep = turn == Turn::Card { was_asleep: true };
            let left = match is_for_card && !is_damaged && self.take_question(waiting)? {
                true => self.reply(guise, card, wires, at).await?,
                false => Left::Listening,
            };
            match left {
                Left::NoField => return Ok(()),
                Left::Unchosen | Left::Asleep if chip_chooses => {
                    turn = Turn::Chip;
                    self.set_turn(guise, turn)?;
                    self.bus.command(Command::Stop)?;
                    let is_asleep = left == Left::Asleep || was_asleep;
                    self.bus.command(if is_asleep { Command::GoToSleep } else { Command::GoToSense })?;
                }
                Left::Listening | Left::Unchosen | Left::Asleep => {
                    // Not a stop, which would also end what the chip has to remember of the question for its moment.
                    self.bus.command(Command::ClearFifo)?;
                    self.bus.command(Command::Unmask)?;
                }
            }
        }
    }

    fn set_turn(&mut self, guise: &Guise, turn: Turn) -> Result<(), Fault> {
        use passive_target::{NOT_A, NOT_ACTIVE, NOT_F, SOONER};
        let others = match (guise, turn) {
            (Guise::F { .. }, _) => NOT_A,
            (Guise::A(_), Turn::Chip) => NOT_F,
            (Guise::A(_), Turn::Card { .. }) | (Guise::V, _) => NOT_A | NOT_F,
        };
        self.bus.write(Register::PassiveTarget, &[SOONER | NOT_ACTIVE | others])
    }

    /// Takes what a reader said out of the FIFO, and says whether it is a frame.
    fn take_question(&mut self, waiting: Waiting) -> Result<bool, Fault> {
        let mut result = Ok(());
        let bits = waiting.bits();
        self.frame.receive(bits, |room| result = self.bus.read_fifo(room));
        result?;
        Ok(!waiting.is_broken() && !self.frame.is_cut() && bits > 0)
    }

    /// Lets the card answer the question that ended at this moment. Whatever is not needed for that comes after it.
    async fn reply(
        &mut self,
        guise: &Guise,
        card: &mut (impl Card + ?Sized),
        wires: &mut impl Wires,
        end: L::Rise,
    ) -> Result<Left, Fault> {
        let is_wake = self.frame.bits() == 7 && matches!(self.frame.bytes(), [0x26 | 0x52]);
        // After a question that ends in the middle of a byte, the parity belongs where the chip cannot put it, and other
        // cards talk at the same time. Only a card with a number of ten bytes hears one, and the reader takes the others
        // before it.
        let is_split = self.frame.bits() > 7 && !self.frame.is_whole();
        let (frame, after, is_last) = match card.heard(&self.frame) {
            Reply::Send { frame, after, is_last } if !is_split && !frame.is_cut() && frame.bits() > 0 => {
                (frame, after, is_last)
            }
            silent => {
                let left = match silent {
                    Reply::Sleep => Left::Asleep,
                    Reply::Send { .. } | Reply::Silence if is_wake => Left::Unchosen,
                    Reply::Send { .. } | Reply::Silence => Left::Listening,
                };
                card.answered(&self.frame);
                return Ok(left);
            }
        };
        let start = |line: &L| line.moment(end).plus(after);
        if let (Guise::A(_), true) = (guise, frame.has_own_parity()) {
            let start = start(&self.line);
            let mut open = Open::new(&mut self.bus, &mut self.line, wires)?;
            open.play(start, NEXT_ANSWER, Load::new(frame, Coding::A)).await;
            drop(open);
            card.answered(&self.frame);
        } else {
            let not_before = match guise {
                // The chip waits for the first moment, or for the next of them, by itself.
                Guise::A(_) if after <= FIRST_ANSWER => None,
                Guise::A(_) => Some(start(&self.line).minus(Cycles(NEXT_ANSWER / 2))),
                Guise::F { .. } | Guise::V => Some(start(&self.line)),
            };
            self.send(frame, not_before).await?;
            card.answered(&self.frame);
            if !self.is_sent().await? {
                return Ok(Left::NoField);
            }
        }
        Ok(if is_last { Left::Asleep } else { Left::Listening })
    }

    /// Lets the chip send an answer.
    async fn send(&mut self, frame: &Frame, not_before: Option<Moment>) -> Result<(), Fault> {
        self.bus.command(Command::ClearFifo)?;
        self.bus.set_length(frame.bits())?;
        let bytes = frame.bytes();
        let (first, others) = match not_before {
            Some(_) => (bytes, &[][..]),
            None => bytes.split_at(bytes.len().min(HEAD)),
        };
        self.bus.load_fifo(first)?;
        if let Some(start) = not_before {
            self.line.wait(start).await;
        }
        self.bus.command(Command::Transmit)?;
        if !others.is_empty() {
            self.bus.load_fifo(others)?;
        }
        Ok(())
    }

    /// Waits for the end of an answer, and says whether the field was there until then.
    async fn is_sent(&mut self) -> Result<bool, Fault> {
        let until = self.line.now().plus(LONGEST);
        loop {
            // The reader asks again when it did not hear this one.
            let Some(Event { happened, .. }) = self.next(until).await? else { return Ok(true) };
            if happened.has(Interrupts::FIELD_OFF) {
                return Ok(false);
            }
            if happened.has(Interrupts::SENT) {
                return Ok(true);
            }
        }
    }

    /// Is an ISO15693 card, until the field is gone.
    async fn answer_by_wire(&mut self, card: &mut (impl Card + ?Sized), wires: &mut impl Wires) -> Result<(), Fault> {
        self.set_turn(&Guise::V, Turn::Card { was_asleep: false })?;
        self.bus.listen_for(Interrupts::NONE)?;
        let mut is_fast = true;
        while self.display()? & display::OTHER_FIELD != 0 {
            let mut open = Open::new(&mut self.bus, &mut self.line, wires)?;
            let Some(end) = open.hear(&mut self.frame).await else {
                drop(open);
                self.bus.identify()?;
                continue;
            };
            // The reader says how fast it wants the answer. When it only asks on, that is as it was.
            if let [flags, ..] = self.frame.bytes() {
                is_fast = flags & 0x02 != 0;
            }
            if let Reply::Send { frame, after, .. } = card.heard(&self.frame)
                && !frame.is_cut()
            {
                // Late is late here. There are no other moments.
                open.play(end.plus(after), 1, Load::new(frame, Coding::V { is_fast })).await;
            }
            card.answered(&self.frame);
        }
        Ok(())
    }
}

/// What the chip says while it is chosen: the number, the ATQA as it goes over the air, and a SAK for each level. The
/// chip itself says in them whether more of the number comes.
fn memory_a(identity: &Identity) -> [u8; 15] {
    const MORE: u8 = 0x04;
    let mut memory = [0; 15];
    let uid = identity.uid.bytes();
    memory[..uid.len()].copy_from_slice(uid);
    let [high, low] = identity.atqa;
    let last = identity.sak & !MORE;
    let first = if uid.len() == 4 { last } else { MORE };
    memory[10..].copy_from_slice(&[low, high, first, last, last]);
    memory
}

/// The antenna on plain wires. As long as this lives, nobody can talk to the chip over the SPI, which would end it.
struct Open<'a, S: SpiDevice, L: Line, W: Wires> {
    bus: &'a mut Bus<S>,
    line: &'a mut L,
    wires: &'a mut W,
}

impl<'a, S: SpiDevice, L: Line, W: Wires> Open<'a, S, L, W> {
    fn new(bus: &'a mut Bus<S>, line: &'a mut L, wires: &'a mut W) -> Result<Self, Fault> {
        bus.command(Command::Transparent)?;
        wires.open();
        Ok(Self { bus, line, wires })
    }

    /// Plays an answer at that moment, or when it is too late for it, this many cycles later, or twice as many.
    async fn play(&mut self, at: Moment, step: u32, load: Load<'_>) {
        let ready = self.line.now().plus(W::LEAD);
        let late = if at.has_reached(ready) { 0 } else { ready.since(at).0 };
        self.wires.play(at.plus(Cycles(late.next_multiple_of(step))), load).await;
    }

    /// Waits for a question of an ISO15693 reader, and says when it was over. Nothing is when the reader was silent for
    /// a while.
    async fn hear(&mut self, frame: &mut Frame) -> Option<Moment> {
        let mut question = v::Question::default();
        frame.clear();
        let silent = self.line.now().plus(SILENT);
        loop {
            let until = question.until();
            match self.wires.pause(until.unwrap_or(silent)).await {
                Some(at) => {
                    let end = question.pause(at, frame);
                    if end.is_some() && !frame.is_cut() {
                        return end;
                    }
                }
                None => {
                    until?;
                    let end = question.give_up();
                    if end.is_some() {
                        return end;
                    }
                }
            }
        }
    }
}

impl<S: SpiDevice, L: Line, W: Wires> Drop for Open<'_, S, L, W> {
    fn drop(&mut self) {
        self.wires.close();
        // The first transfer ends it, and this one also lets the chip listen again. Whoever talks to it next is told when
        // the bus fails.
        let _ = self.bus.command(Command::Unmask);
    }
}
