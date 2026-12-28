// SPDX-License-Identifier: GPL-3.0-only

//! Copies of the settings, and archives that are taken apart, with the code of both only there meanwhile.

use std::cell::{Cell, RefCell};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_device::{NotOpen, Unpacked};
use oxiflipper_operations::Offers;
use oxiflipper_packages::Weighed;
use oxiflipper_updating::Reader;

use crate::bench::Bench;

/// The display, and a person who answers at once.
#[derive(Default)]
pub struct Offer {
    shown: RefCell<Vec<String>>,
    says_yes: Cell<bool>,
}

impl Offers for Offer {
    fn show(&self, weighed: Option<&Weighed>) {
        if let Some(weighed) = weighed {
            self.shown.borrow_mut().push(weighed.package.name.as_str().into());
        }
    }

    fn poll_answer(&self, _: &mut Context<'_>) -> Poll<Option<Reader>> {
        Poll::Ready(self.says_yes.get().then(Reader::default))
    }
}

const LONTRA: &[u8] = b"a name of a device";

fn with_a_copy() -> Bench {
    let mut bench = Bench::new();
    bench.put(".int/name.settings", LONTRA);
    bench.put(".int/large.settings", &[7; 3_000]);
    let said = bench.ask("update backup /ext/copy.tar");
    assert!(said.contains("Result: OK"), "{said}");
    bench
}

#[test]
fn a_copy_of_the_settings_brings_them_back() {
    let mut bench = with_a_copy();
    bench.put(".int/name.settings", b"another");
    let said = bench.ask("update restore /ext/none.tar");
    assert!(said.contains("Result: FAIL"), "{said}");
    let card = bench.room.device.card.clone();
    assert_eq!(card.file(".int/name.settings").as_deref(), Some(&b"another"[..]));
    let said = bench.ask("update restore /ext/copy.tar");
    assert!(said.contains("Result: OK"), "{said}");
    assert_eq!(card.file(".int/name.settings").as_deref(), Some(LONTRA));
}

/// Half of the settings of one time and half of another would be none of the two.
#[test]
fn nobody_stops_a_copy_that_goes_back() {
    type End = fn(&mut Bench);
    let ends: [End; 2] = [|bench| bench.send(b"\x03"), Bench::pull_the_cable];
    for end in ends {
        let mut bench = with_a_copy();
        bench.put(".int/name.settings", b"another");
        bench.put(".int/large.settings", b"another");
        bench.send(b"update restore /ext/copy.tar\r");
        end(&mut bench);
        bench.wait(5_000);
        let card = &bench.room.device.card;
        assert_eq!(card.file(".int/name.settings").as_deref(), Some(LONTRA));
        assert_eq!(card.file(".int/large.settings").as_deref(), Some(&[7; 3_000][..]));
    }
}

#[test]
fn an_archive_is_taken_apart_and_its_code_goes() {
    let mut bench = with_a_copy();
    let (room, card) = (bench.room, bench.room.device.card.clone());
    for _ in 0..2 {
        assert_eq!(bench.wait_for(room.unpacking.open("copy.tar", "out")), Ok(()));
        // There is one at a time.
        assert_eq!(bench.wait_for(room.unpacking.open("copy.tar", "other")), Err(NotOpen::NoArchive));
        let mut names = Vec::new();
        loop {
            let mut name = [0; 64];
            match bench.wait_for(room.unpacking.go_on(&mut name)) {
                Unpacked::File(length) => names.push(String::from_utf8(name[..length].into()).expect("a name")),
                Unpacked::More => {}
                Unpacked::Done => break,
                other => panic!("{other:?}"),
            }
        }
        bench.wait_for(room.unpacking.stop());
        names.sort();
        assert!(names.iter().any(|name| name.ends_with("name.settings")), "{names:?}");
    }
    assert_eq!(card.names("out").len(), card.names(".int").len());

    assert_eq!(bench.wait_for(room.unpacking.open("none.tar", "out")), Err(NotOpen::NoArchive));
    // Whoever wanted it left before it was open.
    {
        let mut opens = pin!(room.unpacking.open("copy.tar", "out"));
        assert!(opens.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        bench.wait(0);
    }
    room.has_unpacking.set(false);
    let why = bench.wait_for(room.unpacking.open("copy.tar", "out"));
    assert!(matches!(why, Err(NotOpen::NoCode(_))), "{why:?}");
    assert_eq!(bench.wait_for(room.unpacking.go_on(&mut [0; 64])), Unpacked::Failed);
    room.has_unpacking.set(true);
    assert_eq!(bench.wait_for(room.unpacking.open("copy.tar", "out")), Ok(()));
}
