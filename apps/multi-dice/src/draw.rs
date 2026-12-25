// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Align, Area, Canvas, Drawing, Ink, LINE, Line, NUMERAL_HEIGHT, ROW, Weight, drawing, numerals_width, wrap,
};
use oxiflipper_table::{Mark, draw_die, draw_foot, draw_mark};

use crate::{
    MultiDice,
    kind::{Card, Fell, Kind, MOST, Suit},
    words::Words,
};

/// What is on the screen while it is not a list.
pub fn draw(app: &MultiDice, words: &Words, canvas: &mut Canvas<'_>) {
    let kind = app.kind();
    let action = match kind {
        Kind::Die(_) | Kind::Dare => words.roll,
        Kind::War => words.draw,
        Kind::Ball | Kind::DevilBall => words.shake,
    };
    let result = Line::from_format(format_args!("{} {}", words.result, app.results));
    let area = Area { height: canvas.height(), ..canvas.area() };
    let foot = draw_foot(&mut canvas.part(area), &[(Mark::Ok, action)]);
    let mut room = Area { height: foot, ..area };
    draw_head(app, words, canvas, &mut room);
    let fell = app.fell();
    if fell.is_some() && app.rolling.is_none() {
        // It stands for the time of the roll that Momentum shows: the same number twice is not the same result.
        if canvas.is_portrait() {
            let line = room.take_bottom(LINE);
            canvas.write(result.as_str(), line.width / 2, line.y, Align::Center, Weight::Regular);
        } else {
            canvas.write(result.as_str(), 2, foot + 3, Align::Left, Weight::Regular);
        }
    } else if canvas.is_portrait() {
        room.take_bottom(LINE);
    }
    match (kind, fell) {
        (Kind::Die(faces), fell) => {
            let mut dice = [None; MOST as usize];
            if let Some(Fell::Dice(fallen)) = fell {
                dice = fallen;
            }
            let count = if fell.is_some() { dice.iter().flatten().count() } else { app.count.into() };
            draw_dice(&dice[..count], faces, app.rolling.is_none(), canvas, room);
        }
        (Kind::War, fell) => {
            let cards = if let Some(Fell::Cards(cards)) = fell { cards.map(Some) } else { [None; 2] };
            draw_cards(cards, app, words, canvas, room);
        }
        // Nobody can read what changes this fast.
        (_, Some(_)) if app.rolling.is_some() => draw_wait(app.rolling.as_ref().map_or(0, |it| it.steps), canvas, room),
        (Kind::Ball, Some(Fell::Answer(at))) => draw_text(&[words.answers[at]], Weight::Bold, canvas, room),
        (Kind::DevilBall, Some(Fell::Answer(at))) => draw_text(&[words.devil_answers[at]], Weight::Bold, canvas, room),
        (Kind::Dare, Some(Fell::Dare(parts))) => {
            let [who, what, how, then] = [0, 1, 2, 3].map(|part| words.dares[part][parts[part]]);
            draw_text(&[who, what, how, then], Weight::Regular, canvas, room);
        }
        (Kind::Ball, _) => draw_text(&[words.ask_ball], Weight::Regular, canvas, room),
        (Kind::DevilBall, _) => draw_text(&[words.ask_devil], Weight::Regular, canvas, room),
        (Kind::Dare, _) => draw_text(&[words.ask_dare], Weight::Regular, canvas, room),
    }
}

pub fn name(kind: Kind, words: &Words) -> Line {
    match kind {
        Kind::Die(faces) => Line::from_format(format_args!("d{faces}")),
        Kind::War => Line::from_format(format_args!("{}", words.war)),
        Kind::Ball => Line::from_format(format_args!("{}", words.ball)),
        Kind::DevilBall => Line::from_format(format_args!("{}", words.devil_ball)),
        Kind::Dare => Line::from_format(format_args!("{}", words.dare)),
    }
}

