// SPDX-License-Identifier: GPL-3.0-only

//! What a person could lose: their best, their game and their settings.

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language, Rgb, Trouble};
use oxiflipper_pinball0::Pinball0;
use oxiflipper_stage::{Slot, Stage};

const BEST: &str = ".best/ours/whirlpool.txt";
const TABLE: &str =
    "{\"lives\": {\"value\": 1}, \"balls\": [{\"position\": [300, 100]}], \"bumpers\": [{\"position\": [310, 400]}]}";
/// The ball stays on it.
const FLOOR: &str = "{\"balls\": [{\"position\": [300, 100]}], \"rails\": [{\"start\": [0, 600], \"end\": [640, 600], \"bounce\": 0.0}]}";

fn best(points: u32) -> String {
    format!("Filetype: Oxiflipper Pinball0 Best\nVersion: 1\nPoints: {points}\n")
}

fn stage(card: Card) -> Stage<Pinball0> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

/// Opens the third table, whose first ball earns something without a key.
fn play(stage: &mut Stage<Pinball0>) {
    press(stage, &[Key::Down, Key::Down, Key::Ok, Key::Ok]);
}

/// Until the last ball is lost.
fn lose(stage: &mut Stage<Pinball0>) {
    stage.wait(5_000);
    for _ in 0..2 {
        stage.press(Key::Ok);
        stage.wait(5_000);
    }
}

fn press(stage: &mut Stage<Pinball0>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn points(stage: &Stage<Pinball0>, file: &str) -> u32 {
    let text = stage.slot().text(file).expect("a best");
    text.lines().last().and_then(|line| line.strip_prefix("Points: ")).expect("points").parse().expect("a number")
}

#[test]
fn the_best_is_kept_however_the_game_ends() {
    // The person pauses, plays to the end, or puts the device down.
    let ways: [fn(&mut Stage<Pinball0>); 3] = [|stage| stage.press(Key::Back), lose, |stage| stage.wait(150_000)];
    for (at, end) in ways.iter().enumerate() {
        let mut stage = stage(Card::In(&[]));
        play(&mut stage);
        stage.wait(2_000);
        end(&mut stage);
        assert!(points(&stage, BEST) > 0, "way {at}");
    }
}

/// Also when the card is another one by the end of the game.
#[test]
fn only_more_points_take_the_place_of_a_best() {
    for is_another_card in [false, true] {
        for (before, is_kept) in [(100, false), (4_000_000_000, true)] {
            let mut stage = stage(Card::In(&[]));
            let put = |slot: &mut Slot| slot.put(BEST, best(before).as_bytes());
            if !is_another_card {
                stage.change_slot(put);
            }
            play(&mut stage);
            if is_another_card {
                stage.change_slot(put);
            }
            lose(&mut stage);
            assert_eq!(points(&stage, BEST) == before, is_kept);
        }
    }
}

#[test]
fn a_best_that_was_not_saved_is_saved_once_there_is_a_card() {
    for trouble in [Trouble::NoCard, Trouble::Full] {
        let mut stage = stage(Card::In(&[]));
        play(&mut stage);
        stage.change_slot(|slot| match trouble {
            Trouble::Full => slot.room = Some(10),
            other => slot.trouble = Some(other),
        });
        lose(&mut stage);
        assert_eq!(stage.slot().text(BEST), None);
        stage.change_slot(|slot| (slot.room, slot.trouble) = (None, None));
        press(&mut stage, &[Key::Back, Key::Back]);
        assert!(stage.has_left());
        assert!(points(&stage, BEST) > 0, "{trouble:?}");
    }
}

/// The card has the best of a table by its whole place, so two with one name in two folders have one each.
#[test]
fn each_table_of_the_card_has_its_own_best() {
    let mut stage = stage(Card::In(&[("tables/One.json", TABLE), ("One.json", TABLE)]));
    // The folder is first, and then the file beside it.
    press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    stage.wait(5_000);
    assert_eq!(points(&stage, ".best/card/One.txt"), 500);
    assert_eq!(stage.slot().text(".best/card/tables/One.txt"), None);
    // From the end of the list, because the folder of the bests may be in it too.
    press(&mut stage, &[Key::Back, Key::Ok, Key::Up, Key::Up, Key::Ok, Key::Ok, Key::Ok]);
    stage.wait(5_000);
    assert_eq!(points(&stage, ".best/card/tables/One.txt"), 500);
}

#[test]
fn a_table_that_was_opened_elsewhere_is_played() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/Mine.json", TABLE.as_bytes());
    let mut stage = Stage::<Pinball0>::with_file(slot, "/ext/Mine.json", Language::English, Turn::Landscape);
    stage.press(Key::Ok);
    stage.wait(5_000);
    assert_eq!(points(&stage, ".best/elsewhere/ext/Mine.txt"), 500);
}

