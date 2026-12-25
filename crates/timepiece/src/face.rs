// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Drawing, LINE, Line, Message, NUMERAL_HEIGHT, Picture, Progress, ROW, View,
    Weight, drawing, numerals_width, wrap,
};

/// A time in large digits, with what the design system has around it: the title, how far it is, and what the keys do.
/// It has a layout for each way to hold the device.
#[derive(Clone, Copy, Default)]
pub struct Face<'a> {
    /// The same for as long as the keys do the same: when it changes, a key that is down does nothing any more.
    pub title: &'a str,
    /// "25:00", "00:01:00", or any other number.
    pub digits: &'a str,
    /// Which two digits Up and Down change, from the left. They have arrows over and under them.
    pub chosen: Option<usize>,
    pub picture: Option<&'a Drawing<'a>>,
    /// Two short things to read under the digits, side by side where there is room for both. The second may be empty.
    pub pairs: &'a [[&'a str; 2]],
    /// What there is to read under them, the most important first. What has no room is left out, from the end.
    pub under: &'a [&'a str],
    /// How far it is, in hundredths.
    pub percent: Option<u8>,
    /// Only what is written beside OK. A face is a drawing, so the app looks at the key itself, as a game does.
    pub action: Option<Action<'a>>,
    pub back: Option<&'a str>,
    pub more: Option<&'a str>,
    pub right: Option<Action<'a>>,
}

const UP: Drawing = drawing!("..#.." ".###." "#####");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
/// An arrow and the air beside it.
const MARK: i32 = 5;
/// How wide two large digits are.
const PAIR: i32 = 16;
/// Between the digits and what is over or under them.
const AIR: i32 = 3;

/// The digits are in the place of what a message has in its middle.
const NOTHING: Drawing = Drawing::packed(0, 0, &[]).expect("as many bits as dots");

/// What the keys do, for whoever draws all that is over it.
#[derive(Clone, Copy, Default)]
pub struct Keys<'a> {
    pub action: Option<Action<'a>>,
    pub back: Option<&'a str>,
    pub more: Option<&'a str>,
    pub right: Option<Action<'a>>,
}

impl Keys<'_> {
    /// Draws them, with a title that may be empty, and gives the place that is left.
    pub fn draw(&self, title: &str, percent: Option<u8>, canvas: &mut Canvas<'_>) -> Area {
        let Self { action, back, more, right } = *self;
        // The bar of a time that runs would have a glint, and that stands still in a package, where a drawing crosses as the
        // dots of one moment. The digits already say that it goes on.
        let progress = percent.map(Progress::Paused);
        let message = Message { picture: Picture::Large(&NOTHING), heading: "", body: "", progress };
        View { action, back, more, right, ..View::new(title, Content::Message(message)) }.draw(canvas);

        let mut area = canvas.area();
        if !title.is_empty() {
            area.take_top(wrap(title, area.width - 4, Weight::Bold).count() as i32 * LINE + 2);
        }
        let lines = [action.is_some(), back.is_some(), more.is_some(), right.is_some()];
        let lines = lines.into_iter().map(i32::from).sum::<i32>();
        if lines > 0 {
            area.take_bottom(1 + ROW * if canvas.is_portrait() { lines } else { 1 });
        }
        if percent.is_some() {
            area.take_bottom(ROW - 1);
        }
        area
    }
}

impl Face<'_> {
    pub fn show(&self, show: &mut dyn FnMut(&View<'_>)) {
        // Whoever does not see the picture reads the title.
        let says = Line::from_format(format_args!("{} {}", self.title, self.digits));
        show(&View::new(says.as_str(), Content::Drawing(&|canvas| self.draw(canvas))));
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let portrait = canvas.is_portrait();
        let Self { title, percent, action, back, more, right, .. } = *self;
        let keys = Keys { action, back, more, right };
        let mut area = keys.draw(title, percent, canvas);
        if let Some(picture) = self.picture {
            let place = if portrait {
                area.take_top(4);
                area.take_top(picture.height() + AIR)
            } else {
                area.take_left(picture.width() + 6)
            };
            let place = place.center(picture.width(), picture.height());
            canvas.draw(picture, place.x, place.y);
        }
        self.write(&mut canvas.part(area));
    }

    /// What is under the digits, a paragraph each.
    fn read(&self, width: i32, each: &mut dyn FnMut(&str)) {
        for [one, other] in self.pairs {
            let both = Line::from_format(format_args!("{one}   {other}"));
            match () {
                () if other.is_empty() => each(one),
                () if Weight::Regular.width(both.as_str()) <= width => each(both.as_str()),
                () => [one, other].into_iter().for_each(|words| each(words)),
            }
        }
        self.under.iter().for_each(|words| each(words));
    }

    /// The digits and what is under them, in the middle of their place.
    fn write(&self, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        let marks = if self.chosen.is_some() { MARK } else { 0 };
        let digits = NUMERAL_HEIGHT + 2 * marks;

        let room = height - digits - AIR;
        let (mut words, mut count, mut is_full) = (0, 0, false);
        self.read(width - 2, &mut |text| {
            let lines = wrap(text, width - 2, Weight::Regular).count() as i32 * LINE;
            is_full |= words + lines > room;
            if !is_full {
                (words, count) = (words + lines, count + 1);
            }
        });
        let air = if count == 0 { 0 } else { AIR };
        // Upright there is much room under it, and a time in the middle of it would be far from its title.
        let top = ((height - digits - air - words + 1) / 2).min(20);

        let x = (width - numerals_width(self.digits)) / 2;
        canvas.write_numerals(self.digits, x, top + marks);
        if let Some(end) = self.chosen.and_then(|pair| self.digits.get(..3 * pair + 2)) {
            let x = x + numerals_width(end) - PAIR + (PAIR - UP.width()) / 2;
            canvas.draw(&UP, x, top);
            canvas.draw(&DOWN, x, top + marks + NUMERAL_HEIGHT + MARK - DOWN.height());
        }
        let mut area = Area::new(1, top + digits + air, width - 2, height);
        let mut at = 0;
        self.read(width - 2, &mut |text| {
            if at == 0 && count > 0 && self.chosen.is_some() {
                // Left and Right go to another two digits, and this is the name of these.
                let half = Weight::Regular.width(text) / 2 + 5;
                canvas.draw(&LEFT, width / 2 - half - LEFT.width(), area.y + 1);
                canvas.draw(&RIGHT, width / 2 + half, area.y + 1);
            }
            if at < count {
                let taken = canvas.write_lines(text, area, Align::Center, Weight::Regular);
                area.take_top(taken * LINE);
            }
            at += 1;
        });
    }
}
