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
    for (row, blocks) in game.field.iter().enumerate().take(WIDE.rows).skip(TOP) {
        for block in &blocks[..WIDE.columns] {
            let Some(Block { falls, look }) = block else {
                line.push('.');
                continue;
            };
            let look = if let Look::Whole(look) = look { look + 1 } else { 0 };
            write!(line, "{look}{}", char::from(b'a' + falls)).expect("there is room");
        }
        line.push_str(if row == game.floor() { "" } else { "/" });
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
        let mut game = Game::new(WIDE);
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

#[test]
fn a_key_moves_the_person_for_as_long_as_it_is_down() {
    let mut game = Game::new(WIDE);
    let mut random = Random::new(1);
    let mut walk = |game: &mut Game, steps: u8| {
        for _ in 0..steps {
            assert_ne!(game.step(&mut random), Happened::Hit);
        }
        game.person.column
    };
    game.press_side(Way::Left);
    assert_eq!(walk(&mut game, 3 * STRIDE), WIDE.columns / 2 - 3);
    // The other one as well, and then the first is still down.
    game.press_side(Way::Right);
    assert_eq!(walk(&mut game, STRIDE), WIDE.columns / 2 - 2);
    game.release_side(Way::Right);
    assert_eq!(walk(&mut game, 2 * STRIDE), WIDE.columns / 2 - 4);
    game.release_side(Way::Left);
    assert_eq!(walk(&mut game, 2 * STRIDE), WIDE.columns / 2 - 4);
}

/// In Momentum the display says when, so there is nothing to compare it with.
#[test]
fn what_is_left_of_a_box_goes_away_by_itself() {
    let mut game = Game::new(WIDE);
    let mut random = Random::new(1);
    game.field[WIDE.rows - 1][0] = Some(Block { falls: 0, look: Look::Broken });
    let steps = (0..100).take_while(|_| {
        game.step(&mut random);
        game.field[WIDE.rows - 1][0].is_some()
    });
    assert_eq!(steps.count(), usize::from(DUST) - 1);
}
