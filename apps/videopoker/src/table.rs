// SPDX-License-Identifier: GPL-3.0-only

//! The picture of the table: five cards in a row, the money over them, and what the keys do under them.

use oxiflipper_cards::{Face, Look, draw};
use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Line, Weight};
use oxiflipper_kit::{Mark, draw_key};

use crate::{
    pays::Game,
    play::{CARDS, Play, Stage},
    words::{Words, dollars},
};

struct Places {
    look: Look,
    first: Area,
    /// From one card to the next.
    pitch: i32,
    /// What is under the cards.
    rest: Area,
}

impl Places {
    fn new(canvas: &Canvas<'_>) -> Self {
        if canvas.is_portrait() {
            let (first, rest) = (Area::new(0, 43, 12, 30), Area::new(0, 81, 64, 47));
            Self { look: Look::Tall, first, pitch: 13, rest }
        } else {
            let (first, rest) = (Area::new(0, 12, 24, 34), Area::new(0, 53, 128, 11));
            Self { look: Look::Large, first, pitch: 26, rest }
        }
    }

    fn card(&self, at: usize) -> Area {
        Area { x: self.first.x + at as i32 * self.pitch, ..self.first }
    }
}

pub fn draw_table(play: &Play, game: Game, words: &Words, canvas: &mut Canvas<'_>) {
    let places = Places::new(canvas);
    let is_tall = canvas.is_portrait();
    draw_money(play, words, canvas);
    let (hand, held) = match &play.stage {
        Stage::Bet => (None, [false; CARDS]),
        Stage::Hold { hand, held, .. } | Stage::Paid { hand, held, .. } => (Some(hand), *held),
    };
    for (at, is_held) in held.into_iter().enumerate() {
        let place = places.card(at);
        draw(canvas, place, hand.map_or(Face::Down, |hand| Face::Up(hand[at])), places.look);
        if is_held {
            canvas.select(place);
        }
    }
    let rest = &mut canvas.part(places.rest);
    match &play.stage {
        Stage::Bet => draw_keys([(Mark::Up, words.all_in), (Mark::Ok, words.deal)], rest),
        Stage::Hold { selected, .. } => {
            draw_keys([(Mark::Down, words.draw), (Mark::Ok, words.hold)], rest);
            draw_cursor(places.card(*selected), canvas);
        }
        Stage::Paid { is, .. } => {
            let (name, times) = (words.hand(*is), game.pays(*is));
            let won = dollars(play.bet.saturating_mul(times));
            let middle = rest.width() / 2;
            if times == 0 {
                let (x, align) = if is_tall { (middle, Align::Center) } else { (1, Align::Left) };
                rest.write(name, x, 1, align, Weight::Regular);
            } else if is_tall {
                rest.write(name, middle, 1, Align::Center, Weight::Regular);
                let times = Line::from_format(format_args!("{times}x"));
                rest.write(times.as_str(), middle, 2 + LINE, Align::Center, Weight::Regular);
                rest.write(won.as_str(), middle, 3 + 2 * LINE, Align::Center, Weight::Bold);
                rest.select(Area::new(0, 0, rest.width(), 3 * LINE + 4));
            } else {
                let won = Line::from_format(format_args!("{times}x {}", won.as_str()));
                rest.write(name, 3, 1, Align::Left, Weight::Regular);
                rest.write(won.as_str(), rest.width() - 3, 1, Align::Right, Weight::Bold);
                rest.select(rest.area());
            }
            if is_tall {
                draw_key(rest, (Mark::Ok, words.next), middle, rest.height() - LINE, Align::Center);
            } else if times == 0 {
                draw_key(rest, (Mark::Ok, words.next), rest.width() - 1, 1, Align::Right);
            }
        }
    }
}

fn draw_money(play: &Play, words: &Words, canvas: &mut Canvas<'_>) {
    let (money, bet) = (dollars(play.money), dollars(play.bet));
    let right = canvas.width() - 1;
    let is_open = matches!(play.stage, Stage::Bet);
    if canvas.is_portrait() {
        // Large numbers do not fit beside their names.
        canvas.write(words.money, 1, 0, Align::Left, Weight::Regular);
        canvas.write(money.as_str(), right, LINE, Align::Right, Weight::Bold);
        canvas.write(words.bet, 1, 2 * LINE, Align::Left, Weight::Regular);
        let (edge, y) = (if is_open { right - 6 } else { right }, 3 * LINE);
        canvas.write(bet.as_str(), edge, y, Align::Right, Weight::Regular);
        if is_open {
            draw_arrow(canvas, right - 3, y + 1, true);
            draw_arrow(canvas, edge - Weight::Regular.width(bet.as_str()) - 6, y + 1, false);
        }
        return;
    }
    canvas.write(money.as_str(), right, 1, Align::Right, Weight::Bold);
    canvas.write(words.bet, 1, 1, Align::Left, Weight::Regular);
    let x = Weight::Regular.width(words.bet) + 6;
    let beside = if is_open { 6 } else { 0 };
    canvas.write(bet.as_str(), x + beside, 1, Align::Left, Weight::Regular);
    if is_open {
        draw_arrow(canvas, x, 2, false);
        draw_arrow(canvas, x + beside + Weight::Regular.width(bet.as_str()) + 3, 2, true);
    }
}

/// Beside each other, or under each other in portrait. What OK does comes last.
fn draw_keys(keys: [(Mark, &str); 2], canvas: &mut Canvas<'_>) {
    let (right, bottom) = (canvas.width() - 1, canvas.height());
    if canvas.is_portrait() {
        for (at, key) in keys.into_iter().enumerate() {
            let y = bottom - (2 - at as i32) * (LINE + 2);
            draw_key(canvas, key, canvas.width() / 2, y, Align::Center);
        }
    } else {
        draw_key(canvas, keys[0], 1, 1, Align::Left);
        draw_key(canvas, keys[1], right, 1, Align::Right);
    }
}

/// Under the card, and it points at it.
fn draw_cursor(card: Area, canvas: &mut Canvas<'_>) {
    let middle = card.x + card.width / 2;
    for row in 0..4 {
        canvas.fill(Area::new(middle - 1 - row, card.bottom() + 1 + row, 2 + 2 * row, 1), Ink::Dark);
    }
}

fn draw_arrow(canvas: &mut Canvas<'_>, x: i32, y: i32, is_right: bool) {
    for column in 0..3 {
        let half = if is_right { 2 - column } else { column };
        canvas.fill(Area::new(x + column, y + 3 - half, 1, 1 + 2 * half), Ink::Dark);
    }
}
