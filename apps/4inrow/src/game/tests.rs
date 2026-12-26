// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Each of the 69 lines of four, draws, wins with the last piece and full columns. The marker goes as in Momentum.
#[test]
fn games_go_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/4inrow");
    // Where nothing is pressed there is nothing to compare.
    for case in golden.cases().iter().filter(|case| case.name() != "nothing pressed") {
        let keys = case.get("keys");
        let (mut game, mut column, mut score) = (Game::new(), 3, [0, 0]);
        let mut says = Vec::new();
        for (at, key) in keys.chars().enumerate() {
            match key {
                '<' => column = column.max(1) - 1,
                '>' => column = (column + 1).min(COLUMNS - 1),
                'o' => _ = game.drop(column),
                _ => {}
            }
            let Some(end) = game.end() else { continue };
            // The one that says that the key is held was read as well.
            let read = at + 1 + usize::from(keys[at + 1..].starts_with('+'));
            says.push(match end {
                End::Won(player) => {
                    score[player as usize] += 1;
                    format!("Player_{player:?}_win!@{read}")
                }
                End::Draw => format!("Draw!_O_o@{read}"),
            });
            (game, column) = (Game::new(), 3);
        }
        let letter = |place| game.at(place).map_or(String::from("."), |player| format!("{player:?}"));
        let row = |row| (0..COLUMNS).map(|column| letter(Place { column, row })).collect::<String>();
        let board: Vec<String> = (0..ROWS).rev().map(row).collect();
        assert_eq!(says, case.all("says").collect::<Vec<_>>(), "{}", case.name());
        let ours = format!("{} {} {:?} {}-{}", board.join("/"), column + 1, game.turn(), score[0], score[1]);
        let theirs = ["board", "at", "turn", "score"].map(|field| case.get(field)).join(" ");
        assert_eq!(ours, theirs, "{}", case.name());
    }
}

#[test]
fn a_piece_between_two_threes_marks_all_seven() {
    let mut game = Game::new();
    for column in [0, 0, 1, 1, 2, 2, 4, 4, 5, 5, 6, 6, 3] {
        assert!(game.drop(column));
    }
    assert_eq!(game.end(), Some(End::Won(Player::X)));
    assert!((0..COLUMNS).all(|column| game.is_in_line(Place { column, row: 0 })));
    assert!((0..COLUMNS).all(|column| !game.is_in_line(Place { column, row: 1 })));
}
