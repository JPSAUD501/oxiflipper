// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_tasks::{
    Tasks,
    lists::{Kind, Lists, ROOM},
};

const NEW: &str = "+ New task\nDescribes a new task";

fn read(todo: &[u8], done: &[u8]) -> Lists {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("todo.save", todo);
    slot.put("done.save", done);
    let mut lists = Lists::default();
    lists.read(&mut slot).expect("the card is in");
    lists
}

fn stage(slot: Slot) -> Stage<Tasks> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

#[test]
fn a_file_of_momentum_has_the_same_tasks_here() {
    for case in oxiflipper_golden::open("apps/tasks").cases() {
        let (file, is_to_do) = (case.quoted("file"), case.get("list") == "todo");
        let (lists, kind) = if is_to_do { (read(&file, b""), Kind::ToDo) } else { (read(b"", &file), Kind::Done) };
        // The first task to do is the row for a new one there.
        let theirs = case.all("name").zip(case.all("about")).skip(usize::from(is_to_do));
        let theirs: Vec<_> = theirs.map(|(name, about)| (name.trim_matches('"'), about.trim_matches('"'))).collect();
        let ours: Vec<_> = (0..lists.count(kind)).map(|at| lists.task(kind, at)).map(|t| (t.name, t.about)).collect();
        assert_eq!(ours, theirs, "{}", case.name());
    }
}

#[test]
fn what_is_done_here_is_in_the_files_as_momentum_writes_them() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("todo.save", format!("{NEW}\nMilk\nTwo liters\nDentist\nOn Friday").as_bytes());
    let mut stage = stage(slot);
    // Milk is done.
    [Key::Ok, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.slot().text("todo.save"), Some(format!("{NEW}\nDentist\nOn Friday").as_str()));
    assert_eq!(stage.slot().text("done.save"), Some("Milk\nTwo liters"));
    // Then a new one, with a word about it.
    [Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
    stage.type_text("Plants");
    stage.press(Key::Ok);
    stage.type_text("The large one");
    let todo = format!("{NEW}\nDentist\nOn Friday\nPlants\nThe large one");
    assert_eq!(stage.slot().text("todo.save"), Some(todo.as_str()));
}

#[test]
fn letters_that_are_no_utf_8_are_kept_as_letters() {
    let lists = read(format!("{NEW}\n").as_bytes(), b"Caf\xe9 \xe0 dois\n\xc9 hoje");
    assert_eq!(lists.count(Kind::ToDo), 0);
    let task = lists.task(Kind::Done, 0);
    assert_eq!((task.name, task.about), ("Café à dois", "É hoje"));
}

#[test]
fn a_file_that_does_not_fit_stays_as_it_is() {
    let long = format!("{NEW}\n{}", "Milk\nTwo liters\n".repeat(ROOM / 10));
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("todo.save", long.as_bytes());
    let mut stage = stage(slot);
    [Key::Ok, Key::Right, Key::Back].into_iter().for_each(|key| stage.press(key));
    assert!(stage.has_left());
    assert_eq!(stage.slot().text("todo.save"), Some(long.as_str()));
}

#[test]
fn a_change_without_a_card_is_saved_once_there_is_one() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("todo.save", format!("{NEW}\nMilk\n").as_bytes());
    let before = slot.clone();
    let mut stage = stage(slot);
    [Key::Ok, Key::Down].into_iter().for_each(|key| stage.press(key));
    stage.change_slot(|slot| *slot = Slot::new(Card::Out));
    stage.press(Key::Ok);
    stage.change_slot(|slot| *slot = before);
    stage.press(Key::Ok);
    assert_eq!(stage.slot().text("todo.save"), Some(NEW));
    assert_eq!(stage.slot().text("done.save"), Some("Milk\n"));
}

#[test]
fn a_long_text_is_changed_whole_and_can_go_again() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("todo.save", format!("{NEW}\nMilk\nTwo liters").as_bytes());
    let mut stage = stage(slot);
    // As long as Momentum lets one be.
    let long = "Two liters, ".repeat(10) + "or more";
    assert_eq!(long.len(), 127);
    [Key::Ok, Key::Ok, Key::Ok].into_iter().for_each(|key| stage.press(key));
    stage.type_text(&long);
    assert_eq!(stage.slot().text("todo.save"), Some(format!("{NEW}\nMilk\n{long}").as_str()));
    [Key::Ok, Key::Ok].into_iter().for_each(|key| stage.press(key));
    stage.type_text("");
    assert_eq!(stage.slot().text("todo.save"), Some(format!("{NEW}\nMilk\n").as_str()));
}
