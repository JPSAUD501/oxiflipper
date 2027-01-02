// SPDX-License-Identifier: GPL-3.0-only

//! What an app draws by itself with the pieces of the canvas: one picture for each kind of shape and of text, and three
//! that move.

use oxiflipper_design::{
    Action, Align, Animation, Area, Canvas, Content, Drawing, Font, Icon, Ink, Key, LINE, List, Message, Picture, Row,
    Span, Toward, View, Weight, animation, drawing,
};

/// A drawing of the whole display, held in landscape.
pub type Sketch = fn(&mut Canvas<'_>);

pub const SHAPES: [Sketch; 8] =
    [lines_and_circles, triangles, round_corners, bubbles, dimmed, turned, inks, kinds_of_words];
/// Each at some moment. The time is in the canvas.
pub const MOVING: [Sketch; 3] = [in_a_message, in_a_row, on_a_canvas];

const CARD: Animation = animation!(
    240
    {
        "........#############........"
        ".......#.............#......."
        ".......#.............#......."
        ".......#.####........#......."
        ".......#.####........#......."
        ".......#.............#......."
        ".......#.............#......."
        "........#############........"
        "............................."
        "............................."
        "............................."
        "............................."
        "............................."
        ".###########################."
        "#...........................#"
        "#...........................#"
        "#..#######..................#"
        "#..#######..................#"
        "#...........................#"
        "#...........................#"
        ".###########################."
    }
    {
        "............................."
        "............................."
        "........#############........"
        ".......#.............#......."
        ".......#.............#......."
        ".......#.####........#......."
        ".......#.####........#......."
        ".......#.............#......."
        ".......#.............#......."
        "........#############........"
        "............................."
        "............................."
        "............................."
        ".###########################."
        "#...........................#"
        "#...........................#"
        "#..#######..................#"
        "#..#######..................#"
        "#...........................#"
        "#...........................#"
        ".###########################."
    }
    {
        "............................."
        "............................."
        "............................."
        "............................."
        "........#############........"
        ".......#.............#......."
        ".......#.............#......."
        ".......#.####........#......."
        ".......#.####........#......."
        ".......#.............#......."
        ".......#.............#......."
        "........#############........"
        "............................."
        ".###########################."
        "#...........................#"
        "#...........................#"
        "#..#######..................#"
        "#..#######..................#"
        "#...........................#"
        "#...........................#"
        ".###########################."
    }
    {
        "............................."
        "............................."
        "............................."
        "............................."
        "........#############........"
        "....#..#.............#..#...."
        "...#...#.............#...#..."
        "...#...#.####........#...#..."
        "...#...#.####........#...#..."
        "....#..#.............#..#...."
        ".......#.............#......."
        "........#############........"
        "............................."
        ".###########################."
        "#...........................#"
        "#...........................#"
        "#..#######..................#"
        "#..#######..................#"
        "#...........................#"
        "#...........................#"
        ".###########################."
    }
    {
        "............................."
        "............................."
        "............................."
        "............................."
        "........#############........"
        "..#.#..#.............#..#.#.."
        ".#.#...#.............#...#.#."
        ".#.#...#.####........#...#.#."
        ".#.#...#.####........#...#.#."
        "..#.#..#.............#..#.#.."
        ".......#.............#......."
        "........#############........"
        "............................."
        ".###########################."
        "#...........................#"
        "#...........................#"
        "#..#######..................#"
        "#..#######..................#"
        "#...........................#"
        "#...........................#"
        ".###########################."
    }
);
const FAN: Animation = animation!(
    120
    {
        "....#...."
        "....#...."
        "....#...."
        "....#...."
        "#########"
        "....#...."
        "....#...."
        "....#...."
        "....#...."
    }
    {
        "......#.."
        ".....##.."
        "##...#..."
        ".###.#..."
        "...###..."
        "...#.###."
        "...#...##"
        "..##....."
        "..#......"
    }
    {
        "#.......#"
        ".#.....#."
        "..#...#.."
        "...#.#..."
        "....#...."
        "...#.#..."
        "..#...#.."
        ".#.....#."
        "#.......#"
    }
    {
        "..#......"
        "..##....."
        "...#...##"
        "...#.###."
        "...###..."
        ".###.#..."
        "##...#..."
        ".....##.."
        "......#.."
    }
);
/// Digits that are smaller than ours, and a sign that ours do not have.
const SMALL: Font = Font::new(&[
    ('1', drawing!(".#." "##." ".#." ".#." "###")),
    ('2', drawing!("###" "..#" "###" "#.." "###")),
    ('8', drawing!("###" "#.#" "###" "#.#" "###")),
    ('x', drawing!("..." "#.#" ".#." "#.#" "...")),
]);

fn lines_and_circles(canvas: &mut Canvas<'_>) {
    for at in 0..=8 {
        canvas.line((2, 61), (2 + 7 * at, 2), Ink::Dark);
    }
    for radius in [2, 5, 9, 14] {
        canvas.circle(78, 16, radius, Ink::Dark);
    }
    // Only a part of it is there.
    canvas.disc(127, 63, 30, Ink::Dark);
    canvas.circle(127, 63, 36, Ink::Dark);
    for (at, radius) in [1, 2, 3, 5].into_iter().enumerate() {
        canvas.disc(66 + 9 * at as i32, 46, radius, Ink::Flip);
    }
}

fn triangles(canvas: &mut Canvas<'_>) {
    for (row, draw) in [Canvas::triangle, Canvas::filled_triangle].into_iter().enumerate() {
        let y = 4 + 30 * row as i32;
        draw(canvas, [(14, y), (2, y + 24), (26, y + 24)], Ink::Dark);
        draw(canvas, [(58, y + 12), (34, y), (34, y + 24)], Ink::Dark);
        draw(canvas, [(78, y + 24), (66, y), (90, y)], Ink::Dark);
        draw(canvas, [(98, y + 5), (124, y), (108, y + 24)], Ink::Dark);
    }
}

fn round_corners(canvas: &mut Canvas<'_>) {
    for (at, radius) in [0, 1, 3, 6, 99].into_iter().enumerate() {
        let area = Area::new(2 + 25 * at as i32, 2, 23, 28);
        canvas.round_frame(area, radius, Ink::Dark);
        canvas.round_box(Area { y: 33, ..area }, radius, Ink::Dark);
    }
}

fn bubbles(canvas: &mut Canvas<'_>) {
    for (area, toward, at, words) in [
        (Area::new(2, 6, 56, 20), Toward::Up, 14, "Up here"),
        (Area::new(70, 2, 54, 20), Toward::Down, 40, "Down"),
        (Area::new(8, 40, 50, 20), Toward::Left, 9, "Left"),
        (Area::new(68, 34, 52, 26), Toward::Right, 13, "Right"),
    ] {
        canvas.bubble(area, toward, at);
        canvas.write(words, area.x + area.width / 2, area.y + (area.height - 7) / 2, Align::Center, Weight::Regular);
    }
}

fn dimmed(canvas: &mut Canvas<'_>) {
    round_corners(canvas);
    canvas.dim(canvas.area());
    let over = canvas.area().center(92, 30);
    canvas.round_box(over.inset(-2, -2), 6, Ink::Clear);
    canvas.round_frame(over, 5, Ink::Dark);
    canvas.write("What comes over it", over.x + 46, over.y + 12, Align::Center, Weight::Regular);
}

fn turned(canvas: &mut Canvas<'_>) {
    let square = Area::new(2, 2, 60, 60);
    canvas.frame(square, Ink::Dark);
    for toward in Toward::ALL {
        let mut side = canvas.turned(square, toward);
        side.write("Turned", 30, 4, Align::Center, Weight::Bold);
        side.draw(&Icon::Gate.drawing(), 26, 14);
    }
    for (toward, at) in Toward::ALL.into_iter().zip(0..) {
        canvas.draw_turned(&Icon::Remote.drawing(), 68 + 14 * at, 4, toward);
    }
    canvas.scroll_bar(4, 6, 20);
    canvas.part(Area::new(68, 20, 52, 40)).scroll_bar_across(4, 6, 20);
}

fn inks(canvas: &mut Canvas<'_>) {
    canvas.fill(Area::new(2, 2, 60, 28), Ink::Dark);
    let mut clear = canvas.with_ink(Ink::Clear);
    clear.write("Clear", 6, 6, Align::Left, Weight::Bold);
    clear.write("on dark", 6, 17, Align::Left, Weight::Regular);
    clear.draw(&Icon::Star.drawing(), 48, 6);
    canvas.round_box(Area::new(66, 2, 30, 28), 4, Ink::Dark);
    canvas.with_ink(Ink::Flip).write("The other", 96, 12, Align::Center, Weight::Bold);
    for (key, at) in Key::ALL.into_iter().zip(0..) {
        canvas.draw(key.mark(), 4 + 14 * at, 38);
    }
    canvas.write_with(&SMALL, "128 x 2", 124, 38, Align::Right);
    for (line, at) in ["10.5  ok", " 9.75 no"].into_iter().zip(0..) {
        canvas.write(line, 4, 48 + 8 * at, Align::Left, Weight::Even);
    }
}

fn kinds_of_words(canvas: &mut Canvas<'_>) {
    let words = [
        Span::new("A text can have "),
        Span::new("bold").weight(Weight::Bold),
        Span::new(" words, a "),
        Span::new("code_01").weight(Weight::Even),
        Span::new(" with one width, and a "),
        Span::new("HOLD").inverted(),
        Span::new(" to be seen first."),
    ];
    let mut area = canvas.area().inset(2, 1);
    let taken = canvas.write_spans(&words, area, Align::Left);
    area.take_top(taken * LINE + 2);
    canvas.write_spans(&[Span::new("In the middle, "), Span::new("too").inverted()], area, Align::Center);
}

fn in_a_message(canvas: &mut Canvas<'_>) {
    let message =
        Message { picture: Picture::Moving(CARD), heading: "Hold the card", body: "to the back", progress: None };
    View::new("Read a card", Content::Message(message)).draw(canvas);
}

fn in_a_row(canvas: &mut Canvas<'_>) {
    const NAMES: [&str; 3] = ["Fan", "Another fan", "Settings"];
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let row = Row::new(NAMES[at], Action::press("Open"));
        show(if at < 2 { row.animation(FAN) } else { row.icon(Icon::Settings) });
    };
    View::new("Apps", Content::List(List { count: NAMES.len(), selected: 1, row: &row, empty: None })).draw(canvas);
}

fn on_a_canvas(canvas: &mut Canvas<'_>) {
    const POST: Drawing = drawing!("#" "#" "#" "#" "#" "#" "#" "#" "#" "#" "#" "#");
    canvas.fill(Area::new(0, 56, 128, 1), Ink::Dark);
    for x in [24, 60, 96] {
        canvas.draw(&POST, x + 4, 44);
        canvas.play(&FAN, x, 35);
    }
}
