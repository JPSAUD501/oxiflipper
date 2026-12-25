// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Random;

/// The rounds that there are, as in Momentum's app.
pub const ROUNDS: u16 = 1_000;
/// How many mistakes are forgiven.
pub const LIVES: u8 = 3;
/// Moves in each number, of two bits.
const EACH: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];
}

/// Each round has one more move than the one before, and the person plays all of them again.
#[derive(Clone)]
pub struct Game {
    moves: [u32; (ROUNDS as usize).div_ceil(EACH)],
    /// The first is 1, and it is also how many moves this round has.
    pub round: u16,
    pub lives: u8,
    /// How many moves of this round the person has played.
    answered: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    Right,
    /// It was the last one of the round.
    Round,
    /// The same round comes again.
    Wrong,
    Over,
    /// There is no round after this one.
    All,
}

impl Game {
    pub fn new(random: &mut Random) -> Self {
        // Those of all rounds, so that no later one depends on when somebody pressed a key.
        let half = |random: &mut Random| random.below(1 << 16);
        let moves = core::array::from_fn(|_| half(random) << 16 | half(random));
        Self { moves, round: 1, lives: LIVES, answered: 0 }
    }

    pub const fn way(&self, at: u16) -> Way {
        let (which, place) = (at as usize / EACH, at as usize % EACH);
        Way::ALL[(self.moves[which] >> (2 * place) & 3) as usize]
    }

    /// How many rounds the person got through.
    pub const fn done(&self) -> u16 {
        self.round - 1
    }

    /// The round begins again, without a mistake.
    pub const fn again(&mut self) {
        self.answered = 0;
    }

    pub fn answer(&mut self, way: Way) -> Came {
        if way != self.way(self.answered) {
            self.answered = 0;
            let Some(lives) = self.lives.checked_sub(1) else { return Came::Over };
            self.lives = lives;
            return Came::Wrong;
        }
        self.answered += 1;
        if self.answered < self.round {
            return Came::Right;
        }
        self.answered = 0;
        self.round += 1;
        if self.round > ROUNDS { Came::All } else { Came::Round }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ways(text: &str) -> Vec<Way> {
        text.chars().map(|letter| Way::ALL["udlr".find(letter).expect("a way")]).collect()
    }

    fn with(ways: &[Way]) -> Game {
        let mut game = Game::new(&mut Random::new(1));
        for (at, way) in ways.iter().enumerate() {
            let shift = 2 * (at % EACH);
            game.moves[at / EACH] = game.moves[at / EACH] & !(3 << shift) | (*way as u32) << shift;
        }
        game
    }

    #[test]
    fn a_game_goes_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/simon_says").cases() {
            let rounds = || {
                case.all("round").map(|round| {
                    let (played, after) = round.split_once(", ").expect("what came of it");
                    let [number, shown, answers] = played.split(' ').collect::<Vec<_>>()[..] else {
                        panic!("three parts")
                    };
                    let (lives, best) = after.split_once(' ').expect("the lives and the best");
                    (number.parse::<u16>().expect("a number"), ways(shown), ways(answers), lives, best)
                })
            };
            let (_, longest, ..) = rounds().last().expect("a round");
            let mut game = with(&longest);
            for (number, shown, answers, lives, best) in rounds() {
                assert_eq!((game.round, usize::from(number)), (number, shown.len()));
                assert_eq!((0..number).map(|at| game.way(at)).collect::<Vec<_>>(), shown);
                let came = answers.iter().map(|way| game.answer(*way)).last().expect("an answer");
                let expected = match lives {
                    "over" => Came::Over,
                    _ if answers == shown => Came::Round,
                    _ => Came::Wrong,
                };
                assert_eq!(came, expected, "{}: round {number}", case.name());
                assert!(lives == "over" || lives == game.lives.to_string());
                assert_eq!(best, game.done().to_string());
            }
        }
    }

    #[test]
    fn the_last_round_has_no_next_one() {
        let mut game = with(&[]);
        let mut came = Came::Round;
        while came == Came::Round {
            for at in 0..game.round {
                came = game.answer(game.way(at));
            }
        }
        assert_eq!((came, game.done()), (Came::All, ROUNDS));
    }
}
