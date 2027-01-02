// SPDX-License-Identifier: GPL-3.0-only

//! What holds for every screen of every area. An area is in here from the day it has a scene.

use std::{collections::HashSet, thread};

use oxiflipper_design::{Fit, Frame, HOLD, Key, Takes, Text, Turn};
use oxiflipper_files::{Data, Line, Writer, parts};
use oxiflipper_gallery::Child;
use oxiflipper_protocol::oxi::{ProblemCode, ScreenAction, ScreenContent, ScreenKind, ScreenSays};
use oxiflipper_ui::{
    Both, By, Change, Ending, Groups, Language, Settings, Told, Work as _, groups, options,
    options::{Kind, Number, Rgb, Setting, Unset},
};

use crate::device;

use device::{Device, System};

/// The same, when it has been there for a moment and nothing on it moves.
fn each_scene(mut give: impl FnMut(&str, Device)) {
    each_new_scene(|name, mut device| {
        device.wait_and(500, &mut |_| {});
        give(name, device);
    });
}

/// Each way to hold the device in each language.
fn each_way() -> impl Iterator<Item = (Turn, Language)> {
    Turn::ALL.into_iter().flat_map(|turn| Language::ALL.map(|language| (turn, language)))
}

/// Gives each scene in each way, with what to call it.
fn each_new_scene(mut give: impl FnMut(&str, Device)) {
    each_way().for_each(|way| each_new_scene_in(way, &mut give));
}

fn each_new_scene_in((turn, language): (Turn, Language), mut give: impl FnMut(&str, Device)) {
    each_in((turn, language), &mut give);
    for guest in System::guests() {
        let mut show = |keys: &[Key]| {
            let mut device = Device::new(System::default(), turn, language);
            assert!(device.shell.come(guest.scene()).is_ok(), "there is room for one");
            device.wait_and(if keys.is_empty() { 100 } else { 1000 }, &mut |_| {});
            keys.iter().for_each(|key| press(&mut device, *key));
            let name = format!("{}, {turn:?}, {language:?}", device.screen());
            give(&name, device);
        };
        show(&[]);
        if let Some(details) = guest.details() {
            show(&[vec![Key::Down; details], vec![Key::Ok]].concat());
        }
    }
}

/// Without what comes over them.
fn each_of_an_area(mut give: impl FnMut(&str, Device)) {
    each_way().for_each(|way| each_in(way, &mut give));
}

fn each_in((turn, language): (Turn, Language), give: &mut impl FnMut(&str, Device)) {
    System::scenes(&mut |words, system| {
        let mut device = Device::new(system, turn, language);
        let name = format!("{} {words}, {turn:?}, {language:?}", device.screen());
        give(&name, device);
    });
}

/// The chip sleeps on what a picture says of the next one. What moves and does not say so would stand still.
#[test]
fn what_moves_says_so() {
    let (mut at, mut rested, mut moved) = (0, 0, 0);
    each_new_scene(|name, mut device| {
        // Each of them in some way to hold it. All of them would take minutes.
        at += 1;
        if at % 5 != 0 {
            return;
        }
        device.shell.show_on(&mut Frame::new());
        for _ in 0..40 {
            let (is_at_rest, before) = (device.shell.next_picture().is_none(), device.shell.revision());
            device.wait_and(110, &mut |_| {});
            // It is looked at whether it asks for that or not.
            _ = device.shell.happened(|_| Change::Progress);
            let is_other = device.shell.show_on(&mut Frame::new()) && device.shell.revision() == before;
            assert!(!is_at_rest || !is_other, "{name} is another picture at {} ms", device.now);
            *if is_at_rest { &mut rested } else { &mut moved } += 1;
        }
    });
    assert!(moved > 0 && rested > moved, "{rested} rested and {moved} did not");
}

fn press(device: &mut Device, key: Key) {
    device.press_for(key, 50, &mut |_| {});
}

