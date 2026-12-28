// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the home screen: the animations of the card, what it has to say, and how it goes up a level.

use oxiflipper_animations::{Act, Picture, Piece, Play, balloon, balloon_size};
use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Drawing, Ink, LINE, Line, Name, Text, View, Weight, brand::MARK, drawing,
};
use oxiflipper_files::Place;
use oxiflipper_packs::{Bubble, Conditions, Pace, Size, Stay, Stood, Tail};
use oxiflipper_ui::{
    Around, Backdrop, Condition, NoOptions, SdCard, Shown, Sight, Stays, say_level, settings::NextOne,
};

use crate::{CARD_PAGE, CELEBRATES, words::*};

/// The mark and not its name, because the name is another one when the device is held another way.
const TO_RIGHT: Drawing = drawing!("#..." "##.." "###." "####" "###." "##.." "#...");

/// How long it says that a card works, in milliseconds.
pub const SAYS_FOR: u32 = 3_000;

/// What it says in the place of an animation.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Saying {
    /// Right goes up.
    NewLevel,
    NoCard,
    NotRead,
    /// Those that came with this version are not on the card. OK puts them back.
    NoFiles,
    /// One went in, and there was none before. It goes by itself.
    CardWorks,
}

impl Saying {
    /// The lines are ours, because the display held upright is only twelve letters wide.
    const fn words(self) -> Word {
        match self {
            Self::NewLevel => NEW_LEVEL_HERE,
            Self::NoCard => NO_CARD_HERE,
            Self::NotRead => NOT_READ_HERE,
            Self::NoFiles => NO_FILES_HERE,
            Self::CardWorks => CARD_WORKS_HERE,
        }
    }

    /// The page that puts it right, which Right opens in the place of what the person has on it.
    pub const fn page(self) -> Option<&'static str> {
        match self {
            Self::NoCard | Self::NotRead => Some(CARD_PAGE),
            Self::NewLevel | Self::NoFiles | Self::CardWorks => None,
        }
    }
}

/// What the home screen keeps of it.
#[derive(Stays)]
pub struct Stage {
    act: Act,
    play: Play,
    saying: Option<Saying>,
    has_card: bool,
    /// The last card did not work, or there was none, so the next one that works is news.
    was_out: bool,
    /// The person saw that this card lacks our files. OK is also the way to the menu, so it only says so until a key.
    knows_of_files: bool,
    /// Nobody plays, until a key or something else asks for it again.
    is_over: bool,
}

impl Stage {
    pub fn new() -> Self {
        let conditions = Conditions {
            butthurt: 0,
            level: 1,
            shows_all: false,
            is_battery_tired: false,
            // Without one nothing plays.
            has_card: true,
        };
        let pace = Pace { speed: 100, stay: Stay::AsItSays };
        let play = Play { theme: Text::default(), pace, conditions, pressed: 0, others: 0, goes_on: None };
        Self {
            act: Act::new(),
            play,
            saying: None,
            has_card: false,
            was_out: false,
            knows_of_files: false,
            is_over: false,
        }
    }

    /// Goes by the settings, the dolphin and the card of now.
    pub fn follow(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        let dolphin = around.home().dolphin;
        let look = &around.settings().look;
        if self.play.theme.as_str() != look.theme.as_str() {
            self.play.theme = look.theme.clone();
        }
        let stay = match look.next {
            NextOne::Never => Stay::Forever,
            next => next.seconds().map_or(Stay::AsItSays, Stay::Seconds),
        };
        self.play.pace = Pace { speed: look.speed.get().unsigned_abs() as u16, stay };
        let conditions = &mut self.play.conditions;
        (conditions.butthurt, conditions.level) = (dolphin.anger(), dolphin.level());
        conditions.shows_all = look.show_all;
        conditions.is_battery_tired = around.condition().is_some_and(|condition| condition.is_battery_tired);

        let card = around.card();
        self.has_card = matches!(card, Some(SdCard::Ready { .. }));
        self.saying = match card {
            _ if dolphin.is_ready() => Some(Saying::NewLevel),
            Some(SdCard::Missing) => Some(Saying::NoCard),
            Some(SdCard::Bad(_)) => Some(Saying::NotRead),
            _ => self.saying.filter(|saying| *saying == Saying::CardWorks),
        };
    }

