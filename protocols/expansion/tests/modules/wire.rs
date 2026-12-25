// SPDX-License-Identifier: GPL-3.0-only

//! What our two sides do on a line that takes its time, and that someone pulls at.

use std::collections::VecDeque;

use oxiflipper_expansion::{Control, End, Frame, Host, Module, Port, Power};
use proptest::prelude::*;

use crate::bench::{Bench, Damage};
use crate::flipper::{Did, Flipper, Sessions};

/// Says back what it hears.
#[derive(Default)]
struct Echo(VecDeque<u8>);

impl Sessions for Echo {
    fn open(&mut self) -> bool {
        true
    }

    fn close(&mut self) {
        self.0.clear();
    }

    fn take(&mut self, bytes: &[u8]) -> usize {
        // It has less room than a frame can carry.
        let taken = bytes.len().min(100 - self.0.len());
        self.0.extend(&bytes[..taken]);
        taken
    }

    fn give(&mut self, room: &mut [u8]) -> usize {
        let length = room.len().min(self.0.len());
        for (place, byte) in room.iter_mut().zip(self.0.drain(..length)) {
            *place = byte;
        }
        length
    }
}

/// Whatever happened, the parts of the device that the module had were given to it and taken back in turn.
fn assert_in_turn(bench: &Bench<Echo>) {
    let (mut is_connected, mut is_open, mut is_listening) = (false, false, false);
    for did in bench.did() {
        match did {
            Did::Connected => assert!(!std::mem::replace(&mut is_connected, true)),
            Did::Gone(_) => assert!(std::mem::take(&mut is_connected) && !is_open),
            Did::Opened => assert!(is_connected && !std::mem::replace(&mut is_open, true)),
            Did::Closed => assert!(std::mem::take(&mut is_open)),
            Did::Heard(_) => assert!(is_open),
            Did::Power(Power::On | Power::Off) => assert!(is_connected),
            Did::Power(Power::AsBefore) => assert!(is_listening),
            Did::Listens => is_listening = true,
            Did::Speed(_) => is_listening = false,
            _ => {}
        }
    }
}

/// A module that says something all the time, and hears it back.
fn chat(speeds: &'static [u32]) -> Bench<Echo> {
    Bench::new(Echo::default(), speeds).that_chats()
}

#[test]
fn all_that_is_said_comes_back_at_every_speed() {
    for speeds in [&[9_600][..], &[115_200], &[230_400], &[921_600], &[4_000_000]] {
        let mut bench = chat(speeds);
        bench.wait(20_000);
        assert_eq!(bench.connected(), 1, "{speeds:?}");
        // The line is slower than the program at 9600, so some of it is still on the way.
        assert!(bench.heard.len() > 9_000, "{speeds:?}: {}", bench.heard.len());
        assert_eq!(bench.heard, bench.said[..bench.heard.len()], "{speeds:?}");
    }
}

#[test]
fn a_module_that_is_too_fast_asks_for_less() {
    let mut bench = chat(&[12_000_000, 921_600]);
    bench.wait(1_000);
    let speeds: Vec<&Did> = bench.did().filter(|did| matches!(did, Did::Speed(_))).collect();
    assert_eq!(speeds, [&Did::Speed(9_600), &Did::Speed(921_600)]);
    assert!(bench.is_open);
}

#[test]
fn a_module_that_is_pulled_out_takes_nothing_with_it() {
    let mut bench = chat(&[921_600]);
    bench.wait(1_000);
    let before = bench.flipper.did.len();
    bench.is_plugged = false;
    bench.wait(500);
    let ending = |bench: &Bench<Echo>| -> Vec<Did> {
        let after = bench.flipper.did[before..].iter().map(|(_, did)| did.clone());
        after.filter(|did| !matches!(did, Did::Sent(_) | Did::Heard(_))).collect()
    };
    assert_eq!(ending(&bench), [Did::Closed, Did::Gone(End::Silent), Did::Listens]);
    // A module that only lost its breath finds the 5 V as it left them. This one does not come back.
    bench.wait(3_000);
    assert_eq!(ending(&bench)[3..], [Did::Power(Power::AsBefore)]);

    bench.is_plugged = true;
    bench.wait(1_000);
    assert!(bench.is_open);
}

#[test]
fn a_module_that_lost_a_byte_waits_until_it_is_missed_and_is_back_with_one_call() {
    let mut bench = chat(&[921_600]);
    bench.wait(1_000);
    let before = bench.flipper.did.len();
    bench.module.line_error(bench.now / 1_000);
    bench.settle();
    bench.wait(500);
    assert!(bench.is_open);
    let ending: Vec<&Did> = bench.did().skip(before).filter(|did| matches!(did, Did::Gone(_))).collect();
    assert_eq!(ending, [&Did::Gone(End::Silent)]);
}

#[test]
fn a_module_that_is_back_in_time_still_has_its_5_v() {
    // It takes a quarter of a second to miss it, and two more until they go back.
    for away in (0..2_300).step_by(50) {
        let mut bench = chat(&[921_600]);
        bench.asks_again = false;
        bench.wait(1_000);
        let before = bench.flipper.did.len();
        let went_back = |bench: &Bench<Echo>| {
            bench.flipper.did[before..].iter().find(|(_, did)| *did == Did::Power(Power::AsBefore)).map(|(at, _)| *at)
        };
        bench.is_plugged = false;
        bench.wait(away);
        bench.is_plugged = true;
        bench.wait(4_000);
        assert!(bench.is_open);
        assert_in_turn(&bench);
        if away <= 1_900 {
            assert_eq!(went_back(&bench), None, "{away}");
            // Once it is really gone, they go back all the same.
            bench.is_plugged = false;
            let gone_at = bench.now / 1_000;
            bench.wait(3_000);
            let after = went_back(&bench).expect("they went back") - gone_at;
            assert!((2_200..=2_250).contains(&after), "{after}");
        }
    }
}