#[test]
fn all_that_we_say_can_be_read() {
    let mut broken = Vec::new();
    each_scene(|name, device| {
        // A name that is not ours may be shortened.
        if device.shell.draw().fit() == Fit::Broken {
            broken.push(name.to_owned());
        }
    });
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn each_screen_has_a_name_that_no_other_one_has() {
    let mut names = HashSet::new();
    System::scenes(&mut |words, system| {
        let mut device = Device::new(system, Turn::Landscape, Language::English);
        let name = (device.screen(), words);
        assert!(names.insert(name.clone()), "there are two of {name:?}");
        // What is wrong with the card is said over whatever is open, and so is what is on its way from there.
        let is_known = System::cards()
            .map(|card| card.name())
            .chain(["sdcard", "opening"])
            .any(|area| name.0.strip_prefix(area).is_some_and(|screen| screen.is_empty() || screen.starts_with('.')));
        assert!(is_known, "{name:?} is of no area");
    });
}

#[test]
fn what_an_area_offers_opens_by_its_name() {
    for card in System::cards() {
        for entry in card.entries() {
            let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
            let name = format!("{}.{entry}", card.name());
            assert!(device.shell.open(&name, None).is_ok(), "{name}");
            assert_eq!(device.screen(), name);
        }
    }
}

#[test]
fn every_place_is_in_an_area() {
    for place in oxiflipper_shortcuts::places() {
        let area = place.screen.split('.').next();
        assert!(System::cards().any(|card| Some(card.name()) == area), "{} leads to {}", place.name, place.screen);
    }
}

/// What a program is told that OK does is what OK does.
#[test]
fn a_program_reads_what_the_person_sees() {
    each_scene(|name, mut device| {
        let frame = device.shell.draw();
        // A long list is read in parts.
        let mut first = 0;
        let told = loop {
            let (told, next) = device.shell.look(first).lend(|screen| {
                let (of_rows, next) = match screen.content {
                    ScreenContent::Rows(rows) => {
                        // The key OK of a pad is a row too.
                        let row = rows.rows.iter().find(|row| row.is_selected || row.value == "OK");
                        let next = first + rows.rows.len();
                        (
                            row.and_then(|row| row.ok),
                            Some(next).filter(|next| row.is_none() && *next < rows.count as usize),
                        )
                    }
                    _ => (None, None),
                };
                (of_rows.or(screen.ok).map(|ScreenAction { is_held, sends, .. }| (is_held, sends)), next)
            });
            let Some(next) = next else { break told };
            first = next;
        };
        // The keyboard says what its own keys do.
        let seen =
            frame.takes().zip(frame.meaning(Key::Ok)).map(|(takes, meaning)| (takes == Takes::Hold, meaning.sends));
        assert_eq!(told, seen, "{name}");
    });
}

/// The pieces follow each other without a gap, and end.
#[test]
fn a_program_reads_all_of_a_long_screen_in_pieces() {
    let mut pages = 0;
    each_scene(|name, mut device| {
        let mut first = 0;
        loop {
            let (from, here, count) = device.shell.look(first).lend(|screen| match screen.content {
                ScreenContent::Rows(rows) => (rows.first, rows.rows.len(), rows.count),
                ScreenContent::Lines(lines) => (lines.first, lines.lines.len(), lines.count),
                ScreenContent::Unknown => panic!("{name} has nothing"),
            });
            assert_eq!(from as usize, first, "{name}");
            first += here;
            // A file has more lines than anybody waits for here.
            if first >= (count as usize).min(200) {
                assert!(first <= count as usize, "{name}: {first} of {count}");
                break;
            }
            assert!(here > 0, "{name}: {first} of {count}");
            pages += 1;
        }
    });
    assert!(pages > 0);
}

#[test]
fn a_program_can_choose_whatever_it_reads() {
    // To choose uses up a scene, so each time that all of them are made takes one more row of each.
    for at in 0.. {
        let mut is_over = true;
        System::scenes(&mut |words, system| {
            let mut device = Device::new(system, Turn::Landscape, Language::English);
            let look = device.shell.look(0);
            let node = look.lend(|screen| match screen.content {
                ScreenContent::Rows(rows) => rows.rows.iter().map(|row| row.node).filter(|node| *node != 0).nth(at),
                _ => None,
            });
            let Some(node) = node else { return };
            is_over = false;
            let done = device.shell.choose(look.revision(), node);
            // What is for the person alone is refused, in whatever way a program asks for it.
            let is_for_person = done == Err(ProblemCode::Refused)
                && device.shell.press_key(0, Key::Ok, true) == Err(ProblemCode::Refused);
            assert!(done.is_ok() || is_for_person, "{} {words}, {node}: {done:?}", look.name());
        });
        if is_over {
            break;
        }
    }
}

/// Whatever keyboard an area shows takes the letters of a program. It saves nothing by that.
#[test]
fn a_program_types_on_every_keyboard() {
    let mut keyboards = 0;
    each_scene(|name, mut device| {
        let lines = |device: &mut Device| {
            device.shell.look(0).lend(|screen| {
                let text = match screen.content {
                    ScreenContent::Lines(lines) => lines.lines.first().map_or("", |line| line.text),
                    _ => "",
                };
                (screen.kind == ScreenKind::Keyboard).then(|| text.to_owned())
            })
        };
        let (screen, said) = (device.screen(), lines(&mut device));
        match (device.shell.type_text(0, "A", true), said) {
            (Ok(()), Some(_)) => {
                keyboards += 1;
                assert!(lines(&mut device).is_some_and(|text| text.starts_with('A')), "{name}");
                assert_eq!(device.screen(), screen, "it only typed");
            }
            // It saves what was typed before.
            (Err(ProblemCode::Busy), Some(text)) => assert!(!text.is_empty(), "{name}"),
            // One that types on a computer has no text of its own.
            (Err(ProblemCode::NotFound), Some(_)) => assert!(screen.starts_with("computer."), "{name}"),
            (Err(_), None) => {}
            (typed, _) => panic!("{name}: {typed:?}"),
        }
    });
    assert!(keyboards > 0);
}

#[test]
fn back_leads_out_of_every_screen() {
    const MOST: usize = 8;
    each_scene(|name, mut device| {
        // Its work ends it, and no key.
        if device.shell.look(0).lend(|screen| screen.says) == ScreenSays::Critical {
            return;
        }
        for _ in 0..MOST {
            press(&mut device, Key::Back);
        }
        assert_eq!(device.screen(), "home.dolphin", "{name}");
    });
}

#[test]
fn no_way_through_it_leads_to_words_that_cannot_be_read() {
    // It takes the longest by far of all that is in here, so each way has a core.
    thread::scope(|all| {
        for (seed, way) in (1..).zip(each_way()) {
            all.spawn(move || {
                let mut child = Child::new(seed);
                each_new_scene_in(way, |name, device| child.play(device.shell, name));
            });
        }
    });
}

/// With a real row, which goes past the other hand on the way to portrait.
#[test]
fn turning_it_back_keeps_the_hand_that_holds_it() {
    let turn = |device: &mut Device| {
        device.press_for(Key::Back, HOLD, &mut |_| {});
        press(device, Key::Down);
        press(device, Key::Ok);
        device.shell.settings.turn
    };
    // A key that stays down for long is still only one step.
    for (hand, key, steps, length) in [
        (Turn::Landscape, Key::Ok, 2, 50),
        (Turn::Landscape, Key::Right, 2, 900),
        (Turn::Landscape, Key::Left, 1, 50),
        (Turn::LeftHanded, Key::Ok, 1, 50),
        (Turn::LeftHanded, Key::Left, 2, 900),
    ] {
        let mut device = Device::new(System::default(), hand, Language::English);
        device.shell.settings.is_left_handed = hand == Turn::LeftHanded;
        assert_eq!(device.shell.open("settings.display", None), Ok(()));
        // A key does nothing right after a program changed the picture.
        device.wait_and(1_000, &mut |_| {});
        press(&mut device, Key::Down);
        (0..steps).for_each(|_| device.press_for(key, length, &mut |_| {}));
        assert!(device.shell.settings.turn == Turn::Portrait, "{key:?} {steps}");
        let turns = [turn(&mut device), turn(&mut device), turn(&mut device)];
        assert_eq!(turns, [hand, Turn::Portrait, hand], "{key:?} {steps}");
    }
}

#[test]
fn the_back_that_stops_a_program_does_not_leave_the_screen_too() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    assert_eq!(device.shell.open("settings.display", None), Ok(()));
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "settings.display");
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "settings");
}

