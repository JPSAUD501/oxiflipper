// SPDX-License-Identifier: GPL-3.0-only

//! What an app gets of the card, and what is on it after something went wrong.

use crate::common;

use std::cell::Cell;

use oxiflipper_design::{Key, Line, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Card, Change, Entry, Files, Language, Over, Right, Rights, Scene, Trouble, With,
};
use oxiflipper_stage::{Slot, Stage};

const GATE: &str = "/ext/subghz/home/Gate.sub";
const GARAGE: &str = "/ext/subghz/home/Garage.SUB";

/// OK asks for a file of `subghz`, from the last one on, and Left for one of its own. The rest is up to each test, in
/// [`ACT`].
struct Tool {
    file: Option<Line>,
    results: Vec<Result<usize, Trouble>>,
    number: Option<i32>,
}

type Act = fn(&mut Tool, &mut With<'_>);

thread_local! {
    /// What Down does.
    static ACT: Cell<Option<Act>> = const { Cell::new(None) };
}

impl App for Tool {
    const ABOUT: About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    const SCENES: &'static [Scene] = &[];

    fn open(file: Option<&str>, _with: &mut With<'_>) -> Self {
        let file = file.map(|file| Line::from_format(format_args!("{file}")));
        Self { file, results: Vec::new(), number: None }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen("Tool"));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok => {
                let (title, empty) = ("Signals", "Read one first");
                let at = self.file.clone();
                return Change::Ask(Ask::Browse { title, ends: &[".sub"], empty, top: "/ext/subghz", at });
            }
            Touch::Press(Key::Down) => {
                self.results.clear();
                if let Some(act) = ACT.get() {
                    act(self, with);
                }
            }
            Touch::Press(Key::Left) => {
                return Change::Ask(Ask::File { title: "Saved", ends: ".txt", empty: "Save one first" });
            }
            Touch::Press(Key::Right) => {
                return Change::Ask(Ask::Number { title: "How many", least: 1, most: 30, number: 40, unit: "Hz" });
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.file = Some(file.clone()),
            Answer::Number(number) => self.number = Some(number),
            _ => {}
        }
        Change::Returned
    }
}

fn card() -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    for name in [GATE, GARAGE, "/ext/subghz/A.sub", "/ext/subghz/A.txt", "/ext/subghz/.hidden.sub", "/ext/nfc/Tag.nfc"]
    {
        slot.put(name, name.as_bytes());
    }
    slot
}

fn act(stage: &mut Stage<Tool>, act: Act) -> Vec<Result<usize, Trouble>> {
    ACT.set(Some(act));
    stage.press(Key::Down);
    stage.app().results.clone()
}

#[test]
fn a_person_goes_through_the_folders_and_comes_back_to_the_last_file() {
    let mut stage = Stage::<Tool>::new(card(), Language::English, Turn::Landscape);
    // The folder, and in it the second file.
    [Key::Ok, Key::Ok, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().file.as_ref().map(Line::as_str), Some(GATE));
    // It opens on that file, and one up is the one beside it.
    [Key::Ok, Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().file.as_ref().map(Line::as_str), Some(GARAGE));
    // Back goes up to the top, on the folder it came from, and then to the app.
    [Key::Ok, Key::Back, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().file.as_ref().map(Line::as_str), Some("/ext/subghz/A.sub"));
    [Key::Ok, Key::Back].into_iter().for_each(|key| stage.press(key));
    assert!(!stage.has_left());
    stage.press(Key::Back);
    assert!(stage.has_left());
}

