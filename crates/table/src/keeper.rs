// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Row;
use oxiflipper_kit::{Both, Fault, Files, Language, Trouble};

use crate::GAME;

/// A game that goes on the next time that the app opens, in a file of the app.
pub trait Kept: Clone + PartialEq {
    /// The one that there is without a file.
    const NEW: Self;

    /// None when there is no file, or when it says what cannot be.
    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble>;
    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble>;
}

/// Keeps a game on the card, and never in the place of one that it did not see.
pub struct Keeper<G> {
    /// What the card had the last time.
    on_card: G,
    not_saved: Option<NotSaved>,
}

/// Why a game, or its best, is not on the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotSaved {
    Card(Trouble),
    /// The card that is in now has a game of another time.
    Another,
}

impl<G: Kept> Keeper<G> {
    /// With no card there is still a new game. It is only said when there is something to keep.
    pub fn open(files: &mut dyn Files) -> (G, Self) {
        let game = G::read(files).ok().flatten().unwrap_or(G::NEW);
        (game.clone(), Self { on_card: game, not_saved: None })
    }

    pub fn save(&mut self, game: &G, files: &mut dyn Files) {
        self.not_saved = if *game == self.on_card { None } else { self.write(game, files).err() };
    }

    fn write(&mut self, game: &G, files: &mut dyn Files) -> Result<(), NotSaved> {
        let there = G::read(files).map_err(NotSaved::Card)?.unwrap_or(G::NEW);
        if ![&self.on_card, game, &G::NEW].contains(&&there) {
            return Err(NotSaved::Another);
        }
        game.write(files).map_err(NotSaved::Card)?;
        self.on_card = game.clone();
        Ok(())
    }

    pub fn not_saved(&self) -> Option<NotSaved> {
        self.not_saved
    }
}

impl NotSaved {
    /// Says it, among the rows of a list.
    pub fn row(self, language: Language) -> Row<'static> {
        const ANOTHER: Both<&str> = Both { english: "Other game there", portuguese: "Há outro jogo" };
        let why = match self {
            Self::Card(trouble) => Fault::Card(trouble).message(language).heading,
            Self::Another => ANOTHER.of(language),
        };
        Row::fact(GAME.of(language).not_saved, why)
    }
}
