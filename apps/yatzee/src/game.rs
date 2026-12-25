// SPDX-License-Identifier: GPL-3.0-only

//! The rules, as Momentum's app has them: thirteen boxes, up to three rolls for each, and more points for a sum of 63 in
//! the first six and for every Yatzee after the first one.

pub const DICE: usize = 5;
pub const BOXES: usize = 13;
/// The rolls of a turn.
pub const ROLLS: u8 = 3;
/// The boxes of a face each, which come first.
pub const FACES: usize = 6;
/// The sum of the first six that has a bonus, and the bonus.
pub const GOAL: u16 = 63;
pub const BONUS: u16 = 35;
const EXTRA: u16 = 100;

/// The boxes after the first six.
const THREE_ALIKE: usize = 6;
const FOUR_ALIKE: usize = 7;
const FULL_HOUSE: usize = 8;
const SMALL_STRAIGHT: usize = 9;
const LARGE_STRAIGHT: usize = 10;
const CHANCE: usize = 11;
pub const YATZEE: usize = 12;

pub type Dice = [u8; DICE];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub dice: Dice,
    pub kept: [bool; DICE],
    /// How many there were in this turn. Before the first one the dice say nothing.
    pub rolls: u8,
    /// What each box got. None is one that is still free.
    pub boxes: [Option<u8>; BOXES],
    /// The Yatzees that came after the one in the box.
    pub extra: u8,
}

impl Game {
    pub const NEW: Self = Self { dice: [1; DICE], kept: [false; DICE], rolls: 0, boxes: [None; BOXES], extra: 0 };

    /// Whether it can be, whatever wrote it.
    pub fn is_right(&self) -> bool {
        let is_right = |(at, points): (usize, Option<u8>)| points.is_none_or(|points| is_worth(at, points));
        self.dice.iter().all(|die| (1..=6).contains(die))
            && self.rolls <= ROLLS
            && self.boxes.into_iter().enumerate().all(is_right)
            && (self.extra == 0 || self.boxes[YATZEE].is_some())
    }

    pub fn is_over(&self) -> bool {
        self.boxes.iter().all(Option::is_some)
    }

    /// The turn that is on now, from 1.
    pub fn turn(&self) -> usize {
        (self.boxes.iter().flatten().count() + 1).min(BOXES)
    }

    pub fn can_roll(&self) -> bool {
        self.rolls < ROLLS && !self.is_over() && (self.rolls == 0 || self.kept.contains(&false))
    }

    /// Rolls the dice that are not kept, and says whether it did.
    pub fn roll(&mut self, mut face: impl FnMut() -> u8) -> bool {
        if !self.can_roll() {
            return false;
        }
        for (die, _) in self.dice.iter_mut().zip(self.kept).filter(|(_, is_kept)| !is_kept) {
            *die = face();
        }
        self.rolls += 1;
        true
    }

    /// There is something to choose between two rolls.
    pub const fn can_keep(&self) -> bool {
        self.rolls > 0 && self.rolls < ROLLS
    }

    pub fn keep(&mut self, die: usize) {
        self.kept[die] = !self.kept[die];
    }

    /// What this box would get now, or None when nothing can go there. The box of the Yatzee takes every one that comes
    /// after the first.
    pub fn offers(&self, at: usize) -> Option<u16> {
        if self.rolls == 0 {
            return None;
        }
        match self.boxes[at] {
            None => Some(worth(&self.dice, at).into()),
            Some(_) if at == YATZEE && worth(&self.dice, YATZEE) > 0 => Some(EXTRA),
            Some(_) => None,
        }
    }

    /// Ends the turn with these dice in this box, and says whether it did.
    pub fn score(&mut self, at: usize) -> bool {
        if self.offers(at).is_none() {
            return false;
        }
        if self.boxes[at].is_some() {
            self.extra = self.extra.saturating_add(1);
        } else {
            self.boxes[at] = Some(worth(&self.dice, at));
        }
        (self.rolls, self.kept) = (0, [false; DICE]);
        true
    }

    /// What is in this box, with the Yatzees that came later.
    pub fn points(&self, at: usize) -> Option<u16> {
        let extra = if at == YATZEE { u16::from(self.extra) * EXTRA } else { 0 };
        self.boxes[at].map(|points| u16::from(points) + extra)
    }

    /// The sum of the first six.
    pub fn upper(&self) -> u16 {
        self.boxes[..FACES].iter().flatten().map(|points| u16::from(*points)).sum()
    }

    pub fn bonus(&self) -> u16 {
        if self.upper() >= GOAL { BONUS } else { 0 }
    }

    /// The bonus is in it as soon as it is sure, and not only at the end.
    pub fn total(&self) -> u16 {
        (0..BOXES).filter_map(|at| self.points(at)).sum::<u16>() + self.bonus()
    }
}

/// How many dice have each face.
fn faces(dice: &Dice) -> [u8; FACES] {
    let mut count = [0; FACES];
    for die in dice {
        count[usize::from(*die - 1) % FACES] += 1;
    }
    count
}

