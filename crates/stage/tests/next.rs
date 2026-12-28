// SPDX-License-Identifier: GPL-3.0-only

//! An app that ends by itself, what opens after it, what comes with it, and what it leaves in the log.

use crate::common;

use core::fmt;

use oxiflipper_design::{Key, Touch, Turn, View};
use oxiflipper_kit::{
    App, Card, Change, Language, LogLevel, Next, Over, Right, Rights, Scene, Shipped, Trouble, With, file_named,
};
use oxiflipper_stage::{Slot, Stage};

const GATE: &str = "/ext/subghz/Gate.sub";

/// OK opens a file, and Right opens it and wants to be back. Left ends the app. On its own it tries to open the file too.
struct Opener {
    file: String,
    wakes: Option<u32>,
}

impl App for Opener {
    const ABOUT: oxiflipper_kit::About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles);
    const SCENES: &'static [Scene] = &[];
    const FILES: &'static [Shipped] =
        &[Shipped::new("metro/lines.txt", b"Azul\nVerde\n"), Shipped::new("read.txt", b"")];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        Self { file: with.files.size("open.txt").map_or(GATE, |_| "open.txt").to_owned(), wakes: None }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen(""));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let next = Next::new(file_named(&self.file, "", None).expect("it is short"));
        match touch {
            _ if is_ok => Change::Open(next),
            Touch::Press(Key::Right) => Change::Open(next.and_back()),
            Touch::Press(Key::Left) => Change::Leave,
            Touch::Press(Key::Down) => {
                self.wakes = Some(with.now);
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        self.wakes
    }

    fn wake(&mut self, _: &mut With<'_>) -> Change {
        self.wakes = None;
        Change::Open(Next::new(file_named(&self.file, "", None).expect("it is short")))
    }

    fn leave(&mut self, with: &mut With<'_>) {
        with.files.add("left.txt", b"x").expect("there is room");
    }
}

fn stage(files: &'static [(&'static str, &'static str)]) -> Stage<Opener> {
    Stage::new(Slot::new(Card::In(files)), Language::English, Turn::Landscape)
}

#[test]
fn a_key_closes_the_app_and_opens_the_file() {
    for (key, comes_back) in [(Key::Ok, false), (Key::Right, true)] {
        let mut stage = stage(&[(GATE, "")]);
        stage.press(key);
        assert!(stage.has_left());
        let next = stage.next().expect("the file is there");
        assert_eq!((next.file.as_str(), next.comes_back), (GATE, comes_back));
        assert_eq!(stage.slot().text("left.txt"), Some("x"), "it saved, and once");
    }
    let mut stage = stage(&[("open.txt", "mine")]);
    stage.press(Key::Left);
    assert!(stage.has_left() && stage.next().is_none());
}

/// With a file that it names, one app could have another one read what the person showed to neither.
#[test]
fn an_app_opens_only_what_it_may_read() {
    let mut without = stage(&[(GATE, "")]);
    without.allow(Rights::NONE);
    without.press(Key::Ok);
    assert!(without.has_left() && without.next().is_none());

    let mut own = stage(&[("open.txt", "mine")]);
    own.allow(Rights::NONE);
    own.press(Key::Ok);
    assert_eq!(own.next().map(|next| next.file.as_str()), Some("open.txt"));

    let mut gone = stage(&[]);
    gone.press(Key::Ok);
    assert!(gone.next().is_none());
}

#[test]
fn nothing_opens_by_itself() {
    let mut stage = stage(&[(GATE, "")]);
    stage.press(Key::Down);
    stage.wait(1000);
    assert!(stage.app().wakes.is_none(), "it tried");
    assert!(!stage.has_left() && stage.next().is_none());
}

/// It reads what comes with it, and says what it found.
struct Reader(Vec<String>);

impl App for Reader {
    const ABOUT: oxiflipper_kit::About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    const SCENES: &'static [Scene] = &[];
    const FILES: &'static [Shipped] = Opener::FILES;

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let mut found = Vec::new();
        for folder in ["/assets", "/assets/metro"] {
            let listed = with.files.list(folder, &mut |entry| {
                found.push(format!("{} {} {}", entry.name, entry.is_folder, entry.size));
                true
            });
            assert_eq!(listed, Ok(()));
        }
        assert_eq!(with.files.list("/assets/bus", &mut |_| true), Err(Trouble::Gone));
        let mut room = [0; 5];
        assert_eq!(with.files.read("/assets/metro/lines.txt", 5, &mut room), Ok(5));
        found.push(String::from_utf8_lossy(&room).into_owned());
        let changes = [
            with.files.add("/assets/read.txt", b"more"),
            with.files.save("/assets/new.txt", Over::Nothing, &mut |_| 0),
            with.files.delete("/assets/read.txt"),
            with.files.rename("/assets/read.txt", "mine.txt"),
        ];
        assert_eq!(changes, [Err(Trouble::Protected); 4], "whatever its rights are");
        Self(found)
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen(""));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

#[test]
fn an_app_reads_what_comes_with_it_and_never_changes_it() {
    let stage = Stage::<Reader>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    assert_eq!(stage.app().0, ["metro true 0", "read.txt false 0", "lines.txt false 11", "Verde"]);
}

/// Each key says something at another level.
struct Talker;

impl App for Talker {
    const ABOUT: oxiflipper_kit::About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen(""));
    }

    fn touch(&mut self, touch: Touch, _: bool, with: &mut With<'_>) -> Change {
        /// What takes long to say.
        struct Costly;
        impl fmt::Display for Costly {
            fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
                panic!("nobody wanted it");
            }
        }
        match touch {
            Touch::Press(Key::Up) => with.log(LogLevel::Warning, format_args!("{:02x?}", [0xCA, 0xFE])),
            Touch::Press(Key::Down) => with.log(LogLevel::Debug, format_args!("{Costly}")),
            _ => {}
        }
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

#[test]
fn a_line_that_is_not_wanted_costs_nothing() {
    let mut stage = Stage::<Talker>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.change_body(|body| body.log_level = Some(LogLevel::Warning));
    [Key::Up, Key::Down].into_iter().for_each(|key| stage.press(key));
    stage.change_body(|body| body.log_level = None);
    [Key::Up, Key::Down].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.log(), [(LogLevel::Warning, "[ca, fe]".to_owned())]);
}
