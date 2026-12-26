// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_golden::Case;
use oxiflipper_kit::{Battery, Files as _, Naming, NoHardware, Random, Units};
use oxiflipper_stage::{CLOCK, Silence, Slot, Still};

use super::*;

/// The app with the clock of the recorded games, which has 20 steps a second, and the keys as Momentum takes them. There
/// a press waits while a tile slides, the last one goes first, and a move counts as its tile arrives. Ours moves at each
/// press, so here a press is given to it when Momentum's would count.
struct Played {
    app: Game15,
    slot: Slot,
    random: Random,
    steps: u32,
    /// At which steps a key that could do nothing was felt.
    felt: Vec<u32>,
    waiting: Vec<Key>,
    /// The tile that slides, and in how many steps it arrives.
    slides: Option<(Key, u32)>,
}

impl Played {
    fn with<T>(&mut self, call: impl FnOnce(&mut Game15, &mut With<'_>) -> T) -> T {
        let Self { app, slot, random, steps, .. } = self;
        let now = (u32::MAX - 100).wrapping_add(50 * *steps);
        call(
            app,
            &mut With {
                now,
                language: Language::English,
                units: Units::Metric,
                name: "Flipper",
                turn: Turn::Landscape,
                clock: CLOCK,
                battery: Battery::default(),
                naming: Naming::default(),
                random,
                files: slot,
                sound: &mut Silence,
                device: &mut Still,
                hardware: &mut NoHardware,
                room: &mut [],
            },
        )
    }

    fn press(&mut self, key: Key) {
        let is_ok = key == Key::Ok && !self.app.is_playing();
        if self.with(|app, with| app.touch(Touch::Press(key), is_ok, with)) == Change::Felt {
            self.felt.push(self.steps);
        }
    }

    fn step(&mut self) {
        self.steps += 1;
        self.with(|app, with| {
            while app.wakes().is_some_and(|then| is_over(then, with.now)) {
                app.wake(with);
            }
        });
        if !matches!(self.app.state, State::Playing) {
            return;
        }
        let key = match self.slides.take() {
            Some((key, 1)) => return self.press(key),
            Some((key, left)) => return self.slides = Some((key, left - 1)),
            None => self.waiting.pop(),
        };
        let Some(key) = key else { return };
        if way(key).is_some_and(|way| self.app.game.clone().slide(way, 0).is_some()) {
            self.slides = Some((key, 4));
        } else {
            self.press(key);
            self.waiting.clear();
        }
    }

    fn arrow(&mut self, key: Key) {
        if !matches!(self.app.state, State::Playing) {
            self.press(key);
        } else if self.waiting.len() < 16 {
            self.waiting.push(key);
        }
    }

    fn play(case: &Case) -> Self {
        let (mut slot, mut random) = (Slot::new(Card::In(&[])), Random::new(1));
        match case.get("file") {
            "none" => {}
            "empty" => slot.put("game15.save", &[]),
            _ => slot.put("game15.save", &case.hex("file")),
        }
        let (language, turn) = (Language::English, Turn::Landscape);
        let mut with = With {
            now: u32::MAX - 100,
            language,
            units: Units::Metric,
            name: "Flipper",
            turn,
            clock: CLOCK,
            battery: Battery::default(),
            naming: Naming::default(),
            random: &mut random,
            files: &mut slot,
            sound: &mut Silence,
            device: &mut Still,
            hardware: &mut NoHardware,
            room: &mut [],
        };
        let app = Game15::open(None, &mut with);
        let mut played = Self { app, slot, random, steps: 0, felt: Vec::new(), waiting: Vec::new(), slides: None };
        if matches!(played.app.state, State::Damaged) {
            played.press(Key::Ok);
        }
        // The time of a kept game goes on with the first key in ours, and at once in Momentum.
        played.with(|app, with| app.game.go_on(with.now));
        for key in case.get("keys").chars() {
            match key {
                '.' => played.step(),
                '^' => played.arrow(Key::Up),
                'v' => played.arrow(Key::Down),
                '<' => played.arrow(Key::Left),
                '>' => played.arrow(Key::Right),
                'o' => {
                    played.waiting.clear();
                    played.press(Key::Ok);
                }
                'b' => _ = played.with(|app, with| app.back(with)),
                _ => {}
            }
            // Ours asks before a game is lost, and there the answer is yes.
            if matches!(played.app.state, State::Asking { .. }) {
                played.press(Key::Down);
                played.press(Key::Ok);
            }
        }
        played.with(|app, with| app.leave(with));
        played
    }

    fn saved(&mut self) -> Vec<u8> {
        let mut bytes = vec![0; 28];
        assert_eq!(self.slot.read("game15.save", 0, &mut bytes), Ok(28));
        bytes
    }
}

/// Where ours is another one on purpose, and why.
const OTHER: &[&str] = &[
    // The clock of Momentum loses a step, of 50 ms, each time the menu closes.
    "paused in the middle of a slide",
    "the clock stands still in the menu",
    "Up and Down both go to the other row",
    "Left and Right do nothing in the menu",
    // The list has more than two rows, and opens on "Go on" each time.
    "a new game from the menu upwards",
    "the row is remembered after Back",
    // And here a step of the clock too.
    "those that wait are dropped by the menu",
    // An arrow in the list is for the list.
    "an arrow with OK in the menu moves a tile",
    // The result is there first, and only "New game" begins another one.
    "OK after the win",
    "an arrow after the win",
    "one that waits takes the win away",
    // The app closed between the last tile and the word that it is solved. There is nothing left to play.
    "solved, and not yet won",
    // No game can be won from these, so another one is dealt, and the best stays.
    "no gap",
    "two gaps",
    "a tile that there is not",
    // The most that the file has room for stays there.
    "the moves go round",
    "the clock goes round",
];

/// The best, the moves, the time and the tiles that are kept in the end, and which keys were felt.
#[test]
fn games_go_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/game15");
    let mut other = Vec::new();
    for case in golden.cases().iter().filter(|case| case.find("keys").is_some()) {
        let mut played = Played::play(case);
        let mut ours = played.saved();
        let mut theirs = case.hex_of_last();
        // A new game has other tiles in it each time.
        if case.find("deals").is_some_and(|deals| theirs[12..].iter().map(u8::to_string).eq(deals.split(' '))) {
            ours.truncate(12);
            theirs.truncate(12);
        }
        // The menu is felt too in Momentum, and a win is 2.
        let felt = played.felt.iter().map(|step| format!("1@{step}"));
        let is_felt = case.get("keys").contains('o') || felt.eq(case.all("buzz").filter(|buzz| buzz.starts_with('1')));
        if ours != theirs || !is_felt {
            other.push(case.name().to_owned());
        }
    }
    assert_eq!(other, OTHER);
}

trait Last28 {
    fn hex_of_last(&self) -> Vec<u8>;
}

impl Last28 for Case {
    fn hex_of_last(&self) -> Vec<u8> {
        let mut last = Case::new(self.name());
        last.add("saved", self.all("saved").last().expect("a save"));
        last.hex("saved")
    }
}
