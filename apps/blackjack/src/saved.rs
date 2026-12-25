// SPDX-License-Identifier: GPL-3.0-only

//! The money and the round that is on, in a file of our own. Momentum's Blackjack forgets both as it closes.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::round::Hand;

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Blackjack", versions: 1..=1, kind: () }];

#[derive(Clone)]
pub struct Saved {
    /// The most money that there ever was.
    pub best: Option<u32>,
    pub game: Option<Game>,
}

#[derive(Clone)]
pub struct Game {
    pub money: u32,
    pub table: Option<Table>,
}

/// A round that is not over.
#[derive(Clone)]
pub struct Table {
    pub bet: u32,
    pub dealer: Hand,
    pub player: Hand,
    /// The player draws no more.
    pub is_dealers: bool,
}

impl Saved {
    pub const NOTHING: Self = Self { best: None, game: None };
}

/// Nothing when there is no file yet, or when what it says is not a game.
pub fn read(files: &mut dyn Files) -> Result<Saved, Trouble> {
    let mut start = Header::new(KINDS);
    let (mut best, mut money, mut bet, mut is_dealers) = (None, None, None, false);
    let (mut dealer, mut player) = (Hand::EMPTY, Hand::EMPTY);
    let result = read_lines::<128>(files, FILE, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        match field.key {
            "Best" => best = Some(field.value.numbers().one()?),
            "Money" => money = Some(field.value.numbers().one()?),
            "Bet" => bet = Some(field.value.numbers().one()?),
            "Dealer" => dealer.read(field.value)?,
            "Player" => player.read(field.value)?,
            "Stays" => is_dealers = field.value.switches().one()?,
            _ => {}
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => {
            let table = bet.map(|bet| Table { bet, dealer, player, is_dealers });
            Ok(Saved { best, game: money.map(|money| Game { money, table }) })
        }
        Ok(()) | Err(Fault::Card(Trouble::Gone)) => Ok(Saved::NOTHING),
        // Something in the game is wrong, and the best may still be right.
        Err(Fault::Content(_)) => Ok(Saved { best: best.filter(|_| start.missing().is_none()), game: None }),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves the game in the place of the one from before, or that there is none, and gives the best that is there then.
/// The card is asked for it again, because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, best: u32, game: Option<&Game>) -> Result<u32, Trouble> {
    let best = read(files)?.best.map_or(best, |before| before.max(best));
    let table = game.and_then(|game| game.table.as_ref());
    let number = |key, number| Line::Field(key, Data::Number(number));
    let money = game.map(|game| number("Money", game.money));
    let round = table.into_iter().flat_map(|table| {
        [
            number("Bet", table.bet),
            Line::Field("Dealer", Data::Items(&table.dealer)),
            Line::Field("Player", Data::Items(&table.player)),
            Line::Field("Stays", Data::Switch(table.is_dealers)),
        ]
    });
    let lines = header(KINDS[0].name, 1).into_iter().chain([number("Best", best)]).chain(money).chain(round);
    save_lines(files, FILE, Over::Itself, lines)?;
    Ok(best)
}
