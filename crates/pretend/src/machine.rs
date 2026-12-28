// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_ports::machine::{
    self, CardFacts, CardIs, Case, Charging, Chip, Deed, Erase, Facts, Power, Speed, Speeds, Told, Trouble,
};

use crate::Clock;

/// How many times it is asked before something long is over.
const STEPS: u32 = 4;

/// The device as a whole. What it is told to do is only written down.
#[derive(Clone)]
pub struct Machine(Rc<Inside>);

struct Inside {
    clock: Clock,
    power: Cell<Option<Power>>,
    card: RefCell<CardIs>,
    radio: Cell<Option<[u8; 6]>>,
    fails: Cell<Option<Trouble>>,
    hangs: Cell<bool>,
    done: Cell<u32>,
    given_up: Cell<u32>,
    deeds: RefCell<Vec<Deed>>,
}

impl Machine {
    pub(crate) fn new(clock: Clock) -> Self {
        let power = Power {
            percent: 82,
            state: Charging::InUse,
            milliamps: -45,
            millivolts: 4020,
            charger: None,
            temperature: 246,
            health: 96,
            on_for: 11_520,
        };
        Self(Rc::new(Inside {
            clock,
            power: Cell::new(Some(power)),
            card: RefCell::new(CardIs::InUse(Self::card())),
            radio: Cell::new(Some([1, 20, 0, 0, 0, 3])),
            fails: Cell::new(None),
            hangs: Cell::new(false),
            done: Cell::new(0),
            given_up: Cell::new(0),
            deeds: RefCell::default(),
        }))
    }

    /// The card that is in it at first.
    pub fn card() -> CardFacts {
        CardFacts {
            name: Text::of("CARTAO"),
            format: Text::of("FAT32"),
            kilobytes: 31_900_000,
            free_kilobytes: 12_400_000,
            maker: Text::of("SanDisk"),
            product: Text::of("SD32G"),
            revision: (8, 5),
            serial: 0x5a3f_01b2,
            month: 3,
            year: 2024,
            is_locked: false,
        }
    }

    pub fn set_power(&self, power: Option<Power>) {
        self.0.power.set(power);
    }

    pub fn set_card(&self, card: CardIs) {
        *self.0.card.borrow_mut() = card;
    }

    pub fn set_radio(&self, radio: Option<[u8; 6]>) {
        self.0.radio.set(radio);
    }

    /// What is asked next ends like this.
    pub fn fail_with(&self, trouble: Trouble) {
        self.0.fails.set(Some(trouble));
    }

    /// Nothing long gets to its end.
    pub fn set_hanging(&self, hangs: bool) {
        self.0.hangs.set(hangs);
    }

    /// What it was told to do, but for what only reads.
    pub fn deeds(&self) -> Vec<Deed> {
        self.0.deeds.borrow().clone()
    }

    /// How often somebody did not wait for the end.
    pub fn given_up(&self) -> u32 {
        self.0.given_up.get()
    }

    fn card_after(&self, name: &str) -> CardIs {
        let mut card = self.0.card.borrow_mut();
        let facts = match &*card {
            CardIs::InUse(facts) => facts.clone(),
            _ => Self::card(),
        };
        *card = CardIs::InUse(CardFacts { name: Text::of(name), free_kilobytes: facts.kilobytes, ..facts });
        card.clone()
    }
}

impl machine::Machine for Machine {
    /// A Flipper Zero with all of its flash free for a firmware.
    fn chip(&self) -> Chip {
        Chip { target: 7, end: 215, options: [0; 128], radio: self.0.radio.get() }
    }

    fn poll_do(
        &self,
        cx: &mut Context<'_>,
        what: &Deed,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Poll<Result<Told, Trouble>> {
        if let Some(trouble) = self.0.fails.take() {
            self.0.done.set(0);
            return Poll::Ready(Err(trouble));
        }
        let is_first = self.0.done.get() == 0;
        if is_first && !matches!(what, Deed::Facts | Deed::Power | Deed::Card) {
            self.0.deeds.borrow_mut().push(*what);
        }
        if matches!(what, Deed::Measure | Deed::Erase(_)) && (self.0.hangs.get() || self.0.done.get() < STEPS) {
            if !self.0.hangs.get() || is_first {
                self.0.done.set(self.0.done.get() + 1);
                cx.waker().wake_by_ref();
            }
            progress(self.0.done.get(), STEPS);
            return Poll::Pending;
        }
        self.0.done.set(0);
        Poll::Ready(Ok(match what {
            Deed::Facts => Told::Facts(Facts {
                name: Text::of("Xamo"),
                made: ports_date(&self.0.clock),
                commit: Text::of("8188af5 main"),
                api: Text::of("1.2"),
                radio: Text::of("1.20.0 light"),
                hardware: Text::of("f7 13.F7B9C6"),
                region: Text::of("BR"),
                case: Case::White,
                serial: Text::of("80E1260A3F01"),
                own_free_kilobytes: Some(41),
                apps_free_kilobytes: 212,
            }),
            Deed::Power => Told::Power(self.0.power.get()),
            Deed::Card => Told::Card(self.0.card.borrow().clone()),
            Deed::SetDate(date) => {
                self.0.clock.set_date(*date);
                Told::Done
            }
            Deed::Release => {
                self.set_card(CardIs::Released { is_power_needed: false });
                Told::Card(self.0.card.borrow().clone())
            }
            Deed::TakeBack => {
                self.set_card(CardIs::InUse(Self::card()));
                Told::Card(self.0.card.borrow().clone())
            }
            Deed::Measure => {
                let mut speeds = [Speed::default(); Speeds::BLOCKS.len()];
                for (speed, block) in speeds.iter_mut().zip(Speeds::BLOCKS) {
                    *speed = Speed { written: 320 * u32::from(block), read: 840 * u32::from(block) };
                }
                Told::Speeds(Speeds(speeds))
            }
            Deed::Erase(Erase::Card { .. }) => Told::Card(self.card_after("Flipper SD")),
            Deed::Restart(_) | Deed::Install | Deed::Erase(_) => Told::Done,
        }))
    }

    fn give_up(&self) {
        self.0.done.set(0);
        self.0.given_up.set(self.0.given_up.get() + 1);
    }
}

fn ports_date(clock: &Clock) -> oxiflipper_storage::Stamp {
    oxiflipper_ports::Clock::date(clock)
}
