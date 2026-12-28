// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use oxiflipper_nfc::a::{self, Uid};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{
    Card, Checksum, Chosen, Cycles, Frame, Heard, Reaction, Reader, Reply, Step, Tag, Technology, Told,
};
use oxiflipper_ports::{Clock as Port, Guise, NearFault, Permit, Random as _};

use crate::{Clock, Random};

/// More steps than any reader here takes. One that never ends is wrong, and the test says so.
const STEPS: usize = 100_000;

/// The back of the device: cards are held there, or the reader that the device is a card for.
///
/// It takes its time as a real one does, so a card can go away while it is read. As the driver, it chooses a card of type
/// A or FeliCa without a word to the one that the device is.
#[derive(Clone)]
pub struct Near {
    clock: Clock,
    random: Random,
    inside: Rc<RefCell<Inside>>,
}

#[derive(Default)]
struct Inside {
    cards: Vec<(Technology, Box<dyn Card>)>,
    reader: Option<Box<dyn Reader>>,
    fault: Option<NearFault>,
    is_acting: bool,
    is_field_on: bool,
}

impl Near {
    pub(crate) fn new(clock: Clock, random: Random) -> Self {
        Self { clock, random, inside: Rc::default() }
    }

    /// Holds a card there, in the place of all that were.
    pub fn put(&self, technology: Technology, card: impl Card + 'static) {
        self.take_away();
        self.put_beside(technology, card);
    }

    /// Holds one more card there.
    pub fn put_beside(&self, technology: Technology, card: impl Card + 'static) {
        self.inside.borrow_mut().cards.push((technology, Box::new(card)));
    }

    pub fn take_away(&self) {
        self.inside.borrow_mut().cards.clear();
    }

    /// Holds the device to a reader, which talks once to the card that the device is.
    pub fn visit(&self, reader: impl Reader + 'static) {
        self.inside.borrow_mut().reader = Some(Box::new(reader));
    }

    /// Whether the device is a card now.
    pub fn is_acting(&self) -> bool {
        self.inside.borrow().is_acting
    }

    /// Whether a card gets the field of the device now.
    pub fn is_field_on(&self) -> bool {
        self.inside.borrow().is_field_on
    }

    /// The chip does not work any more, or works again.
    pub fn fail(&self, fault: Option<NearFault>) {
        self.inside.borrow_mut().fault = fault;
    }

    fn fault(&self) -> Option<NearFault> {
        self.inside.borrow().fault
    }
}

/// One that somebody else owns, until it has nothing to say for some time.
struct Lent<'a> {
    reader: &'a mut dyn Reader,
    waits: Option<Cycles>,
}

impl<'a> Lent<'a> {
    fn new(reader: &'a mut dyn Reader) -> Self {
        Self { reader, waits: None }
    }
}

impl Reader for Lent<'_> {
    fn next(&mut self) -> Step<'_> {
        match self.reader.next() {
            Step::Wait(time) => {
                self.waits = Some(time);
                Step::Over
            }
            step => step,
        }
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.reader.heard(heard);
    }
}

/// Says when the device is no card and no reader any more, also when the wait was dropped.
struct Busy<'a>(&'a RefCell<Inside>);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut inside = self.0.borrow_mut();
        (inside.is_acting, inside.is_field_on) = (false, false);
    }
}

/// The time that frames take on the air, about as in type A.
#[derive(Default)]
struct Airtime(Cycles);

impl Airtime {
    fn add(&mut self, frame: &Frame) {
        /// Of a bit, and of the silence before a frame.
        const BIT: usize = 128;
        const SILENCE: usize = 1200;
        self.0.0 += (frame.bits() * BIT + SILENCE) as u32;
    }

    /// Lets the milliseconds pass that are whole.
    async fn pass(&mut self, clock: &dyn Port) {
        const MILLISECOND: u32 = Cycles::millis(1).0;
        let whole = self.0.0 / MILLISECOND;
        if whole > 0 {
            self.0.0 %= MILLISECOND;
            clock.sleep(whole.into()).await;
        }
    }
}

/// Keeps in mind that a reader chose the card.
struct Notice<'c>(&'c Cell<bool>);

impl Tag for Notice<'_> {
    fn chosen(&mut self, _: Chosen) {
        self.0.set(true);
    }

    fn told(&mut self, _: Told<'_>, _: &mut Frame) -> Reaction {
        Reaction::Silence
    }
}

/// The card that the device is, behind a chip that lets itself be chosen.
struct Front<'a> {
    guise: Guise,
    chip: Option<a::Chip<Notice<'a>>>,
    was_chosen: &'a Cell<bool>,
    card: &'a mut (dyn Card + Send),
    random: &'a Random,
    answer: Frame,
    /// Whether the last question was for the card, and not for the chip.
    is_for_card: bool,
}

impl<'a> Front<'a> {
    fn new(guise: Guise, card: &'a mut (dyn Card + Send), random: &'a Random, was_chosen: &'a Cell<bool>) -> Self {
        let chip = match guise {
            // The real one has no room for a number of ten bytes.
            Guise::A(identity) if !matches!(identity.uid, Uid::Ten(_)) => {
                Some(a::Chip::new(identity, Notice(was_chosen)))
            }
            _ => None,
        };
        let mut front = Self { guise, chip, was_chosen, card, random, answer: Frame::new(), is_for_card: false };
        front.stir();
        front
    }

