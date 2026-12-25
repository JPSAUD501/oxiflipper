// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;

use super::*;

/// A foe, a wall, and a foe behind it.
const ROW: Level = Level { rows: &["############", "#P..E..#.E.#", "############"], looks: 0 };
const DOORS: Level = Level { rows: &["#########", "#PDK.L.X#", "#########"], looks: 0 };

const ON: Will = Will { walks: 1, turns: 0, shoots: false };
const SHOOT: Will = Will { walks: 0, turns: 0, shoots: true };

fn world(level: &'static Level) -> World {
    World::of(level, 0, HEALTHY)
}

#[test]
fn a_shot_stops_at_the_first_foe_and_at_a_wall() {
    let mut world = world(&ROW);
    // It is not about who shoots back.
    let mut steps = 0;
    while world.foes[0].health > 0 {
        (world.health, world.balls) = (HEALTHY, Few::default());
        world.step(SHOOT);
        steps += 1;
        assert!(steps < 200, "it never falls");
    }
    assert_eq!(world.foes[1].health, FOE_HEALTH);
    for _ in 0..100 {
        world.step(SHOOT);
    }
    assert_eq!(world.foes[1].health, FOE_HEALTH);
}

#[test]
fn a_door_opens_and_a_key_is_for_one_lock() {
    let mut world = world(&DOORS);
    world.doors.iter().for_each(|door| assert_eq!(door.open, 0));
    let went = (0..400).map(|_| world.step(ON).0).find(|went| *went != Went::On);
    assert_eq!(went, Some(Went::Out));
    assert_eq!(world.keys, 0);

    // Without the key the lock holds.
    let mut world = self::world(&DOORS);
    world.items[0].is_taken = true;
    assert!((0..400).all(|_| world.step(ON).0 == Went::On));
    assert_eq!((world.at.cell(), world.note()), ((4, 1), Some(Note::NeedsKey)));
}

/// What a line meets is where the geometry of the level has it, from everywhere and in all directions.
#[test]
fn every_line_ends_on_the_side_of_a_wall() {
    for level in &crate::level::LEVELS {
        let mut world = world(level);
        world.doors.iter_mut().for_each(|door| door.open = ONE);
        for foe in world.foes.iter() {
            for angle in (0..=u16::MAX).step_by(97) {
                let ahead = way(angle);
                let hit = world.cast(foe.at, ahead, 2 * MOST_CELLS as u32, |_, _| {}).expect("a wall");
                let end = foe.at.plus(ahead.times(hit.distance));
                let side = if hit.is_across { end.y } else { end.x };
                let from_edge = ((side + ONE / 2) & (ONE - 1)) - ONE / 2;
                assert!(from_edge.abs() < ONE / 100, "{angle}: {hit:?}");
                assert!(!world.is_open(Point::middle(hit.cell.0 as usize, hit.cell.1 as usize)));
            }
        }
    }
}

/// A game of Momentum's app, as tools/codes/doom.py says.
struct Played {
    case: &'static Case,
    world: World,
}

fn played(name: &str) -> Vec<Played> {
    let golden = Box::leak(Box::new(oxiflipper_golden::open("apps/doom")));
    let cases: Vec<_> = golden.cases().iter().filter(|case| case.name().starts_with(name)).collect();
    assert!(!cases.is_empty(), "{name}");
    let play = |case: &'static Case| {
        let rows: Vec<_> = case.get("level").split(' ').map(|row| &*String::leak(row.to_owned())).collect();
        let level = Box::leak(Box::new(Level { rows: Vec::leak(rows), looks: 0 }));
        let world = World::of(level, 0, case.get("health").parse().expect("a number"));
        Played { case, world }
    };
    cases.into_iter().map(play).collect()
}

impl Played {
    /// What a line has for each tick, from before the first one.
    fn numbers(&self, key: &str) -> Vec<i32> {
        self.case.get(key).split(' ').map(|number| number.parse().expect("a number")).collect()
    }

    /// Where the person is, and where they look.
    fn people(&self) -> Vec<(Point, Angle)> {
        let read = |all: &str| {
            let one: Vec<i32> = all.split(',').map(|one| one.parse().expect("a number")).collect();
            (Point::new(one[0], one[1]), one[2] as Angle)
        };
        self.case.get("people").split(' ').map(read).collect()
    }

    /// What the first foe does, its health and its x.
    fn foes(&self) -> Vec<(&'static str, i32, i32)> {
        let read = |all: &'static str| {
            let one: Vec<_> = all.split(',').collect();
            (one[0], one[1].parse().expect("its health"), one[2].parse().expect("its x"))
        };
        self.case.get("foes").split(' ').map(read).collect()
    }

    /// The same keys here, and the world after each tick, which is two steps.
    fn play(&mut self, mut each: impl FnMut(&World)) {
        each(&self.world);
        for keys in self.case.get("keys").split(' ') {
            let (key, ticks) = keys.split_at(1);
            let which = |more: &str, less: &str| i32::from(key == more) - i32::from(key == less);
            let will = Will { walks: which("U", "D"), turns: which("R", "L"), shoots: key == "O" };
            for _ in 0..ticks.parse().expect("ticks") {
                self.world.step(will);
                self.world.step(will);
                each(&self.world);
            }
        }
    }
}

/// How long each thing goes on that is the same for some ticks.
fn runs<T: PartialEq>(all: impl IntoIterator<Item = T>) -> Vec<(T, i32)> {
    let mut runs: Vec<(T, i32)> = Vec::new();
    for one in all {
        match runs.last_mut() {
            Some((last, count)) if *last == one => *count += 1,
            _ => runs.push((one, 1)),
        }
    }
    runs
}

