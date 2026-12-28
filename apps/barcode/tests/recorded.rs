// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_barcode::{
    bars::{Bars, Kind, ROOM},
    table::Table,
};

#[test]
fn each_type_gives_the_bars_that_a_reader_reads() {
    for case in oxiflipper_golden::open("apps/barcode").cases() {
        let kind = Kind::named(case.get("type")).expect("a type that we know");
        let text = String::from_utf8(case.quoted("text")).expect("a text");
        let table = Table::of(kind);
        let data = kind.complete(&text, &table).unwrap_or_else(|wrong| panic!("{}: {wrong:?}", case.name()));
        let bars = Bars::new(kind, data.as_str(), &table);
        let theirs = case.get("bars");
        assert_eq!(bars.width(), theirs.len(), "{}", case.name());
        // What is wider than the display is only measured.
        let seen = bars.width().min(ROOM);
        let ours: String = (0..seen).map(|at| if bars.is_dark(at) { '1' } else { '0' }).collect();
        assert_eq!(ours, theirs[..seen], "{}", case.name());
    }
}
