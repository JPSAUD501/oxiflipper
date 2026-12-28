// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Files, NotSaved, Trouble};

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
