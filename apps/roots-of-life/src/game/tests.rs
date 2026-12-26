// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The keys are pressed one by one, and in the end the field has to be the same.
#[test]
fn a_game_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/roots_of_life").cases() {
        let mut random = Random::new(case.get("seed").parse().expect("a number"));
        let mut game = Game::new(Field::Wide, &mut random);
        let mut is_over = false;
        for key in case.get("keys").chars() {
            assert!(!is_over, "{}: it ended before the last key", case.name());
            match key {
                '<' => _ = game.go(Key::Left),
                '>' => _ = game.go(Key::Right),
                '^' => _ = game.go(Key::Up),
                'v' => _ = game.go(Key::Down),
                _ => is_over = game.press(&mut random) == Done::Over,
            }
        }
        let digits = |cells: &[Cell]| cells.iter().map(|cell| format!("{cell:x}")).collect::<String>();
        let field: Vec<String> = game.cells[..18].iter().map(|row| digits(row)).collect();
        let Piece { x, y, width, height, cells } = &game.piece;
        let piece: Vec<String> =
            cells[..usize::from(*height)].iter().map(|row| digits(&row[..usize::from(*width)])).collect();
        let mut water: Vec<_> = game.water.iter().flatten().map(|(x, y)| (y, x)).collect();
        water.sort();
        let ours = [
            ("score", game.score().to_string()),
            ("swaps", game.swaps.to_string()),
            ("over", u8::from(is_over).to_string()),
            ("field", field.join(" ")),
            ("piece", format!("{x} {y} {}", piece.join(" "))),
        ];
        let ours = ours.into_iter().chain(water.iter().map(|(y, x)| ("water", format!("{x} {y}"))));
        let theirs = case.fields().filter(|(field, _)| !matches!(*field, "seed" | "keys"));
        let theirs: Vec<_> = theirs.map(|(field, value)| (field, value.to_owned())).collect();
        assert_eq!(ours.collect::<Vec<_>>(), theirs, "{}", case.name());
    }
}
