// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_boards_that_momentum_deals_are_those_that_can_be_solved() {
    let golden = oxiflipper_golden::open("apps/game15");
    let deals: Vec<_> = golden.cases().iter().filter(|case| case.find("dealt").is_some()).collect();
    assert_eq!(deals.len(), 34);
    for case in deals {
        let tiles: Vec<u8> = case.get("board").split(' ').map(|tile| tile.parse().expect("a tile")).collect();
        let board = Board::new(tiles.try_into().expect("16 tiles"));
        assert_eq!(board.is_some(), case.get("dealt") == "1", "{}", case.name());
    }
}
