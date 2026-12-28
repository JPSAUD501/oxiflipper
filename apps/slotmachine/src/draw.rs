// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, ROW, Weight, drawing};
use oxiflipper_kit::{Language, Mark, draw_foot};
use oxiflipper_table::GAME;

use crate::{
    SlotMachine,
    game::{PARTS, PITCH, REELS, STEPS, Symbol, turned},
    words::WORDS,
};

const COIN: Drawing = drawing!("..###.." ".#...#." "#..#..#" "#..#..#" "#..#..#" ".#...#." "..###..");
/// A window for a reel, with its edge.
const WINDOW: Area = Area::new(0, 0, 26, 26);
const SYMBOL: i32 = 18;

pub fn draw(app: &SlotMachine, language: Language, canvas: &mut Canvas<'_>) {
    let (words, game) = (WORDS.of(language), GAME.of(language));
    let is_portrait = canvas.is_portrait();
    let mut bet = Line::from_format(format_args!("{} {}", words.bet, app.game.bet));
    if is_portrait && Weight::Regular.width(bet.as_str()) > canvas.width() - ROW {
        // A high one goes without its word.
        bet = Line::from_format(format_args!("{}", app.game.bet));
    }
    let foot = match app.turning {
        Some(_) => draw_foot(canvas, &[(Mark::Ok, words.stop)]),
        None if app.is_over() => draw_foot(canvas, &[(Mark::Ok, game.new_game)]),
        None => draw_foot(canvas, &[(Mark::UpDown, bet.as_str()), (Mark::Ok, words.spin)]),
    };
    let mut room = Area { height: foot, ..canvas.area() };

    let money = Line::from_format(format_args!("{}", app.shown_money() / PARTS));
    let best = Line::from_format(format_args!("{} {}", game.best, app.best));
    let head = room.take_top(ROW);
    let width = COIN.width() + 3 + Weight::Bold.width(money.as_str());
    let x = if is_portrait { (head.width - width) / 2 } else { 2 };
    canvas.draw(&COIN, x, 2);
    canvas.write(money.as_str(), x + COIN.width() + 3, 2, Align::Left, Weight::Bold);
    let best_width = Weight::Regular.width(best.as_str());
    if is_portrait {
        let line = room.take_top(LINE);
        // It is in the list too, where it always fits.
        if best_width <= line.width {
            canvas.write(best.as_str(), line.width / 2, line.y + 1, Align::Center, Weight::Regular);
        }
    } else if 2 + width + LINE + best_width + 2 <= head.width {
        canvas.write(best.as_str(), head.width - 2, 2, Align::Right, Weight::Regular);
    }

    let (across, down) = if is_portrait { (2, 2) } else { (REELS as i32, 1) };
    let air = 3;
    let height = down * (WINDOW.height + air) - air;
    room.take_top(2);
    let windows = Area { height, ..room }.center(across * (WINDOW.width + air) - air, height);
    for at in 0..REELS {
        let (column, row) = (at as i32 % across, at as i32 / across);
        let x = windows.x + column * (WINDOW.width + air);
        let y = windows.y + row * (WINDOW.height + air);
        draw_reel(app, at, canvas, Area { x, y, ..WINDOW });
    }
    room.take_top(height + 1);
    let Some(said) = app.says(language, if is_portrait { '\n' } else { ' ' }) else { return };
    let weight = if app.has_news() { Weight::Bold } else { Weight::Regular };
    room.take_top(if is_portrait { 3 } else { 1 });
    canvas.write_lines(said.as_str(), room.inset(1, 0), Align::Center, weight);
}

