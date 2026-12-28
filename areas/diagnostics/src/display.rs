// SPDX-License-Identifier: GPL-3.0-only

//! The test of every dot of the display, of its voltages, and of how fast it draws.

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, FRAME, Icon, Ink, Key, List, Row, Text, Touch, View, Weight, step,
};
use oxiflipper_ports::bench::Panel;
use oxiflipper_protocol::oxi::{DisplayTest, DisplayTestBias, DisplayTestPattern, DisplayTestResult, JobFound};
use oxiflipper_ui::{Around, Both, Change, Choice as _, End, Nature, Shown, Sight, Stays, Wrong, words::common};

use crate::{
    Bias, Give, Options, Place, Screen, What,
    page::{MOVED, Page, STAY, Then, around, fill, icon, turn, turned},
    work::Found,
};

pub(crate) const DISPLAY: Both = Both("Display", "Tela");
/// Wherever it stands alone, as in the favorites.
pub(crate) const SPEED: Both = Both("Draw speed", "Vel. da tela");
/// Right under the display, in the list of the parts of the device.
pub(crate) const SPEED_OF_IT: Both = Both("Its speed", "Velocidade");

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub(crate) enum Pattern {
    Full,
    Across,
    Down,
    Board,
    Block,
}

impl Pattern {
    const ALL: [Self; 5] = [Self::Full, Self::Across, Self::Down, Self::Board, Self::Block];
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Stage {
    /// What the keys do.
    Keys,
    Test,
    Options {
        selected: usize,
    },
}

/// What the display has while this screen is open.
type Values = (oxiflipper_ui::options::Number<0, 63>, oxiflipper_ui::options::Number<30, 65, 5>, Bias);

#[derive(Stays)]
pub(crate) struct Display {
    stage: Stage,
    pattern: Pattern,
    size: i32,
    is_swapped: bool,
    now: Values,
    /// What was there when the person could read it, for when they cannot any more.
    before: Values,
    pictures: u32,
}

impl Display {
    const LARGEST: i32 = 25;
    /// With an unreadable display nobody finds the way back, so it goes back by itself, in milliseconds.
    const UNREAD: u32 = 15_000;
    const ROWS: usize = 4;

    pub fn new(options: &Options) -> Self {
        let now = (options.contrast, options.ratio, options.bias);
        let (stage, pattern) = (Stage::Keys, Pattern::Full);
        Self { stage, pattern, size: 1, is_swapped: false, now, before: now, pictures: 0 }
    }

    /// As a program wants it. There is none for a number that the display does not have.
    pub fn asked(asked: &DisplayTest, options: &Options) -> Result<Self, Wrong> {
        let mut display = Self::new(options);
        display.pattern = match asked.pattern {
            DisplayTestPattern::Full => Pattern::Full,
            DisplayTestPattern::Across => Pattern::Across,
            DisplayTestPattern::Down => Pattern::Down,
            DisplayTestPattern::Board => Pattern::Board,
            DisplayTestPattern::Block | DisplayTestPattern::Speed => Pattern::Block,
        };
        (display.stage, display.is_swapped) = (Stage::Test, asked.is_swapped);
        let size = i32::try_from(asked.size.max(1)).ok().filter(|size| *size <= Self::LARGEST);
        display.size = size.ok_or(Wrong::value("size"))?;
        if asked.contrast > 0 {
            let contrast = i32::try_from(asked.contrast).ok().filter(|contrast| *contrast <= 63);
            display.now.0 = oxiflipper_ui::options::Number::near(contrast.ok_or(Wrong::value("contrast"))?);
        }
        if asked.ratio > 0 {
            let is_there = |ratio: &i32| (30..=65).contains(ratio) && ratio % 5 == 0;
            let ratio = i32::try_from(asked.ratio).ok().filter(is_there).ok_or(Wrong::value("ratio"))?;
            display.now.1 = oxiflipper_ui::options::Number::near(ratio);
        }
        match asked.bias {
            DisplayTestBias::AsItIs => {}
            DisplayTestBias::Ninth => display.now.2 = Bias::Ninth,
            DisplayTestBias::Seventh => display.now.2 = Bias::Seventh,
        }
        Ok(display)
    }

