// SPDX-License-Identifier: GPL-3.0-only

//! The part where something is typed: the numbers of a card, new or saved, and its name. A card that is typed goes on in
//! [`reading`](crate::reading).

use oxiflipper_design::{Dial, Line, Text, Touch, Typing as Typed, step};
use oxiflipper_protocol::oxi::{JobFound, Request};
use oxiflipper_rfid::Card as Badge;
use oxiflipper_ui::{Around, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Found, InHand, Kind, Options, Rfid, Work, bytes_of,
    card::{numbers, with_number, wrong},
    rest::Does,
    screen::{Hand, Place, Screen},
    typed_in_hex,
};

mod asked;
mod name;
mod view;

pub(crate) struct Typing;

impl Does for Typing {
    const HAS_DRAFT: bool = true;

    /// Nothing leads here from outside but a program, which [asks](Does::asked).
    fn open(&self, _: &mut Rfid, _: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        None
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        area.ask_typing(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_typing(touch, is_ok, around)
    }

    fn is_typing(&self, area: &Rfid) -> bool {
        match area.screen {
            Screen::Naming { .. } | Screen::Dial { .. } | Screen::Bytes { .. } => true,
            Screen::Numbers { .. } => area.draft.is_some_and(|draft| {
                let before = area.hand.card().map(|hand| hand.card).or_else(|| Kind(draft.protocol()).blank());
                before != Some(draft)
            }),
            _ => false,
        }
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        area.work_typing().or_else(|| area.work_name())
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        area.heard_typing(work, told, around)
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_typing()
    }
}

impl Rfid {
    fn touch_numbers(&mut self, selected: usize) -> Step {
        let Some(draft) = self.draft else { return Change::Stay.into() };
        let rows = numbers(&draft).count();
        if let Some(number) = numbers(&draft).nth(selected) {
            if number.hex.is_some() {
                return self.open_screen(typed_in_hex(number.shown().as_str(), Some(selected)));
            }
            let digits = decimal(number.most).count();
            let text = Line::from_format(format_args!("{:0digits$}", number.value));
            return self.open_screen(Screen::Dial { dial: Dial::new(text.as_str()), at: selected });
        }
        match selected - rows {
            0 => self.open_screen(bytes_of(&draft)),
            _ if selected + 1 < number_rows(&draft) => Change::Stay.into(),
            _ if self.is_saved() => {
                self.screen = Screen::Numbers { selected, is_saving: true };
                Change::Moved.into()
            }
            _ => self.found(InHand::new(draft)),
        }
    }

    /// What was typed is the new draft, and its numbers are on again.
    fn take_draft(&mut self, card: Option<Badge>, selected: usize) -> Step {
        let Some(card) = card else { return Change::Stay.into() };
        self.draft = Some(card);
        self.way.cut(|place| matches!(place, Place::Numbers(_)));
        self.screen = Screen::Numbers { selected, is_saving: false };
        Change::Returned.into()
    }

    fn touch_typing(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.is_touched(touch, around);
        if let Some(step) = self.touch_name(touch, is_ok, around) {
            return step;
        }
        // Whoever types has a Back of their own.
        if let Screen::Bytes { keyboard, of } = &mut self.screen {
            return match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
                Typed::Going => Change::Moved.into(),
                Typed::Left => self.back(),
                Typed::Saved if let Some(at) = *of => {
                    let number = u64::from_str_radix(keyboard.text(), 16).ok();
                    let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                    self.take_draft(card, at)
                }
                Typed::Saved => {
                    let card = self.draft.and_then(|old| card_of(&old, keyboard.text()));
                    let row = card.map_or(0, |card| numbers(&card).count());
                    // On "Done", as nothing is left to type.
                    let last = card.map_or(row, |card| number_rows(&card) - 1);
                    self.take_draft(card, last)
                }
            };
        }
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::Saved { .. } => self.save_again(),
                Screen::Numbers { selected, .. } => {
                    let selected = *selected;
                    self.touch_numbers(selected)
                }
                Screen::Dial { dial, at } => {
                    let (at, number) = (*at, dial.text().parse().ok());
                    let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                    self.take_draft(card, at)
                }
                _ => Change::Stay.into(),
            };
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::Numbers { selected, .. } => {
                let count = self.draft.as_ref().map_or(0, number_rows);
                *selected = step(*selected, count, touch);
            }
            Screen::Dial { dial, .. } => {
                if let Touch::Press(key) | Touch::Repeat(key) = touch {
                    dial.press(key);
                }
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn work_typing(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Numbers { is_saving: true, .. } => Work::Keep { path: hand?.path.clone()?, card: self.draft? },
            _ => return None,
        })
    }

    fn heard_typing(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if self.is_measured() {
            self.has_file(work, &told);
            return self.goes_on(told);
        }
        match (work, told) {
            (Work::Keep { card, .. }, Told::Over(Ending::Done)) => {
                if let Hand::Card(hand) = &mut self.hand {
                    (hand.card, hand.country) = (*card, Text::default());
                }
                self.back()
            }
            (Work::Keep { .. }, Told::Over(Ending::Failed(code))) => {
                if let Screen::Numbers { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                self.leave_behind();
                self.did_not(code)
            }
            (work, told) => self.heard_name(work, told, around),
        }
    }
}

/// The digits of a number, one by one.
fn decimal(number: u64) -> impl Iterator<Item = u64> {
    core::iter::successors(Some(number), |left| Some(left / 10).filter(|left| *left > 0))
}

/// The numbers, the bytes, what looks wrong and Done.
fn number_rows(card: &Badge) -> usize {
    numbers(card).count() + 2 + usize::from(wrong(card).is_some())
}

/// What was typed, with the type that the card has.
fn card_of(old: &Badge, digits: &str) -> Option<Badge> {
    let mut bytes = [0; 12];
    let bytes = bytes.get_mut(..old.data().len())?;
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Badge::new(old.protocol(), bytes)
}
