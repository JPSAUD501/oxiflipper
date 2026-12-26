// SPDX-License-Identifier: GPL-3.0-only

//! A chat by radio, which also looks for the loudest frequency.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, Lasts, Missing, News, Part, Radio, Refusal, Right, Rights, Sent, Tuning, With,
    subghz::{Preset, Quality, Strength},
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

const HERE: Tuning = Tuning::new(433_920_000, Preset::GFSK_9K99);

struct Chat {
    heard: Vec<Vec<u8>>,
    said: Vec<Result<(), Refusal>>,
    loudest: u32,
}

impl Does for Chat {
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);

    fn open(with: &mut With<'_>) -> Self {
        let said = vec![with.hardware.subghz().listen_for_packets(&HERE)];
        Self { heard: Vec::new(), said, loudest: 0 }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let radio = with.hardware.subghz();
        let on = match key {
            Key::Ok => HERE,
            Key::Left => Tuning { frequency: 310_000_000, ..HERE },
            Key::Right => Tuning { radio: Radio::Outside, ..HERE },
            _ => {
                let places = [315_000_000, 433_920_000, 868_350_000];
                let loud = |on: &u32| radio.strength(&Tuning { frequency: *on, ..HERE }).ok();
                self.loudest = places.into_iter().max_by_key(loud).unwrap_or(0);
                return;
            }
        };
        self.said.push(radio.send(Sent::Packet(b"Hi"), &on, Lasts::Once));
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        if let News::Packet(bytes, ..) = news {
            self.heard.push(bytes.to_vec());
        }
    }
}

#[test]
fn a_packet_goes_out_where_it_may_and_the_next_one_is_heard() {
    let mut stage = stage::<Chat>();
    assert!(stage.news(News::Packet(b"Hello", Strength(-600), Quality(3))));
    [Key::Ok, Key::Left, Key::Right].into_iter().for_each(|key| stage.press(key));
    let app = &stage.app().0;
    let refused = [Refusal::NotAllowed(Ban::Region), Refusal::Missing(Missing::Radio)];
    assert_eq!(app.said, [Ok(()), Ok(()), Err(refused[0]), Err(refused[1])]);
    stage.change_bench(|bench| bench.has_radio = true);
    stage.press(Key::Right);
    let sent: Vec<_> = stage.done().iter().filter(|done| matches!(done.act, Act::Packet(..))).collect();
    assert_eq!(sent.len(), 2);
    assert!(stage.news(News::Packet(b"Bye", Strength(-600), Quality(3))));
    assert_eq!(stage.app().0.heard, [b"Hello".to_vec(), b"Bye".to_vec()]);
}

#[test]
fn a_scan_does_not_take_the_radio_away_from_what_it_listens_to() {
    let mut stage = stage::<Chat>();
    stage.change_bench(|bench| bench.strength = |on| Strength(if on == 868_350_000 { -400 } else { -900 }));
    stage.press(Key::Up);
    assert_eq!(stage.app().0.loudest, 868_350_000);
    assert!(stage.uses(Part::SubGhz));
}