    fn keep(&self, options: &mut Options) {
        if options.keep {
            (options.contrast, options.ratio, options.bias) = self.now;
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let (width, height, size) = (canvas.width(), canvas.height(), self.size);
        if self.pattern == Pattern::Full {
            canvas.fill(canvas.area(), Ink::Dark);
        } else if self.pattern == Pattern::Block {
            let step = (canvas.moment().age / FRAME) as i32;
            canvas.moves(FRAME);
            let bounce = |room: i32| {
                let room = room.max(1);
                (step % (2 * room) - room).abs()
            };
            let side = 4 + size;
            canvas.fill(Area::new(bounce(width - side), bounce(height - side), side, side), Ink::Dark);
        } else {
            for y in 0..height {
                for x in 0..width {
                    let is_dark = match self.pattern {
                        Pattern::Across => y / size % 2 == 0,
                        Pattern::Down => x / size % 2 == 0,
                        _ => (x / size + y / size) % 2 == 0,
                    };
                    if is_dark {
                        canvas.dot(x, y, Ink::Dark);
                    }
                }
            }
        }
        if self.is_swapped {
            canvas.fill(canvas.area(), Ink::Flip);
        }
    }

    fn show_options(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let change = Action::press(sight.say(common::CHANGE));
        let (contrast, ratio, bias) = self.now;
        let contrast = Text::<4>::from_format(format_args!("{}", contrast.get()));
        let ratio = Text::<8>::from_format(format_args!("{}.{}", ratio.get() / 10, ratio.get() % 10));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (words, detail) = match at {
                0 => (CONTRAST, Detail::Choice(contrast.as_str().into())),
                1 => (Both("Ratio", "Razão"), Detail::Choice(ratio.as_str().into())),
                2 => (Both("Bias", "Polarização"), Detail::Choice(sight.say(bias.words()).into())),
                _ => (Both("Keep them", "Manter"), Detail::Switch(sight.options.keep)),
            };
            show(Row::new(sight.say(words), change).detail(detail));
        };
        let list = List { count: Self::ROWS, selected, row: &row, empty: None };
        to.view("display.options", &View::new(sight.say(CONTRAST), Content::List(list)));
    }

