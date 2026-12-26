// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::rc::Rc;

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Card, Cycles, Heard, Reader, Step, Technology};
use oxiflipper_ports::{Clock as Port, Guise, NearFault, Permit};

use crate::Clock;

/// More steps than any reader here takes. One that never ends is wrong, and the test says so.
const STEPS: usize = 100_000;

/// The back of the device: a card is held there, or the reader that the device is a card for.
#[derive(Clone)]
pub struct Near {
    clock: Clock,
    inside: Rc<RefCell<Inside>>,
}

#[derive(Default)]
struct Inside {
    card: Option<(Technology, Box<dyn Card>)>,
    reader: Option<Box<dyn Reader>>,
    fault: Option<NearFault>,
    is_acting: bool,
    is_field_on: bool,
}

impl Inside {
    /// Until the reader is done, or for how long it has nothing to say.
    fn hear(&mut self, reader: &mut dyn Reader) -> Result<Option<Cycles>, NearFault> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        let mut reader = Lent::new(reader);
        let is_over = match &mut self.card {
            Some((technology, card)) => meet(&mut reader, &mut [(*technology, card.as_mut())], |_| Harm::None, STEPS),
            None => meet(&mut reader, &mut [], |_| Harm::None, STEPS),
        };
        assert!(is_over, "it never ends");
        Ok(reader.waits)
    }
}

impl Near {
    pub(crate) fn new(clock: Clock) -> Self {
        Self { clock, inside: Rc::default() }
    }

    /// Holds a card there, in the place of the one before.
    pub fn put(&self, technology: Technology, card: impl Card + 'static) {
        self.inside.borrow_mut().card = Some((technology, Box::new(card)));
    }

    pub fn take_away(&self) {
        self.inside.borrow_mut().card = None;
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

impl oxiflipper_ports::Near for Near {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        // A real one takes its time, and others go on meanwhile.
        let clock: &dyn Port = &self.clock;
        clock.sleep(20).await;
        self.inside.borrow_mut().is_field_on = true;
        let _busy = Busy(&self.inside);
        if let Some((_, card)) = &mut self.inside.borrow_mut().card {
            card.field_lost();
        }
        loop {
            let heard = self.inside.borrow_mut().hear(reader)?;
            let Some(time) = heard else { return Ok(()) };
            clock.sleep(u64::from(time.0 / Cycles::millis(1).0).max(1)).await;
        }
    }

    async fn act(&mut self, _: &impl Permit, guise: &Guise, card: &mut dyn Card) -> NearFault {
        let technology = match guise {
            Guise::A(_) => Technology::A,
            Guise::F { .. } => Technology::F,
            Guise::V => Technology::V,
        };
        self.inside.borrow_mut().is_acting = true;
        let _busy = Busy(&self.inside);
        let clock: &dyn Port = &self.clock;
        loop {
            clock.sleep(10).await;
            if let Some(fault) = self.inside.borrow().fault {
                return fault;
            }
            let reader = self.inside.borrow_mut().reader.take();
            if let Some(mut reader) = reader {
                let is_over =
                    meet(&mut Lent::new(reader.as_mut()), &mut [(technology, &mut *card)], |_| Harm::None, STEPS);
                assert!(is_over, "it never ends");
                card.field_lost();
            }
        }
    }
}
