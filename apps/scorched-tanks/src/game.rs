// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them. The ground, the wind, how a shot flies and what it hits are those of
//! Momentum's game. It counts in fractions, and ours in ten thousandths of a dot, where every step of a shot is whole.

/// As wide as the display. A height is from the top of it, down.
pub const COLUMNS: usize = 128;
/// The longest shot takes 44 steps.
const LONGEST: usize = 48;

pub const MOST_ANGLE: u8 = 90;
pub const MOST_POWER: u8 = 100;
/// How far the middle of a tank is over the ground.
pub const TANK: i32 = 3;

const DOT: i32 = 10_000;
const GRAVITY: i32 = DOT / 2;
/// What a wind of 1 adds in each step.
const WIND: i32 = DOT / 40;

/// In thousandths. The one of the other side is read from the end.
const SINES: [i32; 91] = [
    0, 17, 35, 52, 70, 87, 105, 122, 139, 156, 174, 191, 208, 225, 242, 259, 276, 292, 309, 326, 342, 358, 375, 391,
    407, 423, 438, 454, 469, 485, 500, 515, 530, 545, 559, 574, 588, 602, 616, 629, 643, 656, 669, 682, 695, 707, 719,
    731, 743, 755, 766, 777, 788, 799, 809, 819, 829, 839, 848, 857, 866, 875, 883, 891, 899, 906, 914, 921, 927, 934,
    940, 946, 951, 956, 961, 966, 970, 974, 978, 982, 985, 988, 990, 993, 995, 996, 998, 999, 999, 1000, 1000,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tank {
    pub x: u8,
    /// From flat to straight up, always away from its own edge of the display.
    pub angle: u8,
    pub power: u8,
}

/// In ten thousandths of a dot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Shot {
    x: i32,
    y: i32,
    /// How far it goes in each step.
    across: i32,
    down: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flew {
    Further,
    Missed,
    Hit,
}

pub struct Game {
    ground: [u8; COLUMNS],
    tanks: [Tank; 2],
    pub turn: Side,
    /// To the left when it is less than zero, up to 5.
    pub wind: i8,
    shot: Option<Shot>,
    trail: [(i16, i16); LONGEST],
    /// How many points of it are there.
    trailed: usize,
    /// Where the last shot came down, on the ground or on the other tank. None is beside the display.
    pub landed: Option<(i32, i32)>,
}

/// The sine and the cosine, in thousandths.
fn slopes(angle: u8) -> (i32, i32) {
    let at = |angle: u8| SINES.get(usize::from(angle)).copied().unwrap_or_default();
    (at(angle), at(MOST_ANGLE.saturating_sub(angle)))
}

/// To the closest dot.
const fn dots(place: i32) -> i32 {
    (place + DOT / 2).div_euclid(DOT)
}

/// The hill in the middle, by what it takes from the height of the ground.
fn hill(column: usize) -> u8 {
    match column {
        46..=74 => 30 - 2 * column.abs_diff(60) as u8,
        _ => 0,
    }
}

fn ground(chance: &mut impl FnMut(u32) -> u32) -> [u8; COLUMNS] {
    const HIGHEST: i32 = 35;
    const LOWEST: i32 = 55;
    let mut ground = [0; COLUMNS];
    let mut height = 45;
    let mut from = 0;
    while from < COLUMNS {
        let slope = chance(6) as i32 - 2;
        let length = 1 + chance(6) as usize;
        let length = if slope == 0 { 1 } else { length };
        for column in ground.iter_mut().skip(from).take(length) {
            height = (height + slope).clamp(HIGHEST, LOWEST);
            // The whole stretch takes it from its first column, which is where the steps of the hill come from.
            *column = height as u8 - hill(from);
        }
        from += length;
    }
    ground
}

impl Side {
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// The way in which it shoots.
    pub const fn ahead(self) -> i32 {
        match self {
            Self::Left => 1,
            Self::Right => -1,
        }
    }
}

impl Game {
    /// A round. `chance` gives one of the numbers from 0 to one less than it gets.
    pub fn new(begins: Side, chance: &mut impl FnMut(u32) -> u32) -> Self {
        let mut tank = |x: u8| Tank { x: x + chance(21) as u8, angle: 45, power: 50 };
        let tanks = [tank(10), tank(98)];
        let wind = chance(11) as i8 - 5;
        let ground = ground(chance);
        Self { ground, tanks, turn: begins, wind, shot: None, trail: [(0, 0); LONGEST], trailed: 0, landed: None }
    }

    pub fn ground(&self, column: usize) -> i32 {
        i32::from(self.ground.get(column).copied().unwrap_or(u8::MAX))
    }

    pub const fn tank(&self, side: Side) -> &Tank {
        &self.tanks[side as usize]
    }

    /// The one whose turn it is, to be aimed.
    pub const fn aimed(&mut self) -> &mut Tank {
        &mut self.tanks[self.turn as usize]
    }

    /// Where the middle of a tank is.
    pub fn place(&self, side: Side) -> (i32, i32) {
        let x = self.tank(side).x;
        (i32::from(x), self.ground(x.into()) - TANK)
    }

    pub const fn is_flying(&self) -> bool {
        self.shot.is_some()
    }

    /// Where the shot is, also when it is over the display.
    pub fn shot(&self) -> Option<(i32, i32)> {
        self.shot.map(|shot| (dots(shot.x), dots(shot.y)))
    }

    /// The way of the last shot, also over the display.
    pub fn trail(&self) -> impl Iterator<Item = (i32, i32)> {
        self.trail.iter().take(self.trailed).map(|(x, y)| ((*x).into(), (*y).into()))
    }

    /// The end of the barrel of the one whose turn it is, where a shot begins.
    pub fn muzzle(&self) -> (i32, i32) {
        const BARREL: i32 = 8;
        let (x, y) = self.place(self.turn);
        let (sine, cosine) = slopes(self.tank(self.turn).angle);
        (x + self.turn.ahead() * (BARREL * cosine / 1000), y - (BARREL * sine + 999) / 1000)
    }

    pub fn fire(&mut self) {
        let (x, y) = self.muzzle();
        let tank = self.tank(self.turn);
        let (sine, cosine) = slopes(tank.angle);
        let power = i32::from(tank.power);
        self.shot =
            Some(Shot { x: x * DOT, y: y * DOT, across: self.turn.ahead() * cosine * power, down: -sine * power });
        self.trailed = 0;
    }

    /// The next step of the shot. After a miss there is another wind, and it is the turn of the other one.
    pub fn fly(&mut self, chance: &mut impl FnMut(u32) -> u32) -> Flew {
        let Some(mut shot) = self.shot.take() else { return Flew::Missed };
        shot.across += i32::from(self.wind) * WIND;
        shot.down += GRAVITY;
        shot.x += shot.across;
        shot.y += shot.down;

        let (x, y) = self.place(self.turn.other());
        self.landed = Some((x, y));
        let far = |place: i32, to: i32| i64::from(place - to * DOT).pow(2);
        if far(shot.x, x) + far(shot.y, y) < i64::from(4 * DOT).pow(2) {
            return Flew::Hit;
        }
        let column = usize::try_from(dots(shot.x)).ok().filter(|column| *column < COLUMNS);
        if column.is_none_or(|column| shot.y > self.ground(column) * DOT) {
            self.landed = column.map(|column| (dots(shot.x), self.ground(column)));
            self.wind = chance(11) as i8 - 5;
            self.turn = self.turn.other();
            return Flew::Missed;
        }
        if let Some(point) = self.trail.get_mut(self.trailed) {
            *point = (dots(shot.x) as i16, dots(shot.y) as i16);
            self.trailed += 1;
        }
        self.shot = Some(shot);
        Flew::Further
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::vec::Vec;

    use super::*;

    fn numbers(text: &str) -> Vec<i32> {
        text.split_whitespace().map(|number| number.parse().expect("a number")).collect()
    }

    /// What chance gave Momentum's game, one after the other.
    struct Chances(VecDeque<i32>);

    impl Chances {
        fn give(&mut self, count: u32) -> u32 {
            let chance = self.0.pop_front().expect("Momentum asks as often") as u32;
            assert!(chance < count);
            chance
        }
    }

    #[test]
    fn a_match_goes_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/scorched").cases() {
            let name = case.name();
            let mut game = None;
            let (mut flown, mut halves) = (Vec::new(), Vec::new());
            for (key, value) in case.fields() {
                match (key, &mut game) {
                    ("chances", _) => {
                        let mut chances = Chances(numbers(value).into());
                        game = Some(Game::new(Side::Left, &mut |count| chances.give(count)));
                        assert!(chances.0.is_empty(), "{name}: Momentum asks more often");
                    }
                    ("round", Some(game)) => {
                        // After the first round Momentum lets the right one begin, whoever was hit.
                        let [turn, wind, left, right] = numbers(value)[..] else { panic!("{value}") };
                        game.turn = if turn == 1 { Side::Left } else { Side::Right };
                        let ours = (game.wind.into(), game.tanks.map(|tank| tank.x.into()));
                        assert_eq!(ours, (wind, [left, right]), "{name}");
                    }
                    ("ground", Some(game)) => assert_eq!(game.ground.map(i32::from).to_vec(), numbers(value), "{name}"),
                    ("shot", Some(game)) => {
                        let [aim, start, end] = value.split(", ").collect::<Vec<_>>()[..] else { panic!("{value}") };
                        let [angle, power] = numbers(aim)[..] else { panic!("{value}") };
                        let (steps, end) = end.split_once(' ').expect("steps and an end");
                        (game.aimed().angle, game.aimed().power) = (angle as u8, power as u8);
                        game.fire();
                        let first = game.shot().expect("it flies");
                        assert_eq!([first.0, first.1].to_vec(), numbers(start), "{name}, {aim}");
                        let mut chances = Chances(VecDeque::new());
                        if let Some(wind) = end.strip_prefix("miss ") {
                            chances.0.extend(numbers(wind).iter().map(|wind| wind + 5));
                        }
                        let mut count = 1;
                        (flown, halves) = (Vec::new(), Vec::new());
                        let flew = loop {
                            match game.fly(&mut |count| chances.give(count)) {
                                Flew::Further => count += 1,
                                flew => break flew,
                            }
                            let shot = game.shot.expect("it goes on");
                            // Momentum forgets what is over the display.
                            if shot.y > 0 {
                                let (x, y) = game.trail().last().expect("it was there");
                                flown.extend([x, y]);
                                halves.extend([shot.x, shot.y].map(|place| place.rem_euclid(DOT) == DOT / 2));
                            }
                        };
                        assert_eq!((count, flew == Flew::Hit), (numbers(steps)[0], end == "hit"), "{name}, {aim}");
                    }
                    // Right between two dots Momentum takes one or the other, by what its fractions lost on the way.
                    ("way", Some(_)) => {
                        let theirs = numbers(value);
                        assert_eq!(flown.len(), theirs.len(), "{name}");
                        for ((ours, theirs), is_half) in flown.iter().zip(theirs).zip(&halves) {
                            assert!(*ours == theirs || *is_half && ours - 1 == theirs, "{name}: {value}");
                        }
                    }
                    _ => panic!("{name} has a {key}"),
                }
            }
        }
    }
}
