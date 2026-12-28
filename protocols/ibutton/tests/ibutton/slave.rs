// SPDX-License-Identifier: GPL-3.0-only

//! What a reader gets from an emulated key, against the examples and the tables in the datasheets.

use oxiflipper_edges::Key;
use oxiflipper_ibutton::{Dallas, Hold, Rom, Served};

use crate::shared::Reader;
use crate::{pattern, rom};

impl<K: Key> Reader<K> {
    /// A reset, and then these bytes.
    pub fn tell(&mut self, bytes: &[u8]) {
        assert!(self.reset().is_some());
        self.write(bytes);
    }
}

/// "Memory function example" of the datasheet of the DS1996, at both speeds.
#[test]
fn a_reader_writes_to_a_ds1996_as_in_its_datasheet() {
    for is_fast in [false, true] {
        let mut memory = pattern(8192);
        let mut expected = memory.clone();
        expected[0x26..0x28].copy_from_slice(&[0xBE, 0xEF]);
        let mut reader = Reader::new(Dallas::of(rom(0x0C, [1, 2, 3, 4, 5, 6])), &mut memory);
        if is_fast {
            reader.tell(&[0x3C]);
            (reader.one, reader.zero, reader.reset) = (2, 6, 79);
        }
        reader.tell(&[0xCC, 0x0F, 0x26, 0x00, 0xBE, 0xEF]);
        reader.tell(&[0xCC, 0xAA]);
        assert_eq!(reader.read(5), [0x26, 0x00, 0x07, 0xBE, 0xEF]);
        reader.tell(&[0xCC, 0x55, 0x26, 0x00, 0x07]);
        // "A logic 0 will be transmitted after the data has been copied."
        assert!(!reader.read_bit());
        assert_eq!(reader.key.news(), Some(Served::Changed));
        reader.tell(&[0xCC, 0xAA]);
        assert_eq!(reader.read(3), [0x26, 0x00, 0x87], "the copy was accepted");
        reader.tell(&[0xCC, 0xF0, 0x00, 0x00]);
        assert_eq!(reader.read(8192), expected);
        assert_eq!(reader.read(2), [0xFF, 0xFF], "past the end there are only ones");
    }
}

/// The same example of the datasheet of the DS2430A, which is the chip in a DS1971.
#[test]
fn a_reader_writes_to_a_ds1971_as_in_its_datasheet() {
    let mut memory = pattern(32);
    let mut expected = memory.clone();
    expected[6..8].copy_from_slice(&[0xBE, 0xEF]);
    let mut reader = Reader::new(Dallas::of(rom(0x14, [1, 2, 3, 4, 5, 6])), &mut memory);
    // "If one intends to copy the entire data memory to the scratchpad without reading data, a starting address is not
    // required."
    reader.tell(&[0xCC, 0xF0]);
    reader.tell(&[0xCC, 0x0F, 0x06, 0xBE, 0xEF]);
    reader.tell(&[0xCC, 0xAA, 0x06]);
    assert_eq!(reader.read(2), [0xBE, 0xEF]);
    reader.tell(&[0xCC, 0x55, 0xA5]);
    reader.tell(&[0xCC, 0xF0, 0x00]);
    assert_eq!(reader.read(32), expected);
    assert_eq!(reader.read(2), expected[..2], "the address wraps around");
}

#[test]
fn a_wrong_pattern_copies_nothing() {
    let mut memory = pattern(128);
    let mut reader = Reader::new(Dallas::of(rom(0x08, [1, 2, 3, 4, 5, 6])), &mut memory);
    reader.tell(&[0xCC, 0x0F, 0x20, 0x00, 1, 2, 3]);
    reader.tell(&[0xCC, 0x55, 0x20, 0x00, 0x03]);
    assert!(reader.read_bit());
    // Half a byte more is said in the status, and does not count.
    reader.tell(&[0xCC, 0x0F, 0x20, 0x00, 1, 2, 3]);
    (0..4).for_each(|_| reader.write_bit(true));
    reader.tell(&[0xCC, 0xAA]);
    assert_eq!(reader.read(6), [0x20, 0x00, 0x22, 1, 2, 3]);
    assert_eq!(reader.key.news(), None);
    assert_eq!(reader.key.memory(), pattern(128));
}

#[test]
fn a_key_is_picked_by_its_number() {
    let number = rom(0x0C, [1, 2, 3, 4, 5, 6]);
    let mut memory = pattern(8192);
    let mut reader = Reader::new(Dallas::of(number), &mut memory);
    let with = |command: u8, number: Rom| [&[command][..], &number.0].concat();

    reader.tell(&with(0x55, number));
    assert_eq!(reader.key.news(), Some(Served::Identified));
    reader.write(&[0xF0, 0x01, 0x00]);
    assert_eq!(reader.read(1), [7]);

    reader.tell(&with(0x55, rom(0x0C, [1, 2, 3, 4, 5, 7])));
    reader.write(&[0xF0, 0x01, 0x00]);
    assert_eq!(reader.read(1), [0xFF], "it was another one that was meant");

    // The number already goes at overdrive speed.
    reader.tell(&[0x69]);
    (reader.one, reader.zero) = (1, 8);
    reader.write(&number.0);
    reader.write(&[0xF0, 0x02, 0x00]);
    assert_eq!(reader.read(1), [14]);
    // A long reset ends it.
    assert_eq!(reader.key.rose(480), Some(Hold { after: 20, low: 100 }));
}