/// The kind, and how many of them, each with the keys that change it.
fn draw_head(app: &MultiDice, words: &Words, canvas: &mut Canvas<'_>, room: &mut Area) {
    let name = name(app.kind(), words);
    let width = 2 * (3 + 4) + Weight::Bold.width(name.as_str());
    let mut line = room.take_top(ROW);
    let start = if canvas.is_portrait() { (canvas.width() - width) / 2 } else { 2 };
    draw_mark(canvas, Mark::Left, start, 2);
    canvas.write(name.as_str(), start + 7, 2, Align::Left, Weight::Bold);
    draw_mark(canvas, Mark::Right, start + width - 3, 2);
    if !matches!(app.kind(), Kind::Die(_)) {
        return;
    }
    let count = Line::from_format(format_args!("{} {}", app.count, words.dice[usize::from(app.count > 1)]));
    let width = 5 + 4 + Weight::Regular.width(count.as_str());
    let start = if canvas.is_portrait() {
        line = room.take_top(ROW);
        (canvas.width() - width) / 2
    } else {
        canvas.width() - width - 2
    };
    draw_mark(canvas, Mark::UpDown, start, line.y + 2);
    canvas.write(count.as_str(), start + 9, line.y + 2, Align::Left, Weight::Regular);
}

/// One die is as large as there is room for. More of them are small, with their sum over them once they lie still.
fn draw_dice(dice: &[Option<u8>], faces: u8, is_still: bool, canvas: &mut Canvas<'_>, room: Area) {
    if let [die] = dice {
        let size = if faces == 6 { 27 } else { 39 };
        let place = room.center(size, 27);
        if faces == 6 {
            return draw_die(canvas, place.x, place.y, size, *die, false);
        }
        canvas.outline(place);
        let Some(die) = die else { return };
        let text = Line::from_format(format_args!("{die}"));
        let inner = place.center(numerals_width(text.as_str()), NUMERAL_HEIGHT);
        return canvas.write_numerals(text.as_str(), inner.x, inner.y);
    }
    const HEIGHT: i32 = 14;
    const AIR: i32 = 3;
    let in_a_row = if canvas.is_portrait() { 3 } else { MOST.into() };
    let width = if faces == 6 { HEIGHT } else { 19 };
    let rows = dice.len().div_ceil(in_a_row) as i32;
    let sum: u32 = dice.iter().flatten().map(|die| u32::from(*die)).sum();
    let place = room.center(0, NUMERAL_HEIGHT + 2 * AIR + rows * (HEIGHT + AIR) - AIR);
    if is_still && sum > 0 {
        let text = Line::from_format(format_args!("{sum}"));
        canvas.write_numerals(text.as_str(), (canvas.width() - numerals_width(text.as_str())) / 2, place.y);
    }
    let mut y = place.y + NUMERAL_HEIGHT + 2 * AIR;
    for row in dice.chunks(in_a_row) {
        let air = if canvas.is_portrait() { 2 } else { AIR.min((canvas.width() - 6 * width) / 6) };
        let mut x = (canvas.width() - row.len() as i32 * (width + air) + air) / 2;
        for die in row {
            if faces == 6 {
                draw_die(canvas, x, y, HEIGHT, *die, false);
            } else {
                canvas.outline(Area::new(x, y, width, HEIGHT));
                if let Some(die) = die {
                    let text = Line::from_format(format_args!("{die}"));
                    let start = x + (width - Weight::Regular.width(text.as_str())) / 2;
                    canvas.write(text.as_str(), start, y + 3, Align::Left, Weight::Regular);
                }
            }
            x += width + air;
        }
        y += HEIGHT + AIR;
    }
}

