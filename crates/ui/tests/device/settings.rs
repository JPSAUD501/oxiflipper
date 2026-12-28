// SPDX-License-Identifier: GPL-3.0-only

//! The settings and the favorites, from the change to the file and back.

use oxiflipper_design::{Key, Line, Text, Turn};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Edit, Favorites, Target, Unchanged,
    options::{Kind, Unset},
    settings::LockAfter,
};

use super::stand_in::Device;

fn all(device: &Device) -> Vec<(String, String)> {
    let mut all = Vec::new();
    device
        .shell
        .each_setting(&mut |group, setting| all.push((format!("{group}.{}", setting.key), setting.now.to_owned())));
    all
}

/// What is not as it came.
fn changed(device: &Device) -> Vec<(String, String)> {
    let mut changed = Vec::new();
    device.shell.each_setting(&mut |group, setting| {
        if setting.now != setting.first {
            changed.push((format!("{group}.{}", setting.key), setting.now.to_owned()));
        }
    });
    changed
}

fn started_with<'k>(kept: impl IntoIterator<Item = (&'k str, &'k str)>) -> Device {
    let mut device = Device::new();
    kept.into_iter().for_each(|(name, value)| device.shell.bring_back(name, value));
    device
}

#[test]
fn a_restart_changes_no_setting() {
    let mut device = Device::new();
    assert_eq!(changed(&device), [], "nobody touched anything");
    let changes = [
        ("lock.after", "10min"),
        ("files.closes_after", "45"),
        ("device.language", "pt-BR"),
        ("things.label", "Ünter: # 7"),
        ("things.is_long", "on"),
    ];
    for (name, to) in changes {
        assert!(device.shell.change_for_program(name, Some(to)).is_ok(), "{name}");
    }
    // The person may let a program do more than the program may.
    device.shell.settings.lock.usb = true;
    let kept = changed(&device);
    assert_eq!(kept.len(), changes.len() + 1, "{kept:?}");
    let device_after = started_with(kept.iter().map(|(name, value)| (name.as_str(), value.as_str())));
    assert_eq!(all(&device_after), all(&device), "{kept:?}");
}

#[test]
fn what_makes_no_sense_leaves_the_rest_as_it_was() {
    let damaged = [
        ("lock.after", "11s"),
        ("lock", "1"),
        ("nobody.asks", "on"),
        ("", "on"),
        ("files.closes_after", "61"),
        ("lock.asks", "off"),
    ];
    let device = started_with(damaged);
    let mut expected = all(&Device::new());
    expected.iter_mut().find(|(name, _)| name == "lock.asks").expect("it is a setting").1 = "off".to_owned();
    assert_eq!(all(&device), expected);
}

#[test]
fn a_program_hears_why_a_setting_stays() {
    let mut device = Device::new();
    let mut set = |name, to| device.shell.change_for_program(name, to);
    assert!(matches!(set("mods.send", Some("once")), Err(Unchanged::Unset(Unset::OnlyForPerson("settings.advanced")))));
    assert!(matches!(set("lock.after", Some("1h")), Err(Unchanged::Unset(Unset::Invalid(Kind::Choice(_))))));
    assert!(matches!(set("lock.nothing", None), Err(Unchanged::Unset(Unset::NotFound))));
    // The person sees that a program did something, and Back is for that.
    assert!(set("lock.after", Some("90s")).is_ok());
    device.press(Key::Back);
    let stopped = device.shell.change_for_program("lock.after", None);
    assert!(matches!(stopped, Err(Unchanged::NotNow(ProblemCode::StoppedByPerson))));
    assert_eq!(device.shell.settings.lock.after, LockAfter::Seconds90);
    device.wait(10_000);
    device.shell.lock();
    let locked = device.shell.change_for_program("lock.after", None);
    assert!(matches!(locked, Err(Unchanged::NotNow(ProblemCode::Locked))));
}

/// A card is not written for each value that the person goes by, and nothing is lost when they lock right after.
#[test]
fn settings_are_kept_once_when_the_person_is_done() {
    let mut device = Device::new();
    device.press(Key::Down);
    device.wait(3000);
    assert_eq!(device.shell.has_settings_to_keep(), None, "nothing changed");

    device.press(Key::Down);
    device.shell.settings.turn = Turn::Portrait;
    assert_eq!(device.shell.has_settings_to_keep(), None, "there may be more");
    device.wait(2000);
    let kept = device.shell.has_settings_to_keep().expect("they are not as they were");
    assert_eq!(device.shell.has_settings_to_keep(), Some(kept), "nobody kept them yet");
    device.press(Key::Down);
    device.shell.settings.turn = Turn::Landscape;
    device.shell.settings.lock.asks = false;
    device.shell.settings_are_kept(kept);
    device.shell.lock();
    let kept = device.shell.has_settings_to_keep().expect("what changed meanwhile, and before the lock");
    device.shell.settings_are_kept(kept);
    assert_eq!(device.shell.has_settings_to_keep(), None);
}

