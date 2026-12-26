// SPDX-License-Identifier: GPL-3.0-only

//! The way to a new version, as one scene. The screens of the firmware draw it while they check a package, and the updater
//! goes on with it after the restart, with every line in the same place, so that nobody sees that it is another program.

use oxiflipper_design::{Align, Area, Canvas, Icon, Journey, LINE, NUMERAL_HEIGHT, ROW, Text, Weight, numerals_width};
use oxiflipper_ui::{Both, Language};

use crate::{Rest, words};

/// Draws all but the foot, which says whether the person may leave.
pub fn draw_scene(canvas: &mut Canvas<'_>, heading: &str, left: &str, bar: u8) {
    let area = canvas.area().inset(2, 0);
    let sea = Journey { heading: "", body: "", percent: bar };
    if canvas.is_portrait() {
        const TOP: i32 = 8;
        // There is room for how much of it is done, as a number, over the sea.
        let mut digits = Text::<8>::default();
        push(&mut digits, bar.min(100).into());
        let wide = numerals_width(digits.as_str()) + 2 + Weight::Bold.width("%");
        let x = (canvas.width() - wide) / 2;
        canvas.write_numerals(digits.as_str(), x, TOP);
        canvas.write("%", x + wide, TOP + NUMERAL_HEIGHT - 7, Align::Right, Weight::Bold);
        let (sky, words) = (TOP + NUMERAL_HEIGHT + 2, area.bottom() - 2 * LINE - 3);
        sea.draw(&mut canvas.part(Area { y: sky, height: words - sky - 2, ..canvas.area() }));
        let line = Area { y: words, height: LINE, ..area };
        canvas.write_lines(heading, line, Align::Center, Weight::Bold);
        canvas.write_lines(left, Area { y: words + LINE, ..line }, Align::Center, Weight::Regular);
    } else {
        let words = area.bottom() - LINE;
        sea.draw(&mut canvas.part(Area { height: words, ..canvas.area() }));
        let line = Area { y: words, height: LINE, ..area };
        let wide = Weight::Regular.width(left);
        canvas.write_lines(heading, Area { width: line.width - wide - 4, ..line }, Align::Left, Weight::Bold);
        canvas.write_lines(left, line, Align::Right, Weight::Regular);
    }
}

/// The same from the moment on in which the device has to stay on. It says so where Back was.
pub fn draw_on(canvas: &mut Canvas<'_>, heading: &str, left: &str, bar: u8, language: Language) {
    let mut area = canvas.area();
    let foot = area.take_bottom(1 + ROW);
    draw_scene(&mut canvas.part(area), heading, left, bar);
    canvas.rule(foot.y);
    let words = words::KEEP_ON.of(language);
    let wide = Icon::SIZE + 3 + Weight::Regular.width(words);
    let x = if canvas.is_portrait() { (foot.width - wide) / 2 } else { 2 };
    canvas.draw(Icon::Power.drawing(), x, foot.y + 2);
    canvas.write(words, x + wide, foot.y + 3, Align::Right, Weight::Regular);
}

/// "40 s left". It goes in steps that a person can follow, and never says less than it knows.
pub fn time_left(rest: Rest, language: Language) -> Text<32> {
    let Some(left) = rest.left else { return Text::of(words::SOME_MINUTES.of(language)) };
    match Time::of(left) {
        Time::Moment => Text::of(words::ALMOST.of(language)),
        Time::Minutes(1) => Text::of(words::ONE_MINUTE_LEFT.of(language)),
        Time::Seconds(count) => between(words::LEFT, count, words::SECONDS_LEFT, language),
        Time::Minutes(count) => between(words::LEFT, count, words::MINUTES_LEFT, language),
    }
}

/// How long all of it takes, for who has not begun yet: "It takes about 40 s".
pub fn time_needed(seconds: u16, language: Language) -> Text<32> {
    match Time::of(seconds) {
        Time::Moment => between(words::TAKES, 10, words::SECONDS, language),
        Time::Seconds(count) => between(words::TAKES, count, words::SECONDS, language),
        Time::Minutes(count) => between(words::TAKES, count, words::MINUTES, language),
    }
}

/// A time as a person says it.
enum Time {
    Moment,
    Seconds(u16),
    Minutes(u16),
}

impl Time {
    const fn of(seconds: u16) -> Self {
        match seconds {
            0..=4 => Self::Moment,
            5..=50 => Self::Seconds(seconds.div_ceil(10) * 10),
            _ => Self::Minutes(seconds.div_ceil(60)),
        }
    }
}

/// The updater has no room for what formats a text, so the digits go one by one.
fn between(before: Both, number: u16, after: Both, language: Language) -> Text<32> {
    let mut text = Text::of(before.of(language));
    push(&mut text, number);
    let _ = after.of(language).chars().all(|letter| text.push(letter));
    text
}

fn push<const BYTES: usize>(text: &mut Text<BYTES>, number: u16) {
    if number > 9 {
        push(text, number / 10);
    }
    text.push(char::from(b'0' + (number % 10) as u8));
}