/// A half for each player: the card, how many draws they won, and their name, which is dark for the one that won.
fn draw_cards(cards: [Option<Card>; 2], app: &MultiDice, words: &Words, canvas: &mut Canvas<'_>, room: Area) {
    const WIDTH: i32 = 21;
    const HEIGHT: i32 = 25;
    for at in 0..2_u8 {
        let place = usize::from(at);
        let half = if canvas.is_portrait() {
            Area { y: room.y + i32::from(at) * room.height / 2, height: room.height / 2, ..room }
        } else {
            Area { x: i32::from(at) * room.width / 2, width: room.width / 2, ..room }
        };
        let whole = half.center(2 * WIDTH + 6, HEIGHT + 2 + LINE);
        let card = Area::new(whole.x, whole.y, WIDTH, HEIGHT);
        canvas.outline(card);
        match cards[place] {
            Some(it) => {
                canvas.write(it.rank(), card.x + 3, card.y + 3, Align::Left, Weight::Bold);
                let suit = suit(it.suit());
                canvas.draw(suit, card.right() - suit.width() - 3, card.bottom() - suit.height() - 3);
            }
            None => canvas.outline(card.inset(3, 3)),
        }
        let won = Line::from_format(format_args!("{}", app.score[place]));
        let score = Area::new(card.right() + 2, card.y, half.right() - card.right() - 2, HEIGHT);
        if numerals_width(won.as_str()) <= score.width {
            let digits = score.center(numerals_width(won.as_str()), NUMERAL_HEIGHT);
            canvas.write_numerals(won.as_str(), digits.x, digits.y);
        } else {
            canvas.write(won.as_str(), score.x + 1, score.y + 9, Align::Left, Weight::Regular);
        }
        let player = Line::from_format(format_args!("{} {}", words.player, at + 1));
        let width = Weight::Regular.width(player.as_str());
        let name = half.center(width, 0).x;
        canvas.write(player.as_str(), name, card.bottom() + 3, Align::Left, Weight::Regular);
        if app.rolling.is_none() && cards[place] > cards[1 - place] {
            canvas.fill(Area::new(name - 2, card.bottom() + 1, width + 4, LINE), Ink::Flip);
        }
    }
}

const fn suit(suit: Suit) -> &'static Drawing {
    match suit {
        Suit::Hearts => {
            const {
                &drawing!(
                    ".##...##."
                    "####.####"
                    "#########"
                    "#########"
                    ".#######."
                    "..#####.."
                    "...###..."
                    "....#...."
                )
            }
        }
        Suit::Clubs => {
            const {
                &drawing!(
                    "...###..."
                    "...###..."
                    ".#######."
                    "###.#.###"
                    "#########"
                    ".##.#.##."
                    "....#...."
                    "...###..."
                )
            }
        }
        Suit::Diamonds => {
            const {
                &drawing!(
                    "....#...."
                    "...###..."
                    "..#####.."
                    ".#######."
                    ".#######."
                    "..#####.."
                    "...###..."
                    "....#...."
                )
            }
        }
        Suit::Spades => {
            const {
                &drawing!(
                    "....#...."
                    "...###..."
                    "..#####.."
                    ".#######."
                    "#########"
                    "###.#.###"
                    "....#...."
                    "...###..."
                )
            }
        }
    }
}

/// Something is on its way: up to three dots.
fn draw_wait(steps: u32, canvas: &mut Canvas<'_>, room: Area) {
    let place = room.center(19, 5);
    for dot in 0..=(steps % 3) as i32 {
        canvas.fill(Area::new(place.x + 7 * dot, place.y, 5, 5), Ink::Dark);
    }
}

fn draw_text(parts: &[&str], weight: Weight, canvas: &mut Canvas<'_>, room: Area) {
    let mut room = room.inset(2, 0);
    let count: i32 = parts.iter().map(|part| wrap(part, room.width, weight).count() as i32).sum();
    room.take_top((room.height - count * LINE).max(0) / 2);
    for part in parts {
        let lines = canvas.write_lines(*part, room, Align::Center, weight);
        room.take_top(lines * LINE);
    }
}