/// Whoever does a work can end it, also without the person.
#[test]
fn a_work_that_is_over_leaves_no_screen_that_says_it_goes_on() {
    let mut works = HashSet::new();
    each_of_an_area(|name, mut device| {
        let Some(order) = device.next(|_| Some(1)) else { return };
        let work = order.work.name().to_owned();
        works.insert(work.clone());
        device.shell.tell(order.number, Told::Over(Ending::Stopped));
        assert_eq!(device.shell.look(0).lend(|screen| screen.says), ScreenSays::Nothing, "{name}");
        // Where it leads back to may have work of its own.
        assert!(device.next(|_| Some(2)).is_none_or(|next| next.work.name() != work), "{name}");
    });
    assert!(works.contains("infrared.learn") && works.contains("files.list"), "{works:?}");
}

options! {
    /// One of each kind.
    struct Kinds {
        shows: bool = true => Both("Shows", "Mostra"),
        kind: Turn = Turn::Portrait => Both("Kind", "Tipo"),
        contrast: Number<-8, 8, 2> = Number::near(3) => Both("Contrast", "Contraste"),
        name: Text<16> = Text::EMPTY => Both("Shown as", "Aparece como"),
        color: Rgb = Rgb([0xff, 0x80, 0]) => Both("Color", "Cor"),
        pairs: bool = false => @person Both("Pairs", "Pareia"),
    }
}

