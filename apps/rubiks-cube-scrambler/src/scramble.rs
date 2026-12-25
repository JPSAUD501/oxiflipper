// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_files::Fault;
use oxiflipper_kit::Random;

/// How many moves there are.
pub const MOVES: usize = 20;
const FACES: [char; 6] = ['R', 'U', 'F', 'B', 'L', 'D'];
const TURNS: [&str; 3] = ["", "'", "2"];

/// Which face turns, by its letter, and how: "" is a quarter clockwise, "'" the other way and "2" a half.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub face: char,
    pub turn: &'static str,
}

impl Move {
    pub fn read(word: &str) -> Result<Self, Fault> {
        let mut letters = word.chars();
        let face = letters.next().filter(|face| FACES.contains(face));
        let turn = TURNS.into_iter().find(|turn| *turn == letters.as_str());
        face.zip(turn).map(|(face, turn)| Self { face, turn }).ok_or(Fault::Unknown)
    }
}

pub type Scramble = [Move; MOVES];

/// No face turns again before two others did, as in Momentum. There the bottom one comes less often, and here all of
/// them are as likely.
pub fn scramble(random: &mut Random) -> Scramble {
    let mut faces = FACES;
    core::array::from_fn(|at| {
        // The last two that turned are at the end, once there are two.
        let from = random.below(6 - at.min(2) as u32) as usize;
        faces[from..].rotate_left(1);
        Move { face: faces[5], turn: TURNS[random.below(3) as usize] }
    })
}

/// All of it as people write it: "R U2 F'".
pub fn written(scramble: &Scramble) -> Line {
    let mut line = Line::default();
    for (at, step) in scramble.iter().enumerate() {
        let letters = (at > 0).then_some(' ').into_iter().chain([step.face]).chain(step.turn.chars());
        letters.for_each(|letter| _ = line.push(letter));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn after_two_faces_come_those_that_come_in_momentum() {
        let golden = oxiflipper_golden::open("apps/rubiks-cube-scrambler");
        let mut random = Random::new(2026);
        let mut after: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut turns = BTreeSet::new();
        let mut count = BTreeMap::new();
        const SCRAMBLES: usize = 20_000;
        for _ in 0..SCRAMBLES {
            let scramble = scramble(&mut random);
            for moves in scramble.windows(3) {
                let [one, other, then] = [0, 1, 2].map(|at| moves[at].face);
                after.entry(format!("after {one} {other}")).or_default().insert(then.to_string());
            }
            for step in scramble {
                turns.insert(if step.turn.is_empty() { "none" } else { step.turn });
                *count.entry(step.face).or_insert(0) += 1;
            }
        }
        let joined = |all: &BTreeSet<String>| all.iter().map(String::as_str).collect::<Vec<_>>().join(" ");
        let (first, rest) = golden.cases().split_first().expect("a case");
        assert_eq!(first.get("moves"), MOVES.to_string());
        assert_eq!(first.get("turns"), turns.into_iter().collect::<Vec<_>>().join(" "));
        assert_eq!(rest.len(), after.len());
        for case in rest {
            assert_eq!(joined(&after[case.name()]), case.get("next"), "{}", case.name());
        }
        // A sixth each, by a hundredth of it.
        let each = SCRAMBLES * MOVES / 6;
        assert!(count.values().all(|count: &usize| count.abs_diff(each) < each / 100), "{count:?}");
    }
}
