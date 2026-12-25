// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, Drives, Fault, Pin, Pull, Supply, Taken, Use};

/// The header, and what a test wires to it.
#[derive(Clone, Default)]
pub struct Header {
    pub pins: Pins,
    pub power: Power,
}

/// Who has the pins.
#[derive(Default)]
struct Place {
    /// Something else than a job.
    other: RefCell<Option<Taken>>,
    is_taken: Cell<bool>,
}

impl Place {
    fn take(&self, takes_over: bool) -> Result<(), Taken> {
        assert!(!self.is_taken.get(), "two have it at once");
        if takes_over {
            *self.other.borrow_mut() = None;
        }
        if let Some(other) = &*self.other.borrow() {
            return Err(other.clone());
        }
        self.is_taken.set(true);
        Ok(())
    }
}

/// The pins one by one.
#[derive(Clone, Default)]
pub struct Pins(Rc<Wired>);

#[derive(Default)]
struct Wired {
    place: Place,
    taken: Cell<u8>,
    drives: RefCell<[Option<Drives>; 8]>,
    pulls: Cell<[Pull; 8]>,
    outside: Cell<[Option<bool>; 8]>,
    volts: Cell<u16>,
    changes: Cell<u32>,
}

impl Pins {
    /// Something else has them.
    pub fn use_by(&self, taken: Taken) {
        *self.0.place.other.borrow_mut() = Some(taken);
    }

    /// Something on the wire holds the pin at this level, whoever drives it.
    pub fn hold(&self, pin: Pin, level: Option<bool>) {
        let mut outside = self.0.outside.get();
        if outside[pin as usize] != level {
            self.0.changes.set(self.0.changes.get() + 1);
        }
        outside[pin as usize] = level;
        self.0.outside.set(outside);
    }

    /// In hundredths of a volt, on every pin that can be measured.
    pub fn set_volts(&self, volts: u16) {
        self.0.volts.set(volts);
    }

    pub fn drives(&self, pin: Pin) -> Option<Drives> {
        self.0.drives.borrow()[pin as usize]
    }
}

impl ports::Pins for Pins {
    fn uses(&self) -> [Use; 18] {
        let mut uses = [Use::Free; 18];
        for ground in [8, 11, 18] {
            uses[ground - 1] = Use::Ground;
        }
        for pin in Pin::ALL {
            uses[usize::from(pin.number()) - 1] = match self.drives(pin) {
                None if self.0.place.other.borrow().is_some() => Use::InUse,
                None => Use::Free,
                Some(Drives::High) => Use::High,
                Some(Drives::Low) => Use::Low,
                Some(Drives::Wave { .. }) => Use::Wave,
            };
        }
        uses
    }

    fn take(&mut self, pins: u8, takes_over: bool) -> Result<(), Taken> {
        self.0.place.take(takes_over)?;
        self.0.taken.set(pins);
        Ok(())
    }

    fn drive(&mut self, pin: Pin, to: Drives) {
        assert!(self.0.taken.get() & pin.bit() != 0, "nobody took this pin");
        self.0.drives.borrow_mut()[pin as usize] = Some(to);
    }

    fn listen(&mut self, pin: Pin, pull: Pull) {
        assert!(self.0.taken.get() & pin.bit() != 0, "nobody took this pin");
        let mut pulls = self.0.pulls.get();
        pulls[pin as usize] = pull;
        self.0.pulls.set(pulls);
        self.0.changes.set(0);
    }

    fn is_high(&self, pin: Pin) -> bool {
        let driven = match self.drives(pin) {
            Some(Drives::High) => true,
            Some(Drives::Low | Drives::Wave { .. }) => false,
            None => self.0.pulls.get()[pin as usize] == Pull::Up,
        };
        self.0.outside.get()[pin as usize].unwrap_or(driven)
    }

    fn changes(&self, _: Pin) -> u32 {
        self.0.changes.get()
    }

    fn poll_volts(&mut self, _: &mut Context<'_>, pin: Pin) -> Poll<Option<u16>> {
        Poll::Ready(pin.measures().then_some(self.0.volts.get()))
    }

    fn rest(&mut self) {
        self.0.place.is_taken.set(false);
        self.0.taken.set(0);
        *self.0.drives.borrow_mut() = [None; 8];
        self.0.pulls.set([Pull::None; 8]);
    }
}

/// 5 V on pin 1.
#[derive(Clone, Default)]
pub struct Power(Rc<Cell<(Supply, Option<Fault>)>>);

impl Power {
    /// What is wrong from now on. It goes off when it is on.
    pub fn fail(&self, fault: Option<Fault>) {
        let supply = match (self.0.get().0, fault) {
            (Supply::On, Some(fault)) => Supply::Failed(fault),
            (supply, _) => supply,
        };
        self.0.set((supply, fault));
    }

    pub fn is_on(&self) -> bool {
        self.0.get().0 == Supply::On
    }
}

impl ports::Power for Power {
    fn supply(&self) -> Supply {
        self.0.get().0
    }

    fn poll_on(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Fault>> {
        let (_, fault) = self.0.get();
        self.0.set((fault.map_or(Supply::On, Supply::Failed), fault));
        Poll::Ready(fault.map_or(Ok(()), Err))
    }

    fn turn_off(&mut self) {
        self.0.set((Supply::Off, self.0.get().1));
    }
}
