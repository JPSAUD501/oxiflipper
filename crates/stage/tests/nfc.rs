// SPDX-License-Identifier: GPL-3.0-only

//! An app that asks a card in its own way, and one that is a card with answers of its own.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ban, CardId, Ending, Family, Layer, News, NfcCard, Part, Refusal, Right, Rights, Role, Technology, With,
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

const BADGE: NfcCard =
    NfcCard { family: Family::Type4, id: CardId::new(&[4, 1, 2, 3, 4, 5, 6]).unwrap(), kind: Some(([0x44, 0], 0x20)) };
const SELECT: [u8; 7] = [0, 0xA4, 4, 0, 2, 0xA0, 1];
const DONE: [u8; 2] = [0x90, 0];

/// OK talks to a card, Right is one, Up only looks at them, and Down asks without having begun to talk.
#[derive(Default)]
struct Badge {
    is_talking: bool,
    cards: Vec<NfcCard>,
    answers: Vec<Result<Vec<u8>, Refusal>>,
    ended: Vec<Ending>,
}

impl Badge {
    fn ask(&mut self, with: &mut With<'_>) {
        let mut answer = [0; 64];
        let count = with.hardware.nfc().exchange(Layer::Command, &SELECT, &mut answer);
        self.answers.push(count.map(|count| answer[..count].to_vec()));
    }
}

impl Does for Badge {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let nfc = with.hardware.nfc();
        let begun = match key {
            Key::Ok => nfc.talk(Technology::A),
            Key::Right => nfc.be(Role::Program { card: BADGE, history: b"badge" }),
            Key::Up => nfc.read(&[]),
            _ => return self.ask(with),
        };
        assert_eq!(begun, Ok(()));
        self.is_talking = key == Key::Ok;
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Card(card) => {
                self.cards.push(card);
                if self.is_talking {
                    self.ask(with);
                }
            }
            News::Asked(command) => {
                assert_eq!(command, SELECT);
                assert_eq!(with.hardware.nfc().answer(&DONE), Ok(()));
            }
            News::Ended(Part::Nfc, ending) => self.ended.push(ending),
            _ => {}
        }
    }
}

#[test]
fn an_app_only_talks_to_a_card_after_a_key_that_says_so() {
    let mut stage = stage::<Badge>();
    stage.change_bench(|bench| bench.answers = Box::new(|_, say| (say == SELECT).then(|| DONE.to_vec())));
    stage.press(Key::Up);
    assert!(stage.news(News::Card(BADGE)));
    stage.press(Key::Down);
    assert_eq!(stage.app().0.answers, [Err(Refusal::NotAllowed(Ban::Key))]);
    stage.press(Key::Ok);
    assert!(stage.news(News::Card(BADGE)));
    assert_eq!(stage.app().0.answers.last(), Some(&Ok(DONE.to_vec())));
    stage.press(Key::Back);
    assert_eq!(stage.app().0.ended, [Ending::Stopped]);
}

#[test]
fn a_card_with_answers_of_its_own_is_one_until_back() {
    let mut stage = stage::<Badge>();
    assert!(!stage.news(News::Asked(&SELECT)), "it is no card yet");
    stage.press(Key::Right);
    assert!(stage.news(News::Asked(&SELECT)));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Answers(DONE.to_vec())));
    stage.press(Key::Back);
    assert!(!stage.has_left());
    assert!(!stage.news(News::Asked(&SELECT)));
}
