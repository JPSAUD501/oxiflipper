// SPDX-License-Identifier: GPL-3.0-only

//! A chip that somebody makes up, as a master sees it.

use oxiflipper_ibutton::{Chip, Command, Told};

use crate::rom;
use crate::shared::Reader;

const PLAIN: Command<'_> = Command { code: 0, takes: 0, says: &[], is_addressed: false };

fn thermometer() -> Reader<Chip> {
    let commands = [
        Command { code: 0x44, ..PLAIN },
        Command { code: 0x4E, takes: 3, ..PLAIN },
        Command { code: 0xBE, says: &[0x50, 0x05, 0x4B], ..PLAIN },
        Command { code: 0xF0, takes: 2, says: &[1, 2, 3, 4], is_addressed: true },
    ];
    Reader::at(Chip::new(rom(0x28, [1, 2, 3, 4, 5, 6]), true, &commands).expect("it has room"))
}

fn told(reader: &mut Reader<Chip>) -> Vec<(u8, Vec<u8>)> {
    let next = |told: Told| (told.code, told.bytes().to_vec());
    std::iter::from_fn(|| reader.key.told().map(next)).collect()
}

#[test]
fn a_made_up_chip_does_what_it_was_told_to_know() {
    let mut reader = thermometer();
    reader.tell(&[0x33]);
    assert_eq!(reader.read(8), rom(0x28, [1, 2, 3, 4, 5, 6]).0);
    // Once its number was read it is the one that is meant.
    reader.write(&[0xBE]);
    assert_eq!(reader.read(4), [0x50, 0x05, 0x4B, 0xFF]);

    reader.tell(&[0xCC, 0x4E, 1, 2, 3]);
    assert!(reader.key.say(0xBE, &[0x91, 0x01]));
    assert!(!reader.key.say(0xBE, &[0; 4]), "there is no room for more than at first");
    assert!(!reader.key.say(0x99, &[]));
    reader.tell(&[0xCC, 0xBE]);
    assert_eq!(reader.read(3), [0x91, 0x01, 0xFF]);

    reader.tell(&[0xCC, 0xF0, 2, 0]);
    assert_eq!(reader.read(3), [3, 4, 0xFF]);
    let expected = [(0xBE, vec![]), (0x4E, vec![1, 2, 3]), (0xBE, vec![]), (0xF0, vec![2, 0])];
    assert_eq!(told(&mut reader), expected);

    // What it does not know, and what was not finished.
    reader.tell(&[0xCC, 0x12, 0x44]);
    reader.tell(&[0xCC, 0x4E, 7]);
    reader.tell(&[0x3C]);
    (reader.one, reader.zero, reader.reset) = (1, 8, 70);
    reader.write(&[0xBE]);
    assert_eq!(reader.read(1), [0x91]);
    assert_eq!(told(&mut reader), [(0x4E, vec![7]), (0xBE, vec![])]);
    assert!(!reader.key.has_lost());
}

#[test]
fn a_chip_that_does_not_fit_is_none() {
    let number = rom(0x28, [0; 6]);
    let is_one = |commands: &[Command<'_>]| Chip::new(number, false, commands).is_some();
    assert!(is_one(&[Command { says: &[0; Chip::SAYS], ..PLAIN }]));
    assert!(!is_one(&[Command { says: &[0; Chip::SAYS + 1], ..PLAIN }]));
    assert!(!is_one(&[PLAIN; 2]), "one command cannot do two things");
    assert!(!is_one(&[Command { takes: 1, is_addressed: true, ..PLAIN }]));
    assert!(!is_one(&[Command { takes: 17, ..PLAIN }]));
    let many: Vec<Command<'_>> = (0..9).map(|code| Command { code, ..PLAIN }).collect();
    assert!(!is_one(&many));
}