fn draw_reel(app: &SlotMachine, at: usize, canvas: &mut Canvas<'_>, window: Area) {
    canvas.outline(window);
    let inner = window.inset(1, 1);
    let glass = &mut canvas.part(inner);
    let middle = (inner.width - SYMBOL) / 2;
    let is_shut = app.spin.as_ref().is_some_and(|spin| spin.reels[at].is_none());
    if is_shut {
        for y in (1..inner.height).step_by(3) {
            glass.fill(Area::new(0, y, inner.width, 1), Ink::Dark);
        }
        return;
    }
    let Some(time) = app.turning else {
        glass.draw(symbol(app.reels[at]), middle, middle);
        if app.spin.as_ref().is_some_and(|spin| spin.has_won(at)) {
            glass.fill(glass.area(), Ink::Flip);
        }
        return;
    };
    let way = turned(at, time);
    for step in [way / PITCH, way / PITCH + 1] {
        glass.draw(symbol(on_reel(app, at, step)), middle, middle + way - step * PITCH);
    }
}

/// What is on the reel this many steps on. It starts with what was there, and ends with what the spin gave.
fn on_reel(app: &SlotMachine, at: usize, step: i32) -> Symbol {
    if step == 0 {
        return app.before[at];
    }
    let last = Symbol::ALL.iter().position(|symbol| *symbol == app.reels[at]).unwrap_or(0) as i32;
    Symbol::ALL[(last + STEPS - step).rem_euclid(Symbol::ALL.len() as i32) as usize]
}

const fn symbol(symbol: Symbol) -> &'static Drawing<'static> {
    match symbol {
        Symbol::PlainTwo => {
            const {
                &drawing!(
                    ".................."
                    ".................."
                    ".################."
                    "#................#"
                    "#................#"
                    "#.........###....#"
                    "#........#...#...#"
                    "#..#...#.....#...#"
                    "#...#.#....##....#"
                    "#....#....#......#"
                    "#...#.#..#.......#"
                    "#..#...#.#####...#"
                    "#................#"
                    "#................#"
                    "#................#"
                    ".################."
                    ".................."
                    ".................."
                )
            }
        }
        Symbol::DarkTwo => {
            const {
                &drawing!(
                    ".................."
                    ".................."
                    ".################."
                    "##################"
                    "##################"
                    "##########...#####"
                    "#########.###.####"
                    "###.###.#####.####"
                    "####.#.####..#####"
                    "#####.####.#######"
                    "####.#.##.########"
                    "###.###.#.....####"
                    "##################"
                    "##################"
                    "##################"
                    ".################."
                    ".................."
                    ".................."
                )
            }
        }
        Symbol::Three => {
            const {
                &drawing!(
                    "##################"
                    "#................#"
                    "#................#"
                    "#................#"
                    "#.........###....#"
                    "#........#...#...#"
                    "#..#...#.....#...#"
                    "#...#.#....##....#"
                    "#....#.......#...#"
                    ".#..#.#..#...#..#."
                    ".#.#...#..###...#."
                    "..#............#.."
                    "...#..........#..."
                    "....#........#...."
                    ".....#......#....."
                    "......#....#......"
                    ".......#..#......."
                    "........##........"
                )
            }
        }
        Symbol::Four => {
            const {
                &drawing!(
                    ".....########....."
                    "....##......##...."
                    "...##........##..."
                    "..##..........##.."
                    ".##............##."
                    "##..............##"
                    "#...........#....#"
                    "#..........##....#"
                    "#..#...#..#.#....#"
                    "#...#.#..#..#....#"
                    "#....#...#####...#"
                    "#...#.#.....#....#"
                    "##.#...#....#...##"
                    ".##............##."
                    "..##..........##.."
                    "...##........##..."
                    "....##......##...."
                    ".....########....."
                )
            }
        }
        Symbol::Five => {
            const {
                &drawing!(
                    ".................."
                    "#.......##.......#"
                    "##.....####.....##"
                    "#.#...#....#...#.#"
                    "#..#.#......#.#..#"
                    "#...#........#...#"
                    "#................#"
                    "#........#####...#"
                    "#........#.......#"
                    "#..#...#.####....#"
                    "#...#.#......#...#"
                    "#....#.......#...#"
                    "#...#.#..#...#...#"
                    "#..#...#..###....#"
                    "#................#"
                    "#................#"
                    "##################"
                    ".................."
                )
            }
        }
    }
}
