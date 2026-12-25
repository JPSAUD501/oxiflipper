// SPDX-License-Identifier: GPL-3.0-only

//! T-money, for transport and shops in South Korea. Justus Perlwitz read it for Metroflip's `tmoney.c`.

use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{Ats, Introduced, Message, Next, Talk};

use crate::{Currency, Money};

const APPLICATION: &[u8] = &[0xD4, 0x10, 0x00, 0x00, 0x03, 0x00, 0x01];
const HISTORY: &[u8] = &[0x04, 0x09];

/// Whether a card is worth a [`Reading`].
pub fn is_likely(ats: &Ats) -> bool {
    ats.historical().starts_with(HISTORY)
}

/// Asks for the balance, which is all that anybody knows how to ask for.
#[derive(Clone, Default, Debug)]
pub struct Reading {
    stage: Stage,
    tries: u8,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    #[default]
    Open,
    Balance,
    Over(Money),
    Failed(Trouble),
}

/// How often the card is chosen again after trouble.
const TRIES: u8 = 3;

impl Reading {
    pub fn balance(&self) -> Option<Money> {
        match self.stage {
            Stage::Over(balance) => Some(balance),
            _ => None,
        }
    }
}

impl Talk for Reading {
    fn chosen(&mut self, _: Introduced<'_>) {
        if !matches!(self.stage, Stage::Over(_)) {
            self.stage = Stage::Open;
        }
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        match self.stage {
            Stage::Open => Command { expects: None, ..Command::select(APPLICATION) }.write(command),
            Stage::Balance => {
                Command { class: 0x90, instruction: 0x4C, parameters: [0, 0], data: &[], expects: Some(4) }
                    .write(command);
            }
            Stage::Over(_) => return Next::Over,
            Stage::Failed(trouble) if trouble == Trouble::OtherKind || self.tries == TRIES => {
                return Next::Fail(trouble);
            }
            Stage::Failed(_) => {
                self.tries += 1;
                return Next::Wake { turns_off: true };
            }
        }
        Next::Send
    }

    fn told(&mut self, message: Result<&[u8], Trouble>) {
        self.stage = match (self.stage, message.map(answer)) {
            (_, Err(trouble)) => Stage::Failed(trouble),
            (Stage::Open, Ok(Some((_, Status::DONE)))) => Stage::Balance,
            (Stage::Balance, Ok(Some((&[a, b, c, d], Status::DONE)))) => {
                Stage::Over(Currency::Won.of(i32::from_be_bytes([a, b, c, d])))
            }
            _ => Stage::Failed(Trouble::OtherKind),
        };
    }
}