#[test]
fn an_app_without_a_right_has_its_own_folder_and_the_file_that_was_chosen() {
    let mut stage = Stage::<Tool>::with_file(card(), GATE, Language::English, Turn::Landscape);
    let all: Act = |tool, with| {
        let list = |files: &mut dyn Files, folder| {
            let mut count = 0;
            let each = &mut |_: Entry<'_>| {
                count += 1;
                true
            };
            files.list(folder, each).map(|()| count)
        };
        let into = &mut [0; 4];
        let files = &mut *with.files;
        tool.results = vec![
            files.read(GATE, 0, into),
            files.read(GARAGE, 0, into),
            list(files, "/ext/subghz"),
            files.add("/ext/lfrfid/New.rfid", b"new").map(|()| 0),
            files.write(GATE, 0, b"?"),
            files.add("own.txt", b"own").map(|()| 0),
            files.size("/ext/apps_data/test/own.txt").map(|size| size as usize),
            list(files, ""),
        ];
    };
    stage.allow(Rights::NONE);
    let no = Err(Trouble::NotAllowed);
    assert_eq!(act(&mut stage, all), [Ok(4), no, no, no, no, Ok(0), Ok(3), Ok(1)]);
    stage.allow(Rights::NONE.with(Right::AllFiles));
    assert_eq!(act(&mut stage, all), [Ok(4), Ok(4), Ok(4), no, no, Ok(0), Ok(6), Ok(1)]);
    stage.allow(Rights::NONE.with(Right::Write));
    assert_eq!(act(&mut stage, all), [Ok(4), no, no, Ok(0), Ok(1), Ok(0), Ok(9), Ok(1)]);
    assert_eq!(stage.slot().text("/ext/lfrfid/New.rfid"), Some("new"));
}

#[test]
fn a_file_of_its_own_does_not_take_the_chosen_one_away() {
    let mut slot = card();
    slot.put("own.txt", b"own");
    let mut stage = Stage::<Tool>::new(slot, Language::English, Turn::Landscape);
    stage.allow(Rights::NONE);
    let read: Act = |tool, with| {
        let into = &mut [0; 4];
        tool.results = vec![with.files.read(GATE, 0, into), with.files.read(GARAGE, 0, into)];
    };
    let (yes, no) = (Ok(4), Err(Trouble::NotAllowed));
    [Key::Ok, Key::Ok, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(act(&mut stage, read), [yes, no]);
    [Key::Left, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().file.as_ref().map(Line::as_str), Some("own.txt"));
    assert_eq!(act(&mut stage, read), [yes, no]);
}

#[test]
fn a_number_outside_of_its_limits_is_not_an_answer() {
    let mut stage = Stage::<Tool>::new(card(), Language::English, Turn::Landscape);
    stage.press(Key::Right);
    // From 30, which is as near as it gets to 40, to 31.
    [Key::Right, Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().number, None);
    [Key::Left, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().number, Some(21));
}

/// The card goes away after each number of writes there can be.
#[test]
fn a_card_that_goes_away_leaves_what_is_promised() {
    const SIZE: usize = 1_400;
    let old = [b'o'; SIZE];
    let new = [b'n'; SIZE];
    let after = |writes, act: &dyn Fn(&mut Slot) -> Result<(), Trouble>| {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("big.bin", &old);
        slot.put("draft.bin", &new);
        slot.writes = Some(writes);
        let done = act(&mut slot);
        (done, slot)
    };
    for writes in 0..50 {
        let (done, slot) = after(writes, &|slot| slot.write("big.bin", 100, &new[100..]).map(|_| ()));
        let text = slot.bytes("big.bin").expect("a file");
        let turn = text[100..].iter().position(|byte| *byte == b'o').map_or(SIZE, |at| at + 100);
        assert!(text[turn..].iter().all(|byte| *byte == b'o') && text[..100] == old[..100]);
        assert!(turn == 100 || turn % 512 == 0 || turn == SIZE);
        assert_eq!(done.is_ok(), turn == SIZE);

        let (done, slot) = after(writes, &|slot| slot.add("log.txt", &new[..512]));
        assert_eq!(slot.bytes("log.txt").map_or(0, <[u8]>::len), if done.is_ok() { 512 } else { 0 });

        let (done, slot) = after(writes, &|slot| {
            let mut from = new.as_slice();
            slot.save("big.bin", Over::Itself, &mut |piece| std::io::Read::read(&mut from, piece).unwrap_or(0))
        });
        assert_eq!(slot.bytes("big.bin"), Some(if done.is_ok() { &new[..] } else { &old[..] }));

        let (done, slot) = after(writes, &|slot| slot.replace("draft.bin", "Big.bin"));
        assert_eq!(slot.bytes("big.bin"), Some(if done.is_ok() { &new[..] } else { &old[..] }));
        assert_eq!(slot.bytes("draft.bin").is_none(), done.is_ok());
    }
}
