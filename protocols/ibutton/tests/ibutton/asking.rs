// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Act, Answer, Asked, Asking, Dallas, Host, Op, Rom, Slave};

use crate::bus::{Bus, script, silence};
use crate::rom;

#[test]
fn a_door_hears_one_key_and_not_a_mix_of_two() {
    let (first, second) = (rom(0x01, [1, 2, 3, 4, 5, 6]), rom(0x01, [1, 2, 3, 4, 5, 7]));
    let ask = |keys: &[Rom]| {
        let mut memories = vec![[]; keys.len()];
        let keys = keys.iter().zip(&mut memories).filter_map(|(rom, none)| Slave::new(Dallas::of(*rom), none));
        let mut host = Host::new(Asking::new());
        Bus::new(keys).run(&mut host);
        *host.outcome().expect("it is over")
    };
    assert_eq!(ask(&[]), Asked::Nobody);
    assert_eq!(ask(&[first]), Asked::One(first));
    assert_eq!(ask(&[first, second]), Asked::Several);
}

/// Many readers of doors only answer to the one command that a door gives.
#[test]
fn a_key_that_cannot_be_searched_for_is_asked_alone() {
    let ask = |said: [u8; 8]| {
        let mut bytes = said.into_iter();
        let answer = move |op: Op| match op.act {
            Act::Read => Answer::Byte(bytes.next().unwrap_or(0xFF)),
            _ => silence(op),
        };
        script(&mut Asking::new(), answer).1
    };
    let key = rom(0x01, [1, 2, 3, 4, 5, 6]);
    let broken = Rom([1; 8]);
    assert_eq!(ask(key.0), Asked::One(key));
    assert_eq!(ask(broken.0), Asked::Wrong(broken));
    assert_eq!(ask([0xFF; 8]), Asked::Nobody);
    assert_eq!(ask([0; 8]), Asked::Nobody);
}