#[test]
fn a_module_that_calls_at_the_last_moment_still_has_its_5_v() {
    let mut flipper = Flipper::new(Echo::default());
    let call = |flipper: &mut Flipper<Echo>| {
        flipper.called();
        flipper.wait(flipper.now + 10);
    };
    let went_back = |flipper: &Flipper<Echo>| flipper.did.iter().any(|(_, did)| *did == Did::Power(Power::AsBefore));
    call(&mut flipper);
    flipper.hears(&Frame::Speed(921_600).packet());
    flipper.hears(&Frame::Control(Control::PowerOn).packet());
    flipper.hears_noise();
    flipper.wait(flipper.now + 1_999);
    call(&mut flipper);
    flipper.hears(&Frame::Speed(921_600).packet());
    flipper.wait(flipper.now + 100);
    assert!(flipper.host.is_connected() && !went_back(&flipper));

    // One that calls and then says nothing does not keep them.
    flipper.hears_noise();
    flipper.wait(flipper.now + 1_999);
    call(&mut flipper);
    assert!(!went_back(&flipper));
    flipper.wait(flipper.now + 300);
    assert!(went_back(&flipper));
}

#[test]
fn the_port_is_for_whoever_the_person_says() {
    let mut bench = chat(&[921_600]);
    let mut since = 0;
    // What became of the module and of the port in a second and a half.
    let mut after = |bench: &mut Bench<Echo>, change: fn(&mut Host, u64)| -> Vec<Did> {
        change(&mut bench.flipper.host, bench.now / 1_000);
        bench.settle();
        bench.wait(1_500);
        let news = bench.flipper.did[since..].iter().map(|(_, did)| did.clone());
        since = bench.flipper.did.len();
        news.filter(|did| matches!(did, Did::Listens | Did::Frees | Did::Connected | Did::Closed | Did::Gone(_)))
            .collect()
    };
    let gone = [Did::Closed, Did::Gone(End::PortTaken)];
    assert_eq!(after(&mut bench, |_, _| {}), [Did::Listens, Did::Connected]);
    // A GPS needs it. The module calls all the time, and nobody listens.
    assert_eq!(after(&mut bench, |host, now| host.lend(now)), [&gone[..], &[Did::Frees]].concat());
    assert_eq!(after(&mut bench, |host, _| host.take_back()), [Did::Listens, Did::Connected]);
    // The same choice again is none.
    assert_eq!(after(&mut bench, |host, now| host.listen(Some(Port::Usart), now)), []);
    assert_eq!(after(&mut bench, |host, now| host.listen(None, now)), [&gone[..], &[Did::Frees]].concat());
    assert_eq!(after(&mut bench, |host, now| host.listen(Some(Port::Lpuart), now)), [Did::Listens, Did::Connected]);
}

fn damage() -> impl Strategy<Value = (usize, Damage)> {
    let kind = prop_oneof![
        Just(Damage::Lost),
        Just(Damage::Doubled),
        (0..8u8).prop_map(Damage::Flipped),
        Just(Damage::Noise),
    ];
    (1..4_000usize, kind)
}

proptest! {
    #[test]
    fn a_connection_that_breaks_comes_back(
        damage in prop::collection::vec(damage(), 0..12),
        pulled in prop::collection::vec((0..2_000u64, 0..2_500u64), 0..3),
        asks_again: bool,
    ) {
        let mut bench = chat(&[921_600]);
        bench.damage = damage;
        bench.asks_again = asks_again;
        for (plugged, unplugged) in pulled {
            bench.wait(plugged);
            bench.is_plugged = false;
            bench.wait(unplugged);
            bench.is_plugged = true;
        }
        while bench.sent < 4_000 {
            bench.wait(500);
        }
        bench.wait(2_000);
        prop_assert!(bench.is_open && bench.flipper.host.is_connected());
        let heard = bench.heard.len();
        bench.wait(1_000);
        prop_assert!(bench.heard.len() > heard + 1_000);

        bench.is_plugged = false;
        bench.wait(3_000);
        let power = bench.did().rfind(|did| matches!(did, Did::Power(_)));
        prop_assert_eq!(power, Some(&Did::Power(Power::AsBefore)));
        prop_assert!(!bench.flipper.host.is_connected());
        assert_in_turn(&bench);
    }

    #[test]
    fn no_bytes_do_harm(pieces in prop::collection::vec((0..300u64, prop::collection::vec(0..7u8, 0..20)), 0..40)) {
        let mut flipper = Flipper::new(Echo::default());
        let mut module = Module::new(&[921_600]);
        for (time, bytes) in pieces {
            flipper.wait(flipper.now + time);
            if flipper.is_listening() {
                flipper.called();
                flipper.wait(flipper.now + 3);
                flipper.hears(&[3, 0, 0x10, 0x0E, 0, 0x1D]);
            }
            flipper.hears(&bytes);
            module.tick(flipper.now);
            let mut left = &bytes[..];
            while !left.is_empty() {
                while module.next(flipper.now).is_some() {}
                module.took(module.heard().len(), flipper.now);
                left = &left[module.feed(left, flipper.now)..];
            }
        }
        flipper.wait(flipper.now + 3_000);
        prop_assert!(!flipper.host.is_connected());
    }
}
