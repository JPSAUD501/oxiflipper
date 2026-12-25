// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The keys are pressed one by one, with the same time between them, and in the end the field has to be the same.
#[test]
fn a_game_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/bomberduck").cases() {
        let number = |field| case.get(field).parse::<u32>().expect("a number");
        let mut random = Random::new(number("seed"));
        let mut now = 100_000;
        let mut game = Game::new(number("from") as u16, now, &mut random);
        let mut is_over = false;
        for token in case.get("keys").split(' ') {
            let (wait, key) = token.split_at(token.len() - 1);
            now += if wait.is_empty() { STEP } else { wait.parse().expect("a number") };
            let act = match key {
                "U" => Some(Act::Go(Way::Up)),
                "D" => Some(Act::Go(Way::Down)),
                "L" => Some(Act::Go(Way::Left)),
                "R" => Some(Act::Go(Way::Right)),
                "O" => Some(Act::Plant),
                _ => None,
            };
            if is_over {
                // The key that begins again is already a step in it, and then it looks whether there is a way out.
                game.lay_out(now, &mut random);
                is_over = game.step(None, now, &mut random).end.is_some();
                while !game.has_way_out() {
                    game.lay_out(now, &mut random);
                }
            } else {
                is_over = game.step(act, now, &mut random).end.is_some();
            }
        }
        let place = |Place { x, y }| format!("{x} {y}");
        let walker = |walker: &Walker| format!("{} {}", place(walker.place), u8::from(walker.looks_right));
        let mut ours = vec![
            format!("level: {}", game.level),
            format!("over: {}", u8::from(is_over)),
            format!("duck: {}", walker(&game.duck)),
        ];
        let mut rows = game.cells.map(|row| row.map(|cell| char::from(b'0' + cell as u8)));
        for Bomb { place: Place { x, y }, .. } in &game.bombs {
            rows[usize::from(*y)][usize::from(*x)] = 'b';
        }
        ours.push(format!("field: {}", rows.map(|row| row.iter().collect::<String>()).join(" ")));
        ours.push(format!("exit: {}", place(game.exit)));
        ours.extend(game.enemies.iter().map(|enemy| format!("enemy: {} {}", walker(&enemy.walker), enemy.swallowed)));
        let age = |bomb: &Bomb| now - bomb.planted;
        ours.extend(game.bombs.iter().map(|bomb| format!("bomb: {} {}", place(bomb.place), age(bomb))));

        let is_told = |field: &str| !matches!(field, "seed" | "from" | "keys" | "won" | "died");
        let theirs = case.fields().filter(|(field, _)| is_told(field)).map(|(field, value)| {
            // How far a bomb is, is in its own line, and what burns is free.
            let is_field = field == "field";
            let value = if is_field { value.replace(['3', '4', '5'], "b").replace('6', "0") } else { value.to_owned() };
            format!("{field}: {value}")
        });
        assert_eq!(ours, theirs.collect::<std::vec::Vec<_>>(), "{}", case.name());
    }
}

/// In Momentum the second one is not there any more, until it goes off, too.
#[test]
fn a_bomb_beside_a_blast_is_still_in_the_way() {
    let mut random = Random::new(1);
    let mut game = Game::new(0, 0, &mut random);
    game.cells = [[Cell::Free; WIDTH as usize]; HEIGHT as usize];
    game.exit = Place { x: 11, y: 5 };
    game.enemies.clear();
    for (now, act) in [(0, Act::Plant), (1_000, Act::Go(Way::Right)), (1_100, Act::Plant)] {
        game.step(Some(act), now, &mut random);
    }
    for (now, way) in [(1_200, Way::Right), (1_300, Way::Right), (3_100, Way::Left), (3_200, Way::Left)] {
        assert_eq!(game.step(Some(Act::Go(way)), now, &mut random).end, None);
    }
    assert_eq!((game.bombs.len(), game.duck.place), (1, Place { x: 3, y: 1 }));
}