fn thing(path: &str) -> Target {
    Target::Thing(Line::of(path))
}

/// Does to the file what the device asks for, as whoever has the card will.
fn write(favorites: &mut Favorites, file: &mut Vec<Target>) {
    while let Some(edit) = favorites.next().cloned() {
        let is_moved = matches!(edit, Edit::Moved { .. });
        match edit {
            Edit::Add { at, target } => file.insert(at, target),
            Edit::Remove { at } => drop(file.remove(at)),
            Edit::Shift { from, to } => {
                let target = file.remove(from);
                file.insert(to, target);
            }
            Edit::Reset => file.clear(),
            Edit::Moved { from, to } => {
                file.iter_mut().for_each(|one| *one = one.moved(from.as_str(), to.as_str()).unwrap_or(one.clone()));
            }
        }
        if is_moved {
            favorites.fill(file.iter().cloned());
        } else {
            favorites.is_done();
        }
    }
}

#[test]
fn a_mark_stays_with_its_thing() {
    // What is done with the first thing in the list, on which row the answer is, and where the mark is then.
    let cases = [
        ("Rename", 1, "/ext/nfc/Porta.nfc"),
        ("Move", 1, "/ext/nfc/Trabalho/Casa.nfc"),
        ("Rename", 0, "/ext/nfc/Casa.nfc"),
        ("Delete", 0, "/ext/nfc/Casa.nfc"),
        ("Delete", 1, ""),
    ];
    for (action, answer, expected) in cases {
        let mut file = vec![thing("/ext/subghz/Garagem.sub"), Target::Place(Text::of("infrared.learn"))];
        let mut device = Device::new();
        device.shell.favorites.fill(file.iter().cloned());
        device.press(Key::Ok);
        device.press(Key::Ok);
        device.does("Favorite");
        write(&mut device.shell.favorites, &mut file);
        assert_eq!(file.last(), Some(&thing("/ext/nfc/Casa.nfc")));

        device.press(Key::Back);
        device.press(Key::Ok);
        device.does(action);
        (0..answer).for_each(|_| device.press(Key::Down));
        device.press(Key::Ok);
        device.wait(1500);
        write(&mut device.shell.favorites, &mut file);
        let left = file.get(2).map_or("", |target| target.parts().1);
        assert_eq!((left, file.len()), (expected, 2 + usize::from(!expected.is_empty())), "{action} {answer}");
        for (row, target) in file.iter().enumerate() {
            assert_eq!(device.shell.favorites.row(target), Some(row));
        }
    }
}

#[test]
fn what_comes_back_from_the_trash_has_its_row_again() {
    let mut file: Vec<_> = (0..Favorites::MOST).map(|at| thing(&format!("/ext/nfc/{at}.nfc"))).collect();
    let first = file.clone();
    let mut favorites = Favorites::default();
    assert_eq!(favorites.add(thing("/ext/a"), None), Err(ProblemCode::NoCard), "nobody read the file yet");
    favorites.fill(file.iter().cloned());
    assert_eq!(favorites.add(thing("/ext/one more.nfc"), None), Err(ProblemCode::Full));

    let row = favorites.remove(&first[40]).expect("the card is in").expect("it is one");
    favorites.shift(3, 90).expect("both are there");
    assert_eq!(favorites.shift(3, 4), Err(ProblemCode::Busy), "the card has not even the first one");
    write(&mut favorites, &mut file);
    favorites.shift(90, 3).expect("both are there");
    favorites.add(first[40].clone(), Some(row)).expect("there is room");
    write(&mut favorites, &mut file);
    assert_eq!(file, first);
}

/// A folder takes the marks of all that is in it along, and of nothing beside it.
#[test]
fn a_folder_takes_its_marks_along() {
    let folder = |path| Target::Folder(Line::of(path));
    let mut file = vec![thing("/ext/nfc/Casa/a.nfc"), thing("/ext/nfc/Casa 2/a.nfc"), folder("/ext/nfc/Casa")];
    let mut favorites = Favorites::default();
    favorites.fill(file.iter().cloned());
    favorites.shift(0, 1).expect("both are there");
    favorites.shift(1, 0).expect("both are there");
    write(&mut favorites, &mut file);
    favorites.moved(&Line::of("/ext/nfc/Casa"), &Line::of("/ext/Minha"), true).expect("there is room");
    assert_eq!(favorites.shift(0, 1), Err(ProblemCode::Busy), "it is not known here what they are");
    write(&mut favorites, &mut file);
    let expected = [thing("/ext/Minha/a.nfc"), thing("/ext/nfc/Casa 2/a.nfc"), folder("/ext/Minha")];
    assert_eq!(file, expected);
    assert_eq!(favorites.row(&expected[0]), Some(0));
}
