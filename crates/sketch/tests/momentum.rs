// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Touch};
use oxiflipper_sketch::{Board, Grid, Shape};

/// The same keys leave the same drawing as in Momentum's Paint and Etch A Sketch.
#[test]
fn the_same_keys_draw_as_in_momentum() {
    for (app, cell) in [("paint", 4), ("etch", 2)] {
        let golden = oxiflipper_golden::open(&format!("apps/{app}"));
        assert!(!golden.cases().is_empty(), "{app}");
        for case in golden.cases() {
            let mut board = Board::new(Grid::new(cell, Shape::Wide));
            // There the pencil begins in the corner.
            (board.x, board.y) = (0, 0);
            for key in case.get("keys").chars() {
                board.touch(match key {
                    'u' => Touch::Press(Key::Up),
                    'd' => Touch::Press(Key::Down),
                    'l' => Touch::Press(Key::Left),
                    'r' => Touch::Press(Key::Right),
                    'U' => Touch::Repeat(Key::Up),
                    'D' => Touch::Repeat(Key::Down),
                    'L' => Touch::Repeat(Key::Left),
                    'R' => Touch::Repeat(Key::Right),
                    'o' => Touch::Press(Key::Ok),
                    'h' => Touch::Hold(Key::Ok),
                    _ => panic!("{key} is no key"),
                });
            }
            let name = format!("{app}, {}", case.name());
            assert_eq!(format!("{} {}", board.x, board.y), case.get("place"), "{name}");
            assert_eq!(u8::from(board.is_down).to_string(), case.get("draws"), "{name}");
            let paper = case.hex("paper");
            for (at, (x, y)) in board.grid.cells().enumerate() {
                let is_dark = paper[at / 8] & 0x80 >> (at % 8) != 0;
                assert_eq!(board.grid.is_dark(x, y), is_dark, "{name}: {x}, {y}");
            }
        }
    }
}