#[derive(Default)]
struct One {
    kinds: Kinds,
}

groups! { One { kinds } }

/// The settings of the areas and of the device, as whoever keeps them in a file goes through them, and as a program does.
#[test]
fn every_setting_can_be_given_back_as_it_was_read() {
    fn keep(options: &dyn Groups) -> Vec<(String, String, Kind, bool)> {
        let mut kept = Vec::new();
        options.each(&mut |group, Setting { key, kind, is_only_for_person, now, .. }| {
            kept.push((format!("{group}.{key}"), (*now).to_owned(), *kind, *is_only_for_person));
        });
        kept
    }
    fn check(options: &mut dyn Groups) {
        for (key, now, kind, is_only_for_person) in keep(options) {
            assert!(options.set(&key, Some(&now), By::Person).is_ok(), "{key} is {now}");
            let agent = options.set(&key, Some(&now), By::Agent);
            assert_eq!(matches!(agent, Err(Unset::OnlyForPerson(_))), is_only_for_person, "{key}");
            // What it says that it can be, it can be.
            let ends = match kind {
                Kind::Switch => vec!["on".to_owned(), "off".to_owned()],
                Kind::Choice(names) => names.iter().map(str::to_owned).collect(),
                Kind::Number { least, most, step } => {
                    [least, least + step, most].into_iter().map(|number| number.to_string()).collect()
                }
                Kind::Text { least, most } => vec!["a".repeat(most), "a".repeat(least)],
                Kind::Color => vec!["#000000".to_owned(), "#FFFFFF".to_owned()],
            };
            assert!(ends.len() > 1, "{key} is no choice");
            for end in &ends {
                assert!(options.set(&key, Some(end), By::Person).is_ok(), "{key}: {end}");
                assert!(keep(options).iter().any(|(other, now, ..)| *other == key && now == end), "{key}: {end}");
            }
            // And it can be nothing else.
            for wrong in ["none\nof them", "1", "9", "#12", "#+12345", "a name that is far too long for it"] {
                let refused = options.set(&key, Some(wrong), By::Person);
                let is_kept = keep(options).iter().any(|(other, now, ..)| *other == key && now == wrong);
                assert_eq!(refused.is_ok(), is_kept, "{key}: {wrong}");
                assert!(is_kept || matches!(refused, Err(Unset::Invalid(_))), "{key}: {wrong}");
            }
            assert!(options.set(&key, None, By::Person).is_ok());
        }
        assert!(matches!(options.set("kinds.nobody", None, By::Person), Err(Unset::NotFound)));
    }

    let mut kinds = One::default();
    let first = keep(&kinds);
    check(&mut kinds);
    // Without a value each has its first one again.
    let texts = |kept: &[(String, String, Kind, bool)]| {
        kept.iter().map(|(key, now, ..)| (key.clone(), now.clone())).collect::<Vec<_>>()
    };
    assert_eq!(texts(&keep(&kinds)), texts(&first));
    assert_eq!(kinds.kinds.contrast.get(), 2);

    // Through a file, with whatever a person can type.
    kinds.kinds.name = Text::of(" #a: b ");
    kinds.kinds.contrast = Number::near(-8);
    let kept = keep(&kinds);
    let lines = kept.iter().map(|(key, now, ..)| Line::Field(key.as_str(), Data::Text(now)));
    let mut writer = Writer::new(lines);
    let mut file = Vec::new();
    let mut piece = [0; 7];
    while let count @ 1.. = writer.fill(&mut piece) {
        file.extend_from_slice(&piece[..count]);
    }
    let mut back = One::default();
    parts(&file, |part| {
        if let Some(field) = part.field {
            back.set(field.key, Some(field.value.text().expect(field.key)), By::Person).expect(field.key);
        }
        Ok::<_, ()>(())
    })
    .expect("nothing was wrong");
    assert_eq!(texts(&keep(&back)), texts(&kept));

    let mut system = System::default();
    assert!(!keep(&system.options).is_empty());
    check(&mut system.options);
    check(&mut Settings { sound: Some(true), ..Settings::new(Language::Portuguese, Turn::Landscape) });
}
