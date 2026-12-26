// SPDX-License-Identifier: GPL-3.0-only

//! Playing cards, for every app that has some: which there are, a deck that is shuffled, a pile that is saved, and how
//! a card looks on a display of 128 by 64 dots. The rules of a game are its own.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod draw;
mod glyphs;
mod pile;

pub use card::{Card, Deck, NoCard, Rank, Suit};
pub use draw::{Face, Look, dots, draw, draw_place};
pub use pile::Pile;