    /// A card went in or out.
    pub fn hear_of_card(&mut self, card: SdCard, around: &mut Around<'_, '_, NoOptions>) {
        (self.is_over, self.knows_of_files) = (false, false);
        match card {
            SdCard::Missing | SdCard::Bad(_) => {
                self.was_out = true;
                // The next card may have other files under the same names.
                self.act.clear();
            }
            SdCard::Ready { .. } if self.was_out => {
                (self.was_out, self.saying) = (false, Some(Saying::CardWorks));
            }
            SdCard::Ready { .. } | SdCard::Reading => {}
        }
        self.follow(around);
    }

    /// Whether what it says goes by itself.
    pub fn is_news(&self) -> bool {
        self.saying == Some(Saying::CardWorks)
    }

    /// The page that Right opens now, because of what it says.
    pub fn leads(&self) -> Option<&'static str> {
        self.saying.and_then(Saying::page)
    }

    pub fn end_news(&mut self) {
        self.saying = None;
    }

    /// Whether it says that our files are not on the card.
    pub fn lacks_files(&self, condition: Option<&Condition>) -> bool {
        let has_them = condition.and_then(|condition| condition.has_our_files);
        has_them == Some(false) && self.has_card && !self.knows_of_files && self.saying.is_none()
    }

    /// Any key plays the active part, also one that opens something.
    pub fn press(&mut self) {
        self.is_over = false;
        self.play.pressed = self.play.pressed.wrapping_add(1);
        self.knows_of_files = true;
    }

    pub fn wants_another(&mut self) {
        self.is_over = false;
        self.play.others = self.play.others.wrapping_add(1);
    }

    pub fn hear(&mut self, piece: Piece, next: &mut Picture) {
        self.act.hear(piece, next);
    }

    pub fn is_over(&mut self) {
        self.is_over = true;
    }

    pub fn try_again(&mut self) {
        self.is_over = false;
    }

    /// It goes on where it stood when the screen is there again.
    pub fn work(&self) -> Option<Play> {
        self.plays().filter(|_| matches!(self.saying, None | Some(Saying::CardWorks)))
    }

    /// Behind the lock it says nothing of its own, so it plays there whatever it has to say here.
    pub fn plays(&self) -> Option<Play> {
        (self.has_card && !self.is_over).then(|| Play { goes_on: self.act.paused(), ..self.play.clone() })
    }

    pub fn has_picture(&self) -> bool {
        self.act.has_picture()
    }

    /// The picture, and nothing to do. What the arrows open is for the person to know, who chose it.
    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let marks = sight.marks();
        let status = sight.status(&marks);
        let saying = self.saying.or(self.lacks_files(sight.condition()).then_some(Saying::NoFiles));
        let has_key =
            saying == Some(Saying::NewLevel) || saying.and_then(Saying::page).is_some_and(|page| sight.has(page));
        let press = has_key.then(|| sight.say(PRESS));
        let saying = saying.map(|saying| sight.say(saying.words()));
        let draw = |canvas: &mut Canvas<'_>| {
            canvas.hold_arrows();
            match saying {
                Some(saying) => speak(canvas, saying, press),
                None if self.act.has_picture() => self.act.draw(canvas),
                None => {
                    let place = canvas.area().center(MARK.width(), MARK.height());
                    canvas.draw(&MARK, place.x, place.y);
                }
            }
            if let Some(status) = &status {
                status.draw_over(canvas);
            }
        };
        let view = View { status, ..View::new(sight.say(DOLPHIN), Content::Drawing(&draw)) };
        match (saying, self.act.says()) {
            (Some(saying), _) => to.speaking("dolphin", &view, saying.into(), false),
            // The animation came from somebody else, and so did its words.
            (None, Some(words)) => to.speaking("dolphin", &view, Name(words).into(), true),
            (None, None) => to.view("dolphin", &view),
        }
    }

    /// Each thing that it says, and an animation that does, for the pictures.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        give("", Self::new());
        for (words, saying) in [
            ("a-new-level", Saying::NewLevel),
            ("no-card", Saying::NoCard),
            ("card-not-read", Saying::NotRead),
            ("no-files", Saying::NoFiles),
            ("a-card-that-works", Saying::CardWorks),
        ] {
            give(words, Self { saying: Some(saying), ..Self::new() });
        }
        let (mut stage, mut next) = (Self::new(), Picture::new());
        Self::made_up(&mut |piece| stage.hear(piece, &mut next));
        give("an-animation", stage);
    }

    /// Our dolphin as if it were the picture of an animation, with something to say.
    fn made_up(give: &mut dyn FnMut(Piece)) {
        const WIDTH: i32 = 128;
        let Ok(size) = Size::new(128, 64) else { return };
        give(Piece::Size(size));
        for at in 0..4 {
            let mut dots = [0; Piece::DOTS];
            for (place, dot) in (0..).map(|dot| i32::from(at) * 2048 + dot).zip(0..2048) {
                let (x, y) = (place % WIDTH, place / WIDTH);
                if MARK.is_dark((x - 8) / 2, y / 2) {
                    dots[dot / 8] |= 1 << (dot % 8);
                }
            }
            give(Piece::Dots { at, dots });
        }
        let Some(text) = oxiflipper_packs::Text::new("Hello!\nAny key\nwakes me") else { return };
        let tail = Some(Tail::LeftCenter);
        give(Piece::Bubble(Some(Bubble { slot: 0, x: 76, y: 16, text, tail, first: 0, last: 0, next: Place::START })));
        give(Piece::Shows { is_other: true, speaks: true, stood: Stood::default() });
    }
}