    fn touch_options(&mut self, selected: usize, touch: Touch, is_ok: bool, options: &mut Options) {
        match (selected, turned(touch, is_ok)) {
            (0, Some(by)) => self.now.0 = self.now.0.step(by as i32),
            (1, Some(by)) => self.now.1 = self.now.1.step(by as i32),
            (2, Some(by)) => turn(&mut self.now.2, by),
            (_, Some(_)) => {
                options.keep = !options.keep;
                if options.keep {
                    // They read the row, so this can be read.
                    self.before = self.now;
                } else {
                    *options = Options::default();
                }
            }
            _ => self.stage = Stage::Options { selected: step(selected, Self::ROWS, touch) },
        }
        self.keep(options);
    }
}

const CONTRAST: Both = Both("Contrast", "Contraste");

impl Page for Display {
    fn nature(&self) -> Nature {
        let end = (self.now != self.before).then_some(End::Mark(Self::UNREAD));
        Nature { end, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.stage {
            Stage::Keys => {
                let heading = sight.say(Both("Use arrows and OK", "Use as setas e OK"));
                let body = sight.say(Both("Hold OK for contrast", "Segure OK para o contraste"));
                let content = Content::Message(icon(Icon::Eye, heading, body));
                let action = Some(Action::press(sight.say(Both("Start", "Começar"))));
                to.view("display", &View { action, ..View::new(sight.say(DISPLAY), content) });
            }
            Stage::Test => {
                let draw = |canvas: &mut Canvas<'_>| self.draw(canvas);
                to.view("display.test", &View::new("", Content::Drawing(&draw)));
            }
            Stage::Options { selected } => self.show_options(selected, to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, near: &mut Around<'_, '_, Options>) -> Then {
        match (self.stage, touch) {
            (Stage::Keys, _) if is_ok => {
                self.stage = Stage::Test;
                return Then::Here(Change::Opened);
            }
            (Stage::Options { .. }, Touch::Press(Key::Back)) => {
                self.stage = Stage::Test;
                return Then::Here(Change::Returned);
            }
            (Stage::Options { selected }, _) => self.touch_options(selected, touch, is_ok, near.options),
            // On a drawing nothing says what OK does, so it comes as any other key.
            (Stage::Test, Touch::Hold(Key::Ok)) => {
                self.stage = Stage::Options { selected: 0 };
                return Then::Here(Change::Opened);
            }
            (Stage::Test, Touch::Press(Key::Ok)) => self.is_swapped = !self.is_swapped,
            (Stage::Test, Touch::Press(key) | Touch::Repeat(key)) => {
                let mut to = |by| {
                    let at = Pattern::ALL.iter().position(|one| *one == self.pattern).unwrap_or(0);
                    self.pattern = Pattern::ALL[around(at, Pattern::ALL.len(), by)];
                };
                match key {
                    Key::Left => to(-1),
                    Key::Right => to(1),
                    Key::Up => self.size = (self.size + 1).min(Self::LARGEST),
                    Key::Down => self.size = (self.size - 1).max(1),
                    Key::Ok | Key::Back => {}
                }
            }
            _ => return STAY,
        }
        MOVED
    }

    fn takes_back(&self) -> bool {
        matches!(self.stage, Stage::Options { .. })
    }

    fn end(&mut self, around: &mut Around<'_, '_, Options>) -> Then {
        self.now = self.before;
        self.keep(around.options);
        MOVED
    }

    fn what(&self) -> Option<What> {
        let (contrast, ratio, bias) = self.now;
        let (contrast, ratio) = (contrast.get() as u8, ((ratio.get() - 30) / 5) as u8);
        let panel = Panel { contrast, ratio, is_bias_seventh: bias == Bias::Seventh };
        (self.stage != Stage::Keys).then_some(What::Panel(panel))
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        if let Found::Pictures(pictures) = found {
            self.pictures = pictures;
        }
        Change::Stay
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::DisplayTest(DisplayTestResult { pictures: self.pictures })
    }
}

/// As many pictures as it can.
#[derive(Stays)]
pub(crate) struct Speed {
    pictures: u32,
}

impl Speed {
    pub fn new() -> Self {
        Self { pictures: 0 }
    }

    fn draw(&self, words: &str, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        let age = canvas.moment().age as i32 & 0xF_FFFF;
        canvas.moves(1);
        for (at, side) in [22, 27, 17, 31, 13].into_iter().enumerate() {
            // Each with a rhythm of its own.
            let at = at as i32;
            let bounce = |room: i32, rhythm: i32| {
                let room = room.max(1);
                ((age / rhythm + at * 29) % (2 * room) - room).abs()
            };
            let block = Area::new(bounce(width - side, 11 + 3 * at), bounce(height - side, 17 - 2 * at), side, side);
            canvas.fill(block, Ink::Flip);
        }
        let room = canvas.area().inset(3, 0);
        let lines = if canvas.is_portrait() { 3 } else { 1 };
        let middle = room.center(room.width, 10 * lines);
        canvas.fill(middle.inset(0, -2), Ink::Clear);
        canvas.write_lines(words, middle, Align::Center, Weight::Regular);
    }
}

impl Page for Speed {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let words = sight.say(Both("{} pictures a second", "{} quadros por segundo"));
        let words: Text<48> = fill(words, &[&self.pictures]);
        let draw = |canvas: &mut Canvas<'_>| self.draw(words.as_str(), canvas);
        to.view("speed", &View::new("", Content::Drawing(&draw)));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_, '_, Options>) -> Then {
        STAY
    }

    fn what(&self) -> Option<What> {
        Some(What::Pictures)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        if let Found::Pictures(pictures) = found {
            self.pictures = pictures;
        }
        Change::Stay
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::DisplayTest(DisplayTestResult { pictures: self.pictures })
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let at = |stage| Display { stage, ..Display::new(&Options::default()) };
    give("", Place::Display, Screen::Display(at(Stage::Keys)));
    let made = [
        ("", Pattern::Full, 1),
        ("lines-across", Pattern::Across, 2),
        ("lines-down", Pattern::Down, 5),
        ("checkerboard", Pattern::Board, 8),
        ("block", Pattern::Block, 14),
    ];
    for (words, pattern, size) in made {
        give(words, Place::Display, Screen::Display(Display { pattern, size, ..at(Stage::Test) }));
    }
    give("", Place::Display, Screen::Display(at(Stage::Options { selected: 0 })));
    give("", Place::Speed, Screen::Speed(Speed { pictures: 61 }));
}