    fn stir(&mut self) {
        let mut number = [0; 8];
        if self.random.fill(&mut number).is_ok() {
            self.card.stir(u64::from_le_bytes(number));
        }
    }

    fn begin(&mut self) {
        self.stir();
        self.card.chosen();
    }
}

/// The question who is there, when it is for this system.
fn is_search(frame: &Frame, system: [u8; 2]) -> Option<u8> {
    let &[6, 0, high, low, wants, _] = frame.checked(Checksum::F)? else { return None };
    let is_for_it = [high, low].iter().zip(system).all(|(theirs, ours)| *theirs == 0xFF || *theirs == ours);
    is_for_it.then_some(wants)
}

impl Card for Front<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.is_for_card = false;
        if let Guise::F { system, number, abilities } = self.guise
            && let Some(wants) = is_search(frame, system)
        {
            self.begin();
            self.answer.clear();
            self.answer.extend(&[if wants == 1 { 20 } else { 18 }, 1]);
            self.answer.extend(&number);
            self.answer.extend(&abilities);
            if wants == 1 {
                self.answer.extend(&system);
            }
            self.answer.push_checksum(Checksum::F);
            return Reply::Send { frame: &self.answer, after: Cycles::micros(2500), is_last: false };
        }
        let Some(chip) = &mut self.chip else {
            self.is_for_card = true;
            return self.card.heard(frame);
        };
        if !chip.is_chosen() {
            self.was_chosen.set(false);
            // The borrow of the answer goes on, so this cannot be a function of the whole.
            let reply = chip.heard(frame);
            if self.was_chosen.get() {
                let mut number = [0; 8];
                if self.random.fill(&mut number).is_ok() {
                    self.card.stir(u64::from_le_bytes(number));
                }
                self.card.chosen();
            }
            return reply;
        }
        self.is_for_card = true;
        let is_wake = frame.bits() == 7 && matches!(frame.bytes(), [0x26 | 0x52]);
        match self.card.heard(frame) {
            Reply::Send { .. } | Reply::Silence if is_wake => chip.heard(frame),
            reply @ (Reply::Sleep | Reply::Send { is_last: true, .. }) => {
                let mut halt = Frame::new();
                halt.extend(&[0x50, 0]);
                halt.push_checksum(Checksum::A);
                chip.heard(&halt);
                reply
            }
            reply => reply,
        }
    }

    fn answered(&mut self, question: &Frame) {
        if self.is_for_card {
            self.card.answered(question);
        }
    }

    fn field_lost(&mut self) {
        if let Some(chip) = &mut self.chip {
            chip.field_lost();
        }
        self.card.field_lost();
        self.stir();
    }
}

impl oxiflipper_ports::Near for Near {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        // The field has to come up.
        let clock: &dyn Port = &self.clock;
        clock.sleep(20).await;
        self.inside.borrow_mut().is_field_on = true;
        let _busy = Busy(&self.inside);
        self.inside.borrow_mut().cards.iter_mut().for_each(|(_, card)| card.field_lost());
        let mut airtime = Airtime::default();
        let mut steps = 0;
        while steps < STEPS {
            steps += 1;
            if let Some(fault) = self.fault() {
                return Err(fault);
            }
            let mut reader = Lent::new(reader);
            let is_over = {
                let mut inside = self.inside.borrow_mut();
                let mut cards: Vec<(Technology, &mut dyn Card)> = Vec::new();
                for (technology, card) in &mut inside.cards {
                    cards.push((*technology, card.as_mut()));
                }
                let harm = |frame: &Frame| {
                    airtime.add(frame);
                    Harm::None
                };
                meet(&mut reader, &mut cards, harm, 1)
            };
            if let Some(time) = reader.waits {
                steps = 0;
                clock.sleep(u64::from(time.0 / Cycles::millis(1).0).max(1)).await;
                continue;
            }
            if is_over {
                return Ok(());
            }
            airtime.pass(clock).await;
        }
        panic!("it never ends");
    }

    async fn act(&mut self, _: &impl Permit, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
        let technology = match guise {
            Guise::A(_) => Technology::A,
            Guise::F { .. } => Technology::F,
            Guise::V => Technology::V,
        };
        self.inside.borrow_mut().is_acting = true;
        let _busy = Busy(&self.inside);
        let clock: &dyn Port = &self.clock;
        let was_chosen = Cell::new(false);
        let mut front = Front::new(*guise, card, &self.random, &was_chosen);
        let mut airtime = Airtime::default();
        let mut visitor = None;
        let mut steps = 0;
        loop {
            if let Some(fault) = self.fault() {
                return fault;
            }
            if visitor.is_none() {
                (visitor, steps) = (self.inside.borrow_mut().reader.take(), 0);
            }
            let Some(reader) = &mut visitor else {
                clock.sleep(10).await;
                continue;
            };
            let harm = |frame: &Frame| {
                airtime.add(frame);
                Harm::None
            };
            if meet(&mut Lent::new(reader.as_mut()), &mut [(technology, &mut front)], harm, 1) {
                visitor = None;
                front.field_lost();
            }
            steps += 1;
            assert!(steps < STEPS, "it never ends");
            airtime.pass(clock).await;
        }
    }
}
