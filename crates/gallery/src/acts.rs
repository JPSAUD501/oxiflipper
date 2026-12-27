// SPDX-License-Identifier: GPL-3.0-only

//! The moments in which the dolphin comes in, each from its first picture to the one at rest.

use oxiflipper_design::{
    Act, Action, Canvas, Content, Icon, LevelUp, List, Message, Picture, Row, View,
    system::{self, CLOSING, CROSSING, HELLO, Lock, START},
};
use oxiflipper_ui::Language;

use crate::say;

/// The name, how long it takes, and how it is drawn by its age.
pub type Scene = (&'static str, u32, fn(&mut Canvas<'_>, Language));

pub const ACTS: &[Scene] = &[
    ("start", START, |canvas, _| system::draw_start(canvas, canvas.moment().age)),
    ("hello", HELLO, |canvas, _| system::say_hello(canvas, canvas.moment().age, ["Hello!", "Olá!"])),
    ("next-step", CROSSING, |canvas, language| cross(canvas, language, false)),
    ("step-before", CROSSING, |canvas, language| cross(canvas, language, true)),
    ("nothing-here", 2_300, |canvas, language| {
        beside(canvas, language, Picture::Dolphin, ("Favorites", "Favoritos"), ("Nothing here yet", "Nada aqui ainda"));
    }),
    ("done", 1_300, |canvas, language| {
        beside(canvas, language, Picture::Act(Act::Cheers), ("Update", "Atualizar"), ("Up to date", "Em dia"));
    }),
    ("no-card", 1_200, |canvas, language| {
        let words = ("No SD card", "Sem cartão SD");
        beside(canvas, language, Picture::Act(Act::Misses), ("Cards", "Cartões"), words);
    }),
    ("first-gate", 1_700, |canvas, language| {
        let words = ("Your first gate", "Seu primeiro portão");
        beside(canvas, language, Picture::Act(Act::Balances(Icon::Gate)), ("Saved", "Salvo"), words);
    }),
    ("birthday", 2_400, |canvas, language| {
        let words = ("It is my birthday", "É meu aniversário");
        beside(canvas, language, Picture::Act(Act::Celebrates), ("Oxiflipper", "Oxiflipper"), words);
    }),
    ("version", 1_800, |canvas, language| {
        beside(canvas, language, Picture::Act(Act::Floats), ("Oxiflipper", "Oxiflipper"), ("Boto", "Boto"));
    }),
    ("level", LevelUp::TAKES, |canvas, language| {
        let (words, more) = (say(language, "Level 11", "Nível 11"), say(language, "It grew up", "Ele cresceu"));
        LevelUp { level: 11, words, more }.draw(canvas);
    }),
    ("lock", 4_000, |canvas, language| {
        let (date, hint) = (say(language, "Friday, 25 December", "Sexta, 25 de dezembro"), "");
        Lock { time: "14:32", date, hint, ..Lock::default() }.draw(canvas);
    }),
    ("off", CLOSING, |canvas, language| {
        beside(canvas, language, Picture::Icon(Icon::Power), ("Battery", "Bateria"), ("Turn off", "Desligar"));
        system::close(canvas, canvas.moment().age);
    }),
];

fn cross(canvas: &mut Canvas<'_>, language: Language, is_back: bool) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        show(Row::new(["English", "Português"][at], Action::press(say(language, "Use", "Usar"))));
    };
    let list = List { count: 2, selected: 0, row: &row, empty: None };
    View::new("Oxiflipper", Content::List(list)).draw(canvas);
    system::cross(canvas, canvas.moment().age, is_back);
}

fn beside(canvas: &mut Canvas<'_>, language: Language, picture: Picture<'_>, title: Words, heading: Words) {
    let [title, heading] = [title, heading].map(|(english, portuguese)| say(language, english, portuguese));
    let message = Message { picture, heading, body: "", progress: None };
    let action = Some(Action::press(say(language, "Close", "Fechar")));
    View { action, ..View::new(title, Content::Message(message)) }.draw(canvas);
}

/// In English and in Portuguese.
type Words = (&'static str, &'static str);
