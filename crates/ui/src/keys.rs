// SPDX-License-Identifier: GPL-3.0-only

//! What is said about keys that work outside our screens: the reset of the chip, and the recovery. The chip hears the key
//! itself, as it is named with the device in landscape, and never what it means. So the same key has another name for who
//! holds the device another way, and whoever is told the wrong one holds a key that does nothing.

use oxiflipper_design::{Drawing, Key, Turn, drawing};

use crate::Both;

/// The two keys that start the chip again, whatever goes on.
pub const fn hold_to_restart(turn: Turn) -> Both {
    match turn.key(Key::Left) {
        Key::Up => Both("Hold Up and Back", "Segure Cima e Voltar"),
        Key::Right => Both("Hold Right and Back", "Segure Direita e Voltar"),
        _ => Both("Hold Left and Back", "Segure Esquerda e Voltar"),
    }
}

/// Where these two are as the device is held: the ring of the arrows, and Back beside it.
pub const fn held_to_restart(turn: Turn) -> Drawing<'static> {
    match turn {
        Turn::Landscape => LANDSCAPE,
        Turn::LeftHanded => LEFT_HANDED,
        Turn::Portrait => PORTRAIT,
    }
}

/// What the keys do in the recovery, which has no picture and only a light.
pub const fn in_the_recovery(turn: Turn) -> Both {
    match turn.key(Key::Left) {
        Key::Up => Both(
            "The display goes dark and the light turns blue.\n\n\
             OK installs from the SD card.\nUp waits for a computer.\nBack turns it off.\n\nIt ends by itself in 10\u{a0}min.",
            "A tela apaga e a luz fica azul.\n\n\
             OK instala do cartão SD.\nCima espera um computador.\nVoltar desliga.\n\nSai sozinho em 10\u{a0}min.",
        ),
        Key::Right => Both(
            "The display goes dark and the light turns blue.\n\n\
             OK installs from the SD card.\nRight waits for a computer.\nBack turns it off.\n\nIt ends by itself in 10\u{a0}min.",
            "A tela apaga e a luz fica azul.\n\n\
             OK instala do cartão SD.\nDireita espera um computador.\nVoltar desliga.\n\nSai sozinho em 10\u{a0}min.",
        ),
        _ => Both(
            "The display goes dark and the light turns blue.\n\n\
             OK installs from the SD card.\nLeft waits for a computer.\nBack turns it off.\n\nIt ends by itself in 10\u{a0}min.",
            "A tela apaga e a luz fica azul.\n\n\
             OK instala do cartão SD.\nEsquerda espera um computador.\nVoltar desliga.\n\nSai sozinho em 10\u{a0}min.",
        ),
    }
}

const LANDSCAPE: Drawing = drawing!(
    "......#######............."
    "....###.....###..........."
    "...##.........##.........."
    "..#.............#........."
    ".###............##........"
    ".####............#........"
    "######..###......##......."
    "########...#......#......."
    "#######.....#.....#......."
    "#######.....#.....#......."
    "#######.....#.....#......."
    "########...#......#......."
    "######..###......##......."
    ".####............#........"
    ".###............##...###.."
    "..#.............#...#####."
    "...##.........##...#######"
    "....###.....###....#######"
    "......#######......#######"
    "....................#####."
    ".....................###.."
);

const PORTRAIT: Drawing = drawing!(
    "........#######......"
    "......###########...."
    ".....#############..."
    "....#.###########.#.."
    "...##..#########..##."
    "...#....#######....#."
    "..##.....#####.....##"
    "..#......#...#......#"
    "..#.....#.....#.....#"
    "..#.....#.....#.....#"
    "..#.....#.....#.....#"
    "..#......#...#......#"
    "..##......###......##"
    "...#...............#."
    "...##.............##."
    "....#.............#.."
    ".....##.........##..."
    "......###.....###...."
    "........#######......"
    "..###................"
    ".#####..............."
    "#######.............."
    "#######.............."
    "#######.............."
    ".#####..............."
    "..###................"
);

const LEFT_HANDED: Drawing = drawing!(
    "..###....................."
    ".#####...................."
    "#######......#######......"
    "#######....###.....###...."
    "#######...##.........##..."
    ".#####...#.............#.."
    "..###...##............###."
    "........#............####."
    ".......##......###..######"
    ".......#......#...########"
    ".......#.....#.....#######"
    ".......#.....#.....#######"
    ".......#.....#.....#######"
    ".......#......#...########"
    ".......##......###..######"
    "........#............####."
    "........##............###."
    ".........#.............#.."
    "..........##.........##..."
    "...........###.....###...."
    ".............#######......"
);