/// Whether so many faces in a row are all there.
fn has_row(dice: &Dice, long: usize) -> bool {
    faces(dice).windows(long).any(|row| !row.contains(&0))
}

fn worth(dice: &Dice, at: usize) -> u8 {
    let count = faces(dice);
    let most = count.into_iter().max().unwrap_or(0);
    let sum = dice.iter().sum();
    match at {
        0..FACES => count[at] * (at as u8 + 1),
        THREE_ALIKE if most >= 3 => sum,
        FOUR_ALIKE if most >= 4 => sum,
        // Five alike are not one.
        FULL_HOUSE if count.contains(&3) && count.contains(&2) => 25,
        SMALL_STRAIGHT if has_row(dice, 4) => 30,
        LARGE_STRAIGHT if has_row(dice, 5) => 40,
        CHANCE => sum,
        YATZEE if most == 5 => 50,
        _ => 0,
    }
}

/// Whether some dice are worth this in this box.
const fn is_worth(at: usize, points: u8) -> bool {
    match at {
        0..FACES => {
            let face = at as u8 + 1;
            points.is_multiple_of(face) && points / face <= DICE as u8
        }
        CHANCE => points >= 5 && points <= 30,
        THREE_ALIKE | FOUR_ALIKE => points == 0 || (points >= 5 && points <= 30),
        FULL_HOUSE => points == 0 || points == 25,
        SMALL_STRAIGHT => points == 0 || points == 30,
        LARGE_STRAIGHT => points == 0 || points == 40,
        _ => points == 0 || points == 50,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiflipper_golden::Case;

    fn dice(text: &str) -> Dice {
        let mut dice = [0; DICE];
        text.bytes().zip(&mut dice).for_each(|(digit, die)| *die = digit - b'0');
        dice
    }

    fn cases(golden: &oxiflipper_golden::Golden, is_game: bool) -> impl Iterator<Item = &Case> {
        golden.cases().iter().filter(move |case| case.name().starts_with("game") == is_game)
    }

    #[test]
    fn every_five_dice_are_worth_what_they_are_in_momentum() {
        let golden = oxiflipper_golden::open("apps/yatzee");
        let mut count = 0;
        for case in cases(&golden, false) {
            let theirs: Vec<u8> = case.get("boxes").split(' ').map(|points| points.parse().expect("points")).collect();
            let dice = dice(case.name());
            for (at, points) in theirs.into_iter().enumerate() {
                // Momentum pays 25 for three alike with any two others, unless the three are the last ones.
                let is_mistake = at == FULL_HOUSE && points == 25 && worth(&dice, THREE_ALIKE) > 0;
                let house = faces(&dice).contains(&3) && faces(&dice).contains(&2);
                let right = if is_mistake && !house { 0 } else { points };
                assert_eq!(worth(&dice, at), right, "{} in box {}", case.name(), at + 1);
            }
            count += 1;
        }
        // Every five dice, whatever their order.
        assert_eq!(count, 252);
    }

    #[test]
    fn whole_games_go_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/yatzee");
        let (mut bonuses, mut extras) = (0, 0);
        for case in cases(&golden, true) {
            let mut game = Game::NEW;
            for (key, value) in case.fields() {
                match key {
                    "roll" => {
                        let fell = dice(value);
                        let before = game.kept;
                        let mut new = fell.into_iter().zip(before).filter(|(_, is_kept)| !is_kept).map(|(die, _)| die);
                        assert!(game.roll(|| new.next().expect("a face for each die that rolls")));
                        assert_eq!(game.dice, fell, "{}", case.name());
                    }
                    "keep" => {
                        let (die, now) = value.split_once(", now ").expect("what is kept");
                        game.keep(die.parse::<usize>().expect("a die") - 1);
                        let kept: String = game.kept.map(|is_kept| if is_kept { '1' } else { '0' }).iter().collect();
                        assert_eq!(kept, now);
                    }
                    _ => {
                        let mut parts = value.split(", ");
                        let mut next = |start| parts.next().and_then(|part| part.strip_prefix(start)).expect("a part");
                        let at = next("").parse::<usize>().expect("a box") - 1;
                        assert!(game.score(at), "{} {value}", case.name());
                        let boxes: Vec<String> = (0..BOXES)
                            .map(|at| game.points(at).map_or("-".to_owned(), |points| points.to_string()))
                            .collect();
                        assert_eq!(boxes.join(" "), next("boxes "));
                        assert_eq!(game.upper().to_string(), next("upper "));
                        // Momentum only adds the bonus at the end.
                        let bonus = if game.is_over() { 0 } else { game.bonus() };
                        assert_eq!((game.total() - bonus).to_string(), next("total "));
                        assert!(game.is_right());
                    }
                }
            }
            assert!(game.is_over());
            bonuses += u32::from(game.bonus() > 0);
            extras += u32::from(game.extra);
        }
        assert!(bonuses > 0 && extras > 0, "the games have both");
    }
}
