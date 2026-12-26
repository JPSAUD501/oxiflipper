// SPDX-License-Identifier: GPL-3.0-only

//! The game that is on, which table it is played by and the most money ever, in a file of our own. Momentum's Video
//! Poker keeps nothing, so there is no format to follow.

use oxiflipper_cards::Pile;
use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Random, Trouble, read_lines, save_lines};

use crate::{
    pays::Game,
    play::{CARDS, Play, Stage},
};

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Video Poker", versions: 1..=1, kind: () }];

#[derive(Default)]
pub struct Saved {
    pub best: Option<u32>,
    pub game: Option<Game>,
    pub play: Option<Play>,
}

/// Nothing when there is no file yet, or when what it says is not a game.
pub fn read(files: &mut dyn Files, random: &mut Random) -> Result<Saved, Trouble> {
    let mut start = Header::new(KINDS);
    let (mut best, mut game, mut money, mut most, mut bet) = (None, None, None, None, None);
    let (mut hand, mut held) = (Pile::<CARDS>::EMPTY, [false; CARDS]);
    let result = read_lines::<96>(files, FILE, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value;
        match field.key {
            "Best" => best = Some(value.numbers().one()?),
            "Game" => game = Game::ALL.into_iter().find(|game| game.name() == value.beginning()),
            "Money" => money = Some(value.numbers().one()?),
            "Most" => most = Some(value.numbers().one()?),
            "Bet" => bet = Some(value.numbers().one()?),
            "Hand" => hand.read(value)?,
            "Held" => held = value.numbers::<u8>().all::<CARDS>()?.map(|held| held > 0),
            _ => {}
        }
        Ok(())
    });
    if let Err(Fault::Card(trouble)) = result {
        return if trouble == Trouble::Gone { Ok(Saved::default()) } else { Err(trouble) };
    }
    if start.missing().is_some() {
        return Ok(Saved::default());
    }
    let mut play = None;
    if let (Ok(()), Some(money), Some(bet)) = (result, money, bet) {
        let mut saved = Play { money, most: most.unwrap_or(money).max(money), bet, stage: Stage::Bet };
        let is_right = match <[_; CARDS]>::try_from(&hand[..]) {
            Ok(hand) => bet > 0 && saved.put_back(hand, held, random),
            Err(_) => {
                // After a hand that lost, the bet may be more than what is left.
                saved.bet = bet.min(money);
                hand.is_empty() && saved.bet > 0
            }
        };
        play = is_right.then_some(saved);
    }
    Ok(Saved { best, game, play })
}

/// Saves the game in the place of the one from before, or that it is over, and gives the best that is there then. When
/// nothing was played, the one from before stays.
/// The card is asked for it again, because the one that was in when the app opened may be another one.
pub fn keep(
    files: &mut dyn Files,
    best: u32,
    game: Game,
    play: Option<&Play>,
    random: &mut Random,
) -> Result<u32, Trouble> {
    let before = read(files, random)?;
    let best = before.best.map_or(best, |before| before.max(best));
    let play = play.or(before.play.as_ref()).filter(|play| !play.is_over());
    let number = |key, number| Line::Field(key, Data::Number(number));
    let money = play.map(|play| [number("Money", play.money), number("Most", play.most), number("Bet", play.bet)]);
    let table = play.and_then(|play| match &play.stage {
        Stage::Hold { hand, held, .. } => {
            let mut cards = Pile::<CARDS>::EMPTY;
            hand.iter().for_each(|card| _ = cards.push(*card));
            Some((cards, held.map(u32::from)))
        }
        Stage::Bet | Stage::Paid { .. } => None,
    });
    let hand = table
        .iter()
        .flat_map(|(hand, held)| [Line::Field("Hand", Data::Items(hand)), Line::Field("Held", Data::Numbers(held))]);
    let lines = header(KINDS[0].name, 1)
        .into_iter()
        .chain([number("Best", best), Line::Field("Game", Data::Text(game.name()))]);
    save_lines(files, FILE, Over::Itself, lines.chain(money.into_iter().flatten()).chain(hand))?;
    Ok(best)
}
