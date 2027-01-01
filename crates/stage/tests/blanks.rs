// SPDX-License-Identifier: GPL-3.0-only

//! 125 kHz and 1-Wire: signals of the app's own, locks that are for ever, and being a chip.

use crate::plain;

use std::marker::PhantomData;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, Missing, News, OnCoil, Part, Pin, Refusal, Right, Rights, Which, WireChip, WireTalk, With,
    ibutton::{Command, Speed},
    rfid::{
        Demodulation,
        t5577::{Page, write_block},
        waves,
    },
    signal::Pulse,
};
use oxiflipper_stage::{Act, Stage};
use plain::{Does, Plain, stage};

type Done = Result<(), Refusal>;

const ASK: OnCoil = OnCoil::Ask(Demodulation::Ask.field());
const PULSES: [Pulse; 2] = [Pulse::low(240), Pulse::high(400)];

fn last<D: Does>(stage: &Stage<Plain<D>>) -> &Act {
    &stage.done().last().expect("it did something").act
}

/// What the keys of one test do. Up and Down do not say on the picture that they send, and the others do.
trait Keys {
    const COMMITS: bool = false;

    fn press(key: Key, with: &mut With<'_>) -> Done;
}

struct Hand<K> {
    done: Vec<Done>,
    keys: PhantomData<K>,
}

impl<K: Keys> Does for Hand<K> {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
    const COMMITS: bool = K::COMMITS;

    fn open(_with: &mut With<'_>) -> Self {
        Self { done: Vec::new(), keys: PhantomData }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        self.done.push(K::press(key, with));
    }

    fn back(&mut self) -> bool {
        true
    }
}

#[test]
fn a_lock_for_ever_takes_a_key_that_says_so() {
    struct Lock<const COMMITS: bool>;

    impl<const COMMITS: bool> Keys for Lock<COMMITS> {
        const COMMITS: bool = COMMITS;

        fn press(key: Key, with: &mut With<'_>) -> Done {
            if key == Key::Left {
                with.hardware.keep_sending(Part::Rfid)?;
            }
            let gaps = write_block(Page::First, 3, 0x1234_5678, true, None).expect("there is one");
            with.hardware.rfid().send(ASK, &mut waves(gaps))
        }
    }

    let mut plain = stage::<Hand<Lock<false>>>();
    plain.press(Key::Ok);
    plain.press(Key::Left);
    assert_eq!(plain.app().0.done, [Err(Refusal::NotAllowed(Ban::Key)); 2]);
    assert!(!plain.done().iter().any(|done| matches!(done.act, Act::OnCoil(..))));

    let mut stage = stage::<Hand<Lock<true>>>();
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.done, [Ok(())]);
    assert!(matches!(stage.done().first().map(|done| &done.act), Some(Act::OnCoil(OnCoil::Ask(_), _))));
}

#[test]
fn what_comes_back_after_a_command_is_heard_until_back() {
    struct Asker;

    impl Keys for Asker {
        fn press(_: Key, with: &mut With<'_>) -> Done {
            with.hardware.rfid().send(ASK, &mut waves(PULSES))
        }
    }

    let mut stage = stage::<Hand<Asker>>();
    stage.press(Key::Up);
    assert_eq!(stage.app().0.done, [Err(Refusal::NotAllowed(Ban::Key))], "this key does not say that it sends");
    assert!(!stage.news(News::Pulses(Part::Rfid, &PULSES)));
    stage.press(Key::Ok);
    assert!(stage.news(News::Pulses(Part::Rfid, &PULSES)));
    stage.press(Key::Back);
    assert!(!stage.news(News::Pulses(Part::Rfid, &PULSES)));
    assert_eq!(*last(&stage), Act::Ends(Part::Rfid));
}

#[test]
fn the_wire_takes_other_speeds_single_bits_and_searches() {
    struct Master;

    impl Keys for Master {
        fn press(key: Key, with: &mut With<'_>) -> Done {
            let wire = with.hardware.one_wire();
            let fast = WireTalk { speed: Speed::Overdrive, has_reset: false, pause: 0 };
            match key {
                Key::Up => wire.open(Pin::C1),
                Key::Down => wire.talk(fast, &[0xBE], &mut [0; 2]),
                Key::Left => {
                    assert_eq!(wire.bit(true, Speed::Regular), Ok(false), "the chip pulls the wire");
                    assert_eq!(wire.bit(false, Speed::Regular), Ok(false));
                    Ok(())
                }
                _ => {
                    let mut family = |family, after| wire.next_of(Which::Family(family), after);
                    assert_eq!([family(0x28, None), family(0x10, None)], [Ok(Some([0x28; 8])), Ok(None)]);
                    assert_eq!(wire.next_of(Which::Family(0x28), Some([0x28; 8])), Ok(None));
                    assert_eq!(wire.next_of(Which::Alarmed, None), Ok(Some([0x26; 8])));
                    assert_eq!(wire.next_of(Which::All, Some([0x28; 8])), Ok(Some([0x26; 8])));
                    wire.talk(WireTalk { pause: 100_001, ..WireTalk::default() }, &[], &mut [])
                }
            }
        }
    }

    let mut stage = stage::<Hand<Master>>();
    stage.change_bench(|bench| {
        bench.chips = vec![[0x01; 8], [0x28; 8], [0x26; 8]];
        bench.alarmed = vec![[0x26; 8]];
        bench.answers = Box::new(|_, asked| (asked == [1]).then(|| vec![0]));
    });
    for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
        stage.press(key);
    }
    assert_eq!(stage.app().0.done, [Ok(()), Ok(()), Ok(()), Err(Refusal::NotPossible)]);
}

#[test]
fn the_device_is_a_chip_until_it_is_locked() {
    struct Thermometer;

    impl Keys for Thermometer {
        fn press(key: Key, with: &mut With<'_>) -> Done {
            let thermometer = Command { code: 0xBE, takes: 0, says: &[0x50, 0x05], is_addressed: false };
            let chip = WireChip { number: [0x28; 8], knows_overdrive: false, commands: &[thermometer] };
            match key {
                Key::Up => with.hardware.one_wire().open(Pin::C1),
                Key::Down => with.hardware.one_wire().answer(0xBE, &[0x91, 0x01]),
                Key::Left => with.hardware.one_wire().exchange(&[0xCC], &mut []),
                _ => with.hardware.one_wire().be(Pin::W1, chip),
            }
        }
    }

    let mut stage = stage::<Hand<Thermometer>>();
    stage.press(Key::Up);

    stage.press(Key::Down);
    stage.press(Key::Left);
    stage.press(Key::Ok);
    stage.press(Key::Down);
    stage.press(Key::Left);
    let refused = Err(Refusal::NotAllowed(Ban::Key));
    let nobody = Err(Refusal::Missing(Missing::Chip));
    let done = [Ok(()), refused, nobody, Ok(()), Ok(()), Err(Refusal::NotPossible)];
    assert_eq!(stage.app().0.done, done, "a chip asks nobody");
    assert!(stage.news(News::Told(0xBE, &[])));
    stage.press(Key::Back);
    assert!(stage.news(News::Told(0xBE, &[])), "it goes on after Back");
    stage.lock();
    stage.wait(300);
    assert!(!stage.news(News::Told(0xBE, &[])));
}
