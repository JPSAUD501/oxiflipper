// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Write;

use super::*;

/// As tools/codes/heap_defence.c says it.
fn seen(game: &Game, is_hit: bool) -> String {
    let Person { column, row, leap, walk, .. } = game.person;
    let (way, walked) = walk.map_or((0, 0), |(way, steps)| (if way == Way::Left { -1 } else { 1 }, steps));
    let (leaps, leaped) = match leap {
        Leap::None => (0, 0),
        Leap::Up(steps) => (1, steps),
        Leap::Down(steps) => (-1, steps),
    };
    let (rows, is_hit) = (game.rows, u8::from(is_hit));
    let mut line = format!("{rows} {is_hit} {column},{row},{way},{leaped},{walked},{leaps} ");
    for (row, blocks) in game.field.iter().enumerate().skip(TOP) {
        for block in blocks {
            let Some(Block { falls, look }) = block else {
                line.push('.');
                continue;
            };
            let look = if let Look::Whole(look) = look { look + 1 } else { 0 };
            write!(line, "{look}{}", char::from(b'a' + falls)).expect("there is room");
        }
        line.push_str(if row == FLOOR { "" } else { "/" });
    }
    line
}

#[test]
fn a_game_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/heap_defence").cases() {
        let mut boxes = case.get("boxes").split(' ').map(|name| {
            let mut digits = name.chars().map(|digit| digit.to_digit(16).expect("a digit"));
            (digits.next().expect("a column") as usize, digits.next().expect("a kind") as u8 - 1)
        });
        let mut theirs = case.all("seen");
        let mut game = Game::new();
        let (mut steps, mut is_hit) = (0, false);
        for key in case.get("moves").chars() {
            match key {
                'U' => game.press_up(),
                'L' => game.press_side(Way::Left),
                'R' => game.press_side(Way::Right),
                '*' => game.sweep_broken(),
                _ => {
                    is_hit = game.advance(|_| Some(boxes.next().expect("one more box"))) == Happened::Hit;
                    steps += 1;
                    if steps % 16 == 0 {
                        assert_eq!(Some(seen(&game, is_hit).as_str()), theirs.next(), "{} at {steps}", case.name());
                    }
                }
            }
        }
        if let Some(last) = theirs.next() {
            assert_eq!(seen(&game, is_hit), last, "the end of {}", case.name());
        }
    }
}
