// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::math::QUARTER;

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

#[test]
fn a_turn_comes_round() {
    let mut angle: Angle = 0;
    for _ in 0..4 {
        let next = angle.wrapping_add(QUARTER);
        let (one, other) = (way(angle).turned(), way(next));
        assert_eq!(one, other);
        angle = next;
    }
}
