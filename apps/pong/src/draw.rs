// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Ink, Line, NUMERAL_HEIGHT, numerals_width};

use crate::game::{BALL, Game, HIGH, PADDLE, PERSON, RIVAL, WIDE};

/// The person is on the right in landscape, and at the bottom in portrait.
pub fn draw(game: &Game, canvas: &mut Canvas<'_>) {
    let is_tall = canvas.is_portrait();
    let place = |x, y, wide, high| if is_tall { Area::new(y, x, high, wide) } else { Area::new(x, y, wide, high) };
    canvas.outline(canvas.area());
    for y in (3..HIGH - 3).step_by(6) {
        canvas.fill(place(WIDE / 2, y, 1, 3), Ink::Dark);
    }
    let (person, rival) = game.points;
    for (points, is_person) in [(person, true), (rival, false)] {
        let text = Line::from_format(format_args!("{points}"));
        let wide = numerals_width(text.as_str());
        let (x, y) = match (is_tall, is_person) {
            (true, true) => (6, WIDE / 2 + 6),
            (true, false) => (6, WIDE / 2 - 5 - NUMERAL_HEIGHT),
            (false, true) => (WIDE / 2 + 7, 6),
            (false, false) => (WIDE / 2 - 6 - wide, 6),
        };
        canvas.write_numerals(text.as_str(), x, y);
    }
    let (thick, long) = PADDLE;
    canvas.fill(place(PERSON, game.person, thick, long), Ink::Dark);
    canvas.fill(place(RIVAL, game.rival, thick, long), Ink::Dark);
    // With a clear edge, so that it is a ball also over the points.
    canvas.fill(place(game.ball.x, game.ball.y, BALL, BALL).inset(-1, -1), Ink::Clear);
    canvas.fill(place(game.ball.x, game.ball.y, BALL, BALL), Ink::Dark);
}
