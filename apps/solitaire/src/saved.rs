// SPDX-License-Identifier: GPL-3.0-only

//! The game that is not over yet and the best time, in a file of our own. Momentum's Solitaire keeps nothing, so there
//! is no format to follow.

use oxiflipper_cards::Card;
use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::game::{COLUMNS, HOMES, Table};

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Solitaire", versions: 1..=1, kind: () }];
const HOME: [&str; HOMES] = ["Home 1", "Home 2", "Home 3", "Home 4"];
const COLUMN: [&str; COLUMNS] = ["Column 1", "Column 2", "Column 3", "Column 4", "Column 5", "Column 6", "Column 7"];

/// The times are in seconds.
#[derive(Default)]
pub struct Saved {
    pub best: Option<u32>,
    pub game: Option<(Table, u32)>,
}

/// Nothing when there is no file yet, or when what it says is not a game.
pub fn read(files: &mut dyn Files) -> Result<Saved, Trouble> {
    let mut start = Header::new(KINDS);
    let (mut best, mut time, mut table) = (None, None, Table::EMPTY);
    let result = read_lines::<160>(files, FILE, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value;
        match field.key {
            "Best" => best = Some(value.numbers().one()?),
            "Time" => time = Some(value.numbers().one()?),
            "Stock" => table.stock.read(value)?,
            "Waste" => table.waste.read(value)?,
            "Hidden" => {
                let hidden = value.numbers::<u8>().all::<COLUMNS>()?;
                table.columns.iter_mut().zip(hidden).for_each(|(column, hidden)| column.hidden = hidden.into());
            }
            key => {
                if let Some(home) = HOME.iter().position(|name| *name == key) {
                    table.homes[home] = value.beginning().parse::<Card>().ok();
                } else if let Some(column) = COLUMN.iter().position(|name| *name == key) {
                    table.columns[column].cards.read(value)?;
                }
            }
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => {
            let game = time.filter(|_| table.is_whole() && !table.is_solved()).map(|time| (table, time));
            Ok(Saved { best, game })
        }
        Ok(()) | Err(Fault::Card(Trouble::Gone)) => Ok(Saved::default()),
        // Something in the game is wrong, and the best may still be right.
        Err(Fault::Content(_)) => Ok(Saved { best: best.filter(|_| start.missing().is_none()), game: None }),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves the game in the place of the one from before, or that there is none, and gives the best time that is there
/// then. The card is asked for it again, because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, best: Option<u32>, game: Option<(&Table, u32)>) -> Result<Option<u32>, Trouble> {
    let before = read(files)?;
    let best = best.into_iter().chain(before.best).min();
    if game.is_none() && before.game.is_none() && best == before.best {
        return Ok(best);
    }
    let number = |key, number: Option<u32>| number.map(|number| Line::Field(key, Data::Number(number)));
    let table = game.map(|(table, _)| {
        // What is in the hand has no place in the file.
        let mut table = *table;
        table.put_back();
        table
    });
    let time = number("Time", game.map(|(_, time)| time));
    let hidden = table.as_ref().map(|table| table.columns.map(|column| column.hidden as u32));
    let homes = table.as_ref().map(|table| table.homes);
    let game = table.iter().flat_map(|table| {
        let piles = [Line::Field("Stock", Data::Items(&table.stock)), Line::Field("Waste", Data::Items(&table.waste))];
        let columns = COLUMN.iter().zip(&table.columns);
        piles.into_iter().chain(columns.map(|(key, column)| Line::Field(*key, Data::Items(&column.cards))))
    });
    let hidden = hidden.iter().map(|hidden| Line::Field("Hidden", Data::Numbers(hidden)));
    let homes = homes.iter().flat_map(|homes| HOME.iter().zip(homes));
    let homes = homes.filter_map(|(key, card)| Some(Line::Field(*key, Data::Items(card.as_ref()?))));
    let lines = header(KINDS[0].name, 1).into_iter().chain(number("Best", best)).chain(time);
    save_lines(files, FILE, Over::Itself, lines.chain(game).chain(hidden).chain(homes))?;
    Ok(best)
}
