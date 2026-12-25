// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The moves are played one by one, with the same pieces, and in the end the field has to be the same.
#[test]
fn a_game_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/tetris");
    for case in golden.cases() {
        let mut pieces = case.get("pieces").bytes().map(|number| Shape::ALL[usize::from(number - b'0')]);
        let mut random = Random::new(1);
        let mut game = Game::new(&mut random);
        game.piece = Piece::new(pieces.next().expect("a first piece"));
        game.next = pieces.next().expect("a second piece");
        let mut is_over = false;
        for step in case.get("moves").chars() {
            assert!(!is_over, "{}: it ended before the last move", case.name());
            match step {
                '<' => _ = game.slide(-1),
                '>' => _ = game.slide(1),
                '@' => _ = game.turn(),
                _ => match game.fall(&mut random) {
                    Fell::Further => {}
                    Fell::Landed => game.next = pieces.next().expect("one more piece"),
                    Fell::Over => is_over = true,
                },
            }
        }
        if !is_over {
            for (x, y) in game.piece.cells {
                game.rows[y as usize] |= 1 << x;
            }
        }
        let rows: Vec<String> = game.rows.iter().map(|row| format!("{row:x}")).collect();
        let ours = format!("{} {} {} {}", game.lines, game.pace, u8::from(is_over), rows.join(" "));
        let theirs = ["lines", "pace", "over", "rows"].map(|field| case.get(field)).join(" ");
        assert_eq!(ours, theirs, "{}", case.name());
    }
}
