// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Cyfral, Metakom};
use oxiflipper_ibutton_converter::convert::{Source, Way};

#[test]
fn each_way_gives_the_number_that_momentum_gives() {
    for case in oxiflipper_golden::open("apps/ibutton-converter").cases() {
        let source = match *case.hex("key") {
            [a, b] => Source::Cyfral(Cyfral([a, b])),
            [a, b, c, d] => Source::Metakom(Metakom([a, b, c, d])),
            _ => panic!("{} is no key", case.name()),
        };
        for at in 0..source.count() {
            let (way, rom) = source.convert(at).expect("it is under the count");
            let name = match way {
                Way::Direct => "direct",
                Way::Reversed => "reversed",
                Way::Named(name) => name,
            };
            assert_eq!(rom.0.to_vec(), case.hex(name), "{}: {name}", case.name());
        }
    }
}