impl Backdrop for Stage {
    fn draw(&self, canvas: &mut Canvas<'_>) {
        self.act.draw(canvas);
    }
}

/// Our dolphin with a bubble: beside it, and over it when the display is upright. Its last line says that Right does
/// something about it, with the mark of that key.
fn speak(canvas: &mut Canvas<'_>, words: &str, press: Option<&str>) {
    const AIR: i32 = 6;
    let words = match press {
        // The spaces are the place of the mark.
        Some(press) => Line::from_format(format_args!("{words}\n{press}    ")),
        None => Line::of(words),
    };
    let words = words.as_str();
    let (width, height) = balloon_size(words);
    let (mark, across) = (MARK.width(), canvas.width());
    let draw_key = |canvas: &mut Canvas<'_>, x: i32, y: i32| {
        if let Some(press) = press {
            canvas.draw(&TO_RIGHT, x + 4 + Weight::Regular.width(press) + 4, y + height - LINE);
        }
    };
    if canvas.is_portrait() {
        let top = (canvas.height() - height - AIR - MARK.height()) / 2;
        balloon(canvas, (across - width) / 2, top, words, Some(Tail::CenterBottom));
        draw_key(canvas, (across - width) / 2, top);
        canvas.draw(&MARK, (across - mark) / 2, top + height + AIR);
    } else {
        let left = (across - mark - AIR - width) / 2;
        // The line at the top is over it.
        let place = Area { y: LINE, height: canvas.height() - LINE, ..canvas.area() };
        canvas.draw(&MARK, left, place.center(mark, MARK.height()).y);
        let top = place.center(width, height).y;
        balloon(canvas, left + mark + AIR, top, words, Some(Tail::LeftCenter));
        draw_key(canvas, left + mark + AIR, top);
    }
}

/// How long the leap takes, in milliseconds, and how long after it the sparks begin again.
const LEAP: i32 = 600;
const SPARKS: i32 = 800;

/// The dolphin leaps out of the lower edge, and the level is the one that it has by now.
pub fn show_level(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let level = say_level(sight.language(), sight.home().dolphin.level());
    let draw = |canvas: &mut Canvas<'_>| {
        let age = canvas.moment().age.min(CELEBRATES) as i32;
        let (across, down) = (canvas.width(), canvas.height());
        let words = Area::new(0, down - 2 * LINE - 2, across, 2 * LINE);
        let place = Area::new(0, 0, across, words.y).center(MARK.width(), MARK.height());
        // It slows down on its way up.
        let left = (LEAP - age).max(0);
        let y = place.y + (down - place.y) * left / LEAP * left / LEAP;
        canvas.draw(&MARK, place.x, y);
        if left == 0 {
            let far = 18 + (age - LEAP) % SPARKS * 14 / SPARKS;
            let (x, y) = (across / 2, place.y + place.height / 2);
            // Straight on, and as far when it goes aslant.
            for (dx, dy) in [(10, 0), (7, 7), (0, 10), (-7, 7), (-10, 0), (-7, -7), (0, -10), (7, -7)] {
                let (x, y) = (x + dx * far / 10, y + dy * far / 10);
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    canvas.dot(x + dx, y + dy, Ink::Dark);
                }
            }
        }
        canvas.fill(Area { y: words.y - 1, height: down - words.y + 1, ..words }, Ink::Clear);
        let Area { y, .. } = words;
        canvas.write_lines(level.as_str(), Area { height: LINE, ..words }, Align::Center, Weight::Bold);
        let below = Area { y: y + LINE, height: LINE, ..words };
        canvas.write_lines(sight.say(IT_GREW), below, Align::Center, Weight::Regular);
    };
    let view = View::new(level.as_str(), Content::Drawing(&draw));
    to.view("level", &View { action: None::<Action<'_>>, ..view });
}