/// The balls go the same way each time, so a game that was paused has as many points in the end as one that was not.
#[test]
fn a_game_goes_on_where_it_was_paused() {
    let points = [false, true].map(|is_paused| {
        let mut stage = stage(Card::In(&[]));
        play(&mut stage);
        if is_paused {
            stage.press(Key::Back);
            stage.wait(60_000);
            // Through the list of tables as well, where another one is chosen, and not taken when it asks.
            press(&mut stage, &[Key::Back, Key::Down, Key::Ok, Key::Ok, Key::Ok]);
            assert!(stage.app().is_playing());
        }
        lose(&mut stage);
        assert!(!stage.app().is_playing());
        points(&stage, BEST)
    });
    assert_eq!(points[0], points[1]);
}

#[test]
fn the_settings_go_to_the_card_that_is_there() {
    const FILE: &str = ".pinball0.conf";
    let file = |values: [u8; 4]| {
        let [sound, light, vibration, tests] = values;
        format!(
            "Filetype: Pinball0 Settings File\nVersion: 1\nSound: {sound}\nLED: {light}\nVibrate: {vibration}\nDebug: {tests}\n"
        )
    };
    let mut stage = stage(Card::Out);
    // The card comes after the app opened.
    stage.change_slot(|slot| {
        *slot = Slot::new(Card::In(&[]));
        slot.put(FILE, file([0, 1, 1, 0]).as_bytes());
    });
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(&*file([0, 0, 1, 0])));
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(&*file([0, 0, 1, 1])));
}

#[test]
fn it_vibrates_only_when_the_person_wants_it() {
    let mut stage = stage(Card::In(&[]));
    play(&mut stage);
    assert_eq!(stage.felt(), 1);
    // The setting is under the tables, and then another ball is set free, in another game.
    press(&mut stage, &[Key::Back, Key::Back, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Down, Key::Ok, Key::Back]);
    press(&mut stage, &[Key::Down, Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    assert_eq!(stage.felt(), 1);
    assert!(stage.app().is_playing());
}

/// The lights go out twice with a tilt, and all is as before when the ball is lost, or the person pauses.
#[test]
fn a_tilt_is_seen_in_the_dark_and_felt() {
    let mut stage = stage(Card::In(&[("Floor.json", FLOOR)]));
    press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Ok, Key::Ok, Key::Ok]);
    for _ in 0..3 {
        assert_eq!(stage.backlight(), None);
        stage.wait(1_200);
        stage.tap(Key::Up);
    }
    let seen: Vec<_> = (0..4)
        .map(|_| {
            stage.wait(100);
            let seen = (stage.backlight(), stage.light());
            stage.wait(400);
            seen
        })
        .collect();
    let (dark, lit) = ((Some(0), Some(Rgb::RED)), (None, None));
    assert_eq!(seen, [dark, lit, dark, lit]);
    let felt: Vec<_> = stage.shaken().iter().map(|shaken| shaken.until - shaken.from).collect();
    assert_eq!(felt, [500, 500]);
}

/// The whole melody of a ball that is lost, also when somebody plays with the flippers meanwhile, and nothing with the
/// sound off.
#[test]
fn a_lost_ball_is_heard_when_the_person_wants_it() {
    let count = |sound: &'static str| {
        let mut stage = stage(Card::In(&[]));
        stage.change_slot(|slot| slot.put(".pinball0.conf", sound.as_bytes()));
        press(&mut stage, &[Key::Up, Key::Up, Key::Ok, Key::Back, Key::Down, Key::Down]);
        play(&mut stage);
        for _ in 0..100 {
            stage.tap(Key::Left);
        }
        stage.heard().windows(12).filter(|notes| notes.iter().all(|heard| heard.note.milliseconds == Some(50))).count()
    };
    assert_eq!(count("Filetype: Pinball0 Settings File\nVersion: 1\nSound: 1\n"), 1);
    assert_eq!(count("Filetype: Pinball0 Settings File\nVersion: 1\nSound: 0\n"), 0);
}

/// One second after the game began or after the last push, also when the ball waited in that time.
#[test]
fn a_ball_that_was_just_set_free_can_be_pushed() {
    for (open, felt) in [(5_000, 2), (300, 1)] {
        let mut stage = stage(Card::In(&[]));
        press(&mut stage, &[Key::Down, Key::Down]);
        stage.tap(Key::Ok);
        stage.wait(open);
        stage.tap(Key::Ok);
        stage.wait(300);
        stage.tap(Key::Up);
        assert_eq!(stage.felt(), felt, "after {open} ms");
    }
}
