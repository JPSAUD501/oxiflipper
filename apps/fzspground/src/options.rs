// SPDX-License-Identifier: GPL-3.0-only AND MIT

//! What a person chooses in space, and its file, which is the one of Momentum's app: eight numbers with a space between
//! two. The first, the third and the fourth of them are in thousandths there.

use core::fmt::Write as _;

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Files, Over, Trouble};
use oxiflipper_scenery::{Amount, Setting, Turned};

/// Where Momentum's app has it. When the person did not let the app go there, it is in the folder of the app.
const SHARED: &str = "/ext/spground.cfg";
const OWN: &str = "spground.cfg";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Gravity,
    Planets,
    Interval,
    GridSpeed,
    Spacing,
    Trail,
    Speed,
    Debris,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    pub gravity: Amount,
    pub planets: Amount,
    /// Tenths of a second from one asteroid to the next. Momentum's app asks for it, and then there is always one every
    /// half a second. So that is how it begins here.
    pub interval: Amount,
    /// Dots in a second.
    pub grid_speed: Amount,
    /// Dots.
    pub spacing: Amount,
    /// Seconds.
    pub trail: Amount,
    pub speed: Amount,
    /// Pieces of each asteroid that breaks.
    pub debris: Amount,
}

impl Choice {
    /// In the order of the file, and of the list in Momentum's app.
    pub const ALL: &'static [Self] = &[
        Self::Gravity,
        Self::Planets,
        Self::Interval,
        Self::GridSpeed,
        Self::Spacing,
        Self::Trail,
        Self::Speed,
        Self::Debris,
    ];

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Gravity => Both { english: "Gravity", portuguese: "Gravidade" },
            Self::Planets => Both { english: "Planets", portuguese: "Planetas" },
            Self::Interval => Both { english: "Rocks", portuguese: "Rochas" },
            Self::GridSpeed => Both { english: "Grid speed", portuguese: "Grade: vel." },
            Self::Spacing => Both { english: "Grid gap", portuguese: "Grade: vão" },
            Self::Trail => Both { english: "Trail", portuguese: "Rastro" },
            Self::Speed => Both { english: "Rock speed", portuguese: "Vel. rocha" },
            Self::Debris => Both { english: "Debris", portuguese: "Destroços" },
        }
    }

    /// How much one of ours is in the file.
    const fn scale(self) -> i64 {
        match self {
            Self::Gravity | Self::GridSpeed => 1_000,
            Self::Interval => 100,
            Self::Planets | Self::Spacing | Self::Trail | Self::Speed | Self::Debris => 1,
        }
    }
}

impl Options {
    /// Until the person chooses others.
    pub const FIRST: Self = Self {
        gravity: Amount::new(50, 1, 100),
        planets: Amount::new(3, 1, 8),
        interval: Amount::new(5, 1, 50),
        grid_speed: Amount::new(16, 1, 32),
        spacing: Amount::new(16, 1, 32),
        trail: Amount::new(1, 0, 5),
        speed: Amount::new(2, 1, 5),
        debris: Amount::new(10, 0, 50),
    };

    const fn get(&self, choice: Choice) -> Amount {
        match choice {
            Choice::Gravity => self.gravity,
            Choice::Planets => self.planets,
            Choice::Interval => self.interval,
            Choice::GridSpeed => self.grid_speed,
            Choice::Spacing => self.spacing,
            Choice::Trail => self.trail,
            Choice::Speed => self.speed,
            Choice::Debris => self.debris,
        }
    }

    const fn place(&mut self, choice: Choice) -> &mut Amount {
        match choice {
            Choice::Gravity => &mut self.gravity,
            Choice::Planets => &mut self.planets,
            Choice::Interval => &mut self.interval,
            Choice::GridSpeed => &mut self.grid_speed,
            Choice::Spacing => &mut self.spacing,
            Choice::Trail => &mut self.trail,
            Choice::Speed => &mut self.speed,
            Choice::Debris => &mut self.debris,
        }
    }

    pub const fn setting(&self, choice: Choice) -> Setting {
        let amount = self.get(choice).get();
        match choice {
            Choice::Interval => Setting::Tenths(amount),
            Choice::Trail => Setting::Seconds(amount),
            Choice::Gravity
            | Choice::Planets
            | Choice::GridSpeed
            | Choice::Spacing
            | Choice::Speed
            | Choice::Debris => Setting::Number(amount),
        }
    }

    pub fn change(&mut self, choice: Choice, turned: Turned) {
        self.place(choice).turn(turned);
    }

    /// What is missing in the file, or cannot be, is as in the beginning.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut text = [0; 128];
        let count = match files.read(SHARED, 0, &mut text) {
            Err(Trouble::NotAllowed) => files.read(OWN, 0, &mut text),
            read => read,
        };
        Self::from_text(str::from_utf8(&text[..count.unwrap_or(0)]).unwrap_or_default())
    }

    pub fn from_text(text: &str) -> Self {
        let mut options = Self::FIRST;
        for (choice, word) in Choice::ALL.iter().zip(text.split_ascii_whitespace()) {
            let Ok(number) = word.parse::<i64>() else { break };
            // There is no end of a line when Momentum's app wrote it, and then nobody chose this number: that app
            // puts another one there each time that it opens.
            if *choice != Choice::Interval || text.ends_with('\n') {
                options.place(*choice).set(number / choice.scale());
            }
        }
        options
    }

    pub fn text(&self) -> Line {
        let mut text = Line::default();
        for (at, choice) in Choice::ALL.iter().enumerate() {
            let space = if at == 0 { "" } else { " " };
            // Eight short numbers always have room.
            let _ = write!(text, "{space}{}", i64::from(self.get(*choice).get()) * choice.scale());
        }
        text
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut save = |name| {
            let text = self.text();
            let mut bytes = text.as_str().bytes().chain(*b"\n");
            files.save(name, Over::Itself, &mut |piece| {
                piece.iter_mut().map_while(|place| bytes.next().map(|byte| *place = byte)).count()
            })
        };
        match save(SHARED) {
            Err(Trouble::NotAllowed) => save(OWN),
            saved => saved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Momentum's app writes is the same options here, and what we write is what it would have written. All but
    /// the time between two asteroids, which that app never had from the person.
    #[test]
    fn the_file_is_the_one_of_momentum() {
        let golden = oxiflipper_golden::open("apps/fzspground");
        for case in golden.cases().iter().filter(|case| case.find("file").is_some()) {
            let file = case.get("file");
            let options = Options::from_text(file);
            let others = || Choice::ALL.iter().filter(|choice| **choice != Choice::Interval);
            let amounts = others().map(|choice| options.get(*choice).get().to_string()).collect::<Vec<_>>();
            assert_eq!(amounts.join(" "), case.get("options"), "{}", case.name());
            assert_eq!(options.interval, Options::FIRST.interval, "{}", case.name());

            let ours = options.text();
            let words = ours.as_str().split(' ').zip(file.split(' ')).enumerate();
            assert!(words.into_iter().all(|(at, (our, their))| at == 2 || our == their), "{}: {file}", case.name());
        }
    }

    #[test]
    fn a_file_of_ours_keeps_the_time_between_two_asteroids() {
        assert_eq!(Options::from_text("50000 3 1200 16000 16 1 2 10\n").interval.get(), 12);
        assert_eq!(Options::from_text("990000 0 x").planets.get(), 1);
        assert_eq!(Options::from_text("990000 0 x").gravity.get(), 100);
    }
}