#[test]
fn a_person_walks_as_far_as_in_momentum() {
    let mut game = played("walks and stops").remove(0);
    let mut people = game.people().into_iter();
    game.play(|world| {
        let (at, _) = people.next().expect("as many ticks");
        assert!(world.at.to(at).length() < ONE * 6 / 100, "{:?} {at:?}", world.at);
    });
}

/// But for the first moment of a turn, which is slower here.
#[test]
fn a_person_turns_as_fast_as_in_momentum() {
    let mut game = played("turns").remove(0);
    let (mut looks, people) = (Vec::new(), game.people());
    game.play(|world| looks.push(world.looks));
    for turn in [5..15, 20..37] {
        let by = |from: Angle, to: Angle| to.wrapping_sub(from) as i16;
        let ours = by(looks[turn.start], looks[turn.end]);
        let theirs = by(people[turn.start].1, people[turn.end].1);
        assert!((ours - theirs).abs() < 30, "{ours} {theirs}");
    }
}

#[test]
fn a_wall_is_as_far_as_in_momentum() {
    for game in played("walls after") {
        let (at, looks) = *game.people().last().expect("the last tick");
        let ahead = way(looks);
        for (column, theirs) in game.numbers("walls").into_iter().enumerate() {
            let aside = (4 * column as i32 - 128) * ONE / 128 * 66 / 100;
            let line = ahead.plus(ahead.turned().times(aside));
            let hit = game.world.cast(at, line, 2 * MOST_CELLS as u32, |_, _| {}).expect("a wall");
            let ours = (hit.distance.max(ONE) * 20) >> 16;
            assert!((ours - theirs).abs() <= 1, "{}, {column}: {ours} {theirs}", game.case.name());
        }
    }
}

#[test]
fn a_foe_comes_and_fires_as_in_momentum() {
    let mut game = played("a foe that fires").remove(0);
    let (mut moods, mut healths, mut places) = (Vec::new(), Vec::new(), Vec::new());
    game.play(|world| {
        moods.push(match world.foes[0].mood {
            Mood::Stands => "stands",
            Mood::Walks => "walks",
            Mood::Fires => "fires",
            Mood::Reaches => "reaches",
            Mood::Hurts => "hurts",
            Mood::Dead => "dead",
        });
        healths.push(i32::from(world.health));
        places.push(world.foes[0].at.x);
    });
    let theirs = runs(game.foes().into_iter().map(|(mood, ..)| mood));
    let ours = runs(moods);
    assert_eq!(ours.len(), theirs.len());
    for (ours, theirs) in ours.iter().zip(&theirs) {
        assert!(ours.0 == theirs.0 && (ours.1 - theirs.1).abs() <= 1, "{ours:?} {theirs:?}");
    }
    assert!(places.iter().zip(game.foes()).all(|(ours, (_, _, theirs))| (ours - theirs).abs() < ONE / 20));
    // A ball is there a little earlier, because it is wider here.
    let (ours, theirs) = (runs(healths), runs(game.numbers("healths")));
    assert_eq!(ours.len(), theirs.len());
    assert!(ours.iter().zip(&theirs).all(|(ours, theirs)| ours.0 == theirs.0), "{ours:?} {theirs:?}");
    assert!((ours[0].1 - theirs[0].1).abs() <= 3 && (ours[1].1 - theirs[1].1).abs() <= 1, "{ours:?} {theirs:?}");
}

#[test]
fn a_foe_within_reach_hits_as_hard_and_as_often_as_in_momentum() {
    let mut game = played("a foe within reach").remove(0);
    let mut healths = Vec::new();
    game.play(|world| healths.push(i32::from(world.health)));
    let (ours, theirs) = (runs(healths), runs(game.numbers("healths")));
    // The first one depends on how far it reaches, and the last one goes on.
    for (ours, theirs) in ours[1..].iter().zip(&theirs[1..theirs.len() - 1]) {
        assert_eq!(ours, theirs);
    }
}

/// Wherever a shot there takes something from a foe, it takes at least as much here.
#[test]
fn a_shot_is_no_weaker_than_in_momentum() {
    for mut game in played("a shot at") {
        let shot = game.numbers("guns").iter().position(|gun| *gun == 22).expect("a shot");
        let (at, looks) = game.people()[shot];
        let (before, after) = (game.foes()[shot - 1], game.foes()[shot]);
        let world = &mut game.world;
        (world.at, world.looks, world.gun, world.foes[0].at.x) = (at, looks, GUN_READY, before.2);
        world.shoot();
        assert!(i32::from(FOE_HEALTH - world.foes[0].health) >= before.1 - after.1);
    }
    let mut game = played("one shot after the other").remove(0);
    let wait = |guns: Vec<i32>, shot: i32| {
        let shots: Vec<_> = (0..guns.len()).filter(|at| guns[*at] == shot).collect();
        shots[1] - shots[0]
    };
    let theirs = wait(game.numbers("guns"), 22);
    let guns = (0..100).map(|_| {
        game.world.step(SHOOT);
        i32::from(game.world.gun)
    });
    assert_eq!(wait(guns.collect(), GUN_SHOT.into()), 2 * theirs);
}

#[test]
fn what_is_found_does_what_it_does_in_momentum() {
    for mut game in played("a medikit").into_iter().chain(played("a key")) {
        game.play(|_| {});
        let last = |key| *game.numbers(key).last().expect("the last tick");
        assert_eq!((i32::from(game.world.health), i32::from(game.world.keys)), (last("healths"), last("found")));
    }
}