#[test]
fn another_key_on_the_wire_is_no_reader() {
    let number = rom(0x01, [1, 2, 3, 4, 5, 6]);
    let mut reader = Reader::new(Dallas::of(number), &mut []);
    let hold = Some(Hold { after: 20, low: 100 });

    // It says that it is there too, a bit earlier and for longer.
    assert_eq!(reader.key.rose(480), hold);
    reader.key.missed();
    assert_eq!(reader.key.rose(240), None);
    reader.write(&[0x33]);
    assert_eq!((reader.read(8).as_slice(), reader.key.news()), (&number.0[..], Some(Served::Identified)));

    // It makes zeros of ones, so the reader has a number that nobody has.
    reader.tell(&[0x33]);
    for _ in 0..64 {
        let answer = reader.key.answer();
        reader.key.rose(answer.unwrap_or(30));
    }
    assert_eq!(reader.key.news(), Some(Served::Crowded));
    reader.tell(&[0x33]);
    assert_eq!((reader.read(8).as_slice(), reader.key.news()), (&number.0[..], Some(Served::Identified)));

    assert_eq!(reader.key.rose(480), hold);
    assert_eq!((reader.key.rose(600), reader.key.news()), (None, Some(Served::Crowded)));

    // A reader with a loose contact begins its reset again before the key says anything.
    assert_eq!(reader.key.rose(200), hold);
    reader.key.missed();
    assert_eq!((reader.key.rose(480), reader.key.news()), (hold, None));
}

#[test]
fn a_search_goes_on_only_with_the_bits_of_this_key() {
    let number = rom(0x01, [1, 2, 3, 4, 5, 6]);
    let bits: Vec<bool> = (0..64).map(|at| u64::from_le_bytes(number.0) >> at & 1 == 1).collect();
    let mut reader = Reader::new(Dallas::of(number), &mut []);
    reader.tell(&[0xF0]);
    for bit in &bits {
        assert_eq!((reader.read_bit(), reader.read_bit()), (*bit, !bit));
        reader.write_bit(*bit);
    }
    assert_eq!(reader.key.news(), Some(Served::Identified));

    reader.tell(&[0xF0]);
    assert_eq!((reader.read_bit(), reader.read_bit()), (bits[0], !bits[0]));
    reader.write_bit(!bits[0]);
    assert_eq!(reader.read(16), [0xFF; 16]);
    assert_eq!(reader.key.news(), None);
}

/// By the `switch` of the commands in upstream's `protocol_ds1990.c`, `protocol_ds1420.c` and `protocol_ds1996.c`.
#[test]
fn each_key_says_its_number_to_the_commands_that_it_knows() {
    for (family, old) in [(0x01, true), (0x81, true), (0x08, false), (0x0C, false), (0x14, false), (0x42, false)] {
        let number = rom(family, [6, 5, 4, 3, 2, 1]);
        let mut memory = [0; 8192];
        let mut reader = Reader::new(Dallas::of(number), &mut memory);
        reader.tell(&[0x33]);
        assert_eq!(reader.read(8), number.0);
        reader.tell(&[0x0F]);
        assert_eq!(reader.read(8), if old { number.0 } else { [0xFF; 8] }, "{family:02X}");
    }
}

/// From the tables with the times, for both speeds.
#[test]
fn a_key_takes_the_whole_range_of_a_datasheet() {
    let number = rom(0x0C, [1, 2, 3, 4, 5, 6]);
    for (one, zero, reset) in [(1, 60, 480), (15, 120, 960)] {
        let mut memory = pattern(8192);
        let mut reader = Reader { one, zero, reset, ..Reader::new(Dallas::of(number), &mut memory) };
        let hold = reader.reset().expect("it says that it is there");
        assert!((15..60).contains(&hold.after) && (60..240).contains(&hold.low));
        reader.write(&[0x33]);
        assert_eq!(reader.read(8), number.0);
        reader.tell(&[0x3C]);
    }
    for (one, zero, reset) in [(1, 6, 48), (2, 16, 80)] {
        let mut memory = pattern(8192);
        let mut reader = Reader::new(Dallas::of(number), &mut memory);
        reader.tell(&[0x3C]);
        (reader.one, reader.zero, reader.reset) = (one, zero, reset);
        let hold = reader.reset().expect("it says that it is there");
        assert!((2..6).contains(&hold.after) && (8..24).contains(&hold.low));
        reader.write(&[0x33]);
        assert_eq!(reader.read(8), number.0);
    }
}
