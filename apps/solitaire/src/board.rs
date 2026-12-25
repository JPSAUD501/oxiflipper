// SPDX-License-Identifier: GPL-3.0-only

//! Where everything is on the display, and the picture of it. The columns begin under the top row, as in Momentum. In
//! landscape a card says its rank and its suit side by side, and in portrait one under the other, so that all seven
//! columns have room in both.

use oxiflipper_cards::{Card, Face, Look, draw, draw_place};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Weight, drawing, wrap};

use crate::game::{Column, DEALT, Place, Source, Table};

/// The most cards that one column shows, the ones in the hand with them.
const MOST: usize = 19 + 13;
/// How much is seen of a card that is face down, or that has no room for more. It is less when even that is too much.
const SLIVER: i32 = 2;
/// How far the cards in the hand are over the pile that they are held to.
const LIFTED: i32 = 4;

const AGAIN: Drawing = drawing!("..#..." ".#####" "#.#..#" "#....#" "#....#" ".####.");

/// Something that is on its way over the table.
#[derive(Clone, Copy)]
pub enum Flight {
    /// The first cards go to their columns: how many are there, and how far the next one is, from 0 to 255.
    Dealing { dealt: usize, way: i32 },
    /// This one goes home, by itself.
    Home { card: Card, from: Source, home: usize, way: i32 },
}

#[derive(Clone, Copy)]
pub struct Board {
    pub look: Look,
    /// From one column to the next. They share a line.
    pitch: i32,
    pub width: i32,
    pub height: i32,
}

/// The cards of a column, from the bottom, and which of them are turned over.
struct Shown<'a> {
    column: &'a [Card],
    hidden: usize,
    hand: &'a [Card],
    /// The first one that the cursor holds.
    selected: usize,
}

impl Board {
    pub const fn new(is_tall: bool) -> Self {
        let (look, width, height) = if is_tall { (Look::Tall, 64, 128) } else { (Look::Wide, 128, 64) };
        Self { look, pitch: look.width() - 1, width, height }
    }

    /// The columns begin here.
    const fn table(self) -> i32 {
        self.look.height() + 1
    }

    const fn on_top(self, column: usize) -> Area {
        Area::new(column as i32 * self.pitch, 0, self.look.width(), self.look.height())
    }

    pub const fn home(self, home: usize) -> Area {
        self.on_top(home + 3)
    }

    /// How tall the last card of a column is, when it has the room.
    pub const fn whole(self) -> i32 {
        match self.look {
            Look::Wide => 20,
            Look::Tall | Look::Large => self.look.height(),
        }
    }

    /// How far each card of a column is from the next one. The ones that matter most are first to be seen: what the
    /// cursor holds, the first that is not face down, and then from the last one up.
    fn steps(self, shown: &Shown<'_>) -> [i32; MOST] {
        let count = shown.count();
        let covered = count.saturating_sub(1);
        let room = self.height - self.table() - self.look.height();
        let sliver = if SLIVER * covered as i32 > room / 2 { 1 } else { SLIVER };
        let mut steps = [sliver; MOST];
        let exposed = covered.saturating_sub(shown.hidden) as i32;
        let spare = room - sliver * covered as i32;
        let (whole, less) = match self.look {
            Look::Tall => (17, 9),
            Look::Wide | Look::Large => (10, 9),
        };
        let step = if exposed * (whole - sliver) <= spare { whole } else { less };
        let mut left = spare / (step - sliver);
        let first = [shown.selected, shown.hidden].into_iter();
        for at in first.chain((shown.hidden..covered).rev()) {
            if left > 0 && at >= shown.hidden && at < covered && steps[at] != step {
                (steps[at], left) = (step, left - 1);
            }
        }
        steps
    }

    fn draw_column(self, column: usize, shown: &Shown<'_>, canvas: &mut Canvas<'_>) {
        let steps = self.steps(shown);
        let (x, mut y) = (column as i32 * self.pitch, self.table());
        for (at, card) in shown.column.iter().chain(shown.hand).enumerate() {
            let face = if at < shown.hidden { Face::Down } else { Face::Up(*card) };
            let area = Area::new(x, y, self.look.width(), self.whole().min(self.height - y));
            draw(canvas, area, face, self.look);
            if at >= shown.selected {
                let height = if at + 1 < shown.count() { steps[at] } else { area.height };
                invert(Area { height, ..area }, at + 1 < shown.count(), canvas);
            }
            if steps[at] == 1 && at % 2 == 1 {
                // Lines with nothing between them would be a black block, which is what a selected card looks like.
                canvas.fill(Area::new(x + 1, y, self.look.width() - 2, 1), Ink::Clear);
            }
            y += steps[at];
        }
    }

    fn draw_pile(self, area: Area, card: Option<Face>, is_selected: bool, canvas: &mut Canvas<'_>) {
        match card {
            Some(face) => draw(canvas, area, face, self.look),
            None => draw_place(canvas, area),
        }
        if is_selected {
            canvas.select(area);
        }
    }

    pub fn draw(self, table: &Table, flight: Option<Flight>, canvas: &mut Canvas<'_>) {
        let place = flight.is_none().then(|| table.cursor.place());
        let is_free = table.hand.is_empty();
        let stock = table.stock.last().map(|_| Face::Down);
        self.draw_pile(self.on_top(0), stock, place == Some(Place::Stock), canvas);
        if table.stock.is_empty() && !table.waste.is_empty() {
            let area = self.on_top(0).center(AGAIN.width(), AGAIN.height());
            draw_over(&AGAIN, area, place == Some(Place::Stock), canvas);
        }
        let waste = table.waste.last().map(|card| Face::Up(*card));
        self.draw_pile(self.on_top(1), waste, place == Some(Place::Waste), canvas);
        for (home, card) in table.homes.iter().enumerate() {
            let card = card.map(Face::Up);
            self.draw_pile(self.home(home), card, place == Some(Place::Home(home)), canvas);
        }
        for (at, column) in table.columns.iter().enumerate() {
            let is_here = place == Some(Place::Column(at));
            let hand: &[Card] = if is_here { &table.hand } else { &[] };
            let (cards, hidden) = dealt(column, at, flight);
            let selected = match () {
                () if !is_here => usize::MAX,
                () if is_free => cards.len().saturating_sub(table.cursor.depth),
                () => cards.len(),
            };
            if cards.is_empty() && hand.is_empty() {
                let area = Area { y: self.table(), ..self.on_top(at) };
                self.draw_pile(area, None, is_here, canvas);
            } else {
                self.draw_column(at, &Shown { column: cards, hidden, hand, selected }, canvas);
            }
        }
        if let Some(place) = place
            && !matches!(place, Place::Column(_))
        {
            self.draw_hand(table, place, canvas);
        }
        if let Some(flight) = flight {
            self.draw_flight(table, flight, canvas);
        }
    }

    /// Over a pile of the top row, all of the hand is a little lower.
    fn draw_hand(self, table: &Table, place: Place, canvas: &mut Canvas<'_>) {
        let column = match place {
            Place::Stock | Place::Column(_) => 0,
            Place::Waste => 1,
            Place::Home(home) => home + 3,
        };
        let area = self.on_top(column);
        for (at, card) in table.hand.iter().enumerate() {
            let area = Area { y: LIFTED + at as i32 * (self.look.height() - 1), ..area };
            draw(canvas, area, Face::Up(*card), self.look);
            canvas.select(area);
        }
    }

    fn draw_flight(self, table: &Table, flight: Flight, canvas: &mut Canvas<'_>) {
        let (face, from, to, way) = match flight {
            Flight::Dealing { dealt: DEALT.., .. } => return,
            Flight::Dealing { dealt, way } => {
                let column = column_of(dealt);
                let y = self.table() + SLIVER * (dealt - before(column)) as i32;
                (Face::Down, self.on_top(0), Area { y, ..self.on_top(column) }, way)
            }
            Flight::Home { card, from, home, way } => {
                let from = match from {
                    Source::Stock => self.on_top(0),
                    Source::Waste => self.on_top(1),
                    Source::Column(column) => {
                        let left = &table.columns[column];
                        let shown = Shown { column: &left.cards, hidden: 0, hand: &[], selected: usize::MAX };
                        let y: i32 = self.steps(&shown)[..left.cards.len()].iter().sum();
                        Area { y: self.table() + y, ..self.on_top(column) }
                    }
                };
                (Face::Up(card), from, self.home(home), way)
            }
        };
        let between = |from: i32, to: i32| from + (to - from) * way / 256;
        let area = Area { x: between(from.x, to.x), y: between(from.y, to.y), ..to };
        draw(canvas, area, face, self.look);
    }

    /// What a held OK does now, over the end of the columns.
    pub fn draw_hint(self, words: &str, canvas: &mut Canvas<'_>) {
        let lines = || wrap(words, self.width - 6, Weight::Regular);
        let height = lines().count() as i32 * LINE + 2;
        let area = Area::new(0, self.height - height, self.width, height);
        canvas.fill(area, Ink::Clear);
        for (at, line) in lines().enumerate() {
            let y = area.y + 1 + at as i32 * LINE;
            canvas.write(line, self.width / 2, y, Align::Center, Weight::Regular);
        }
        canvas.fill(area, Ink::Flip);
    }
}

impl Shown<'_> {
    fn count(&self) -> usize {
        self.column.len() + self.hand.len()
    }
}

/// Turns the part of a card that is in sight. Of one under another it is open at the end.
fn invert(area: Area, is_covered: bool, canvas: &mut Canvas<'_>) {
    if is_covered {
        canvas.fill(Area::new(area.x + 1, area.y, area.width - 2, 1), Ink::Flip);
        canvas.fill(Area { y: area.y + 1, height: area.height - 1, ..area }, Ink::Flip);
    } else {
        canvas.select(area);
    }
}

fn draw_over(drawing: &Drawing, area: Area, is_dark: bool, canvas: &mut Canvas<'_>) {
    for (x, y) in drawing.dots() {
        canvas.dot(area.x + x, area.y + y, if is_dark { Ink::Clear } else { Ink::Dark });
    }
}

/// How many cards are dealt before the first of this column.
const fn before(column: usize) -> usize {
    column * (column + 1) / 2
}

/// The column that this card is dealt to.
fn column_of(card: usize) -> usize {
    (0..).take_while(|column| before(*column) <= card).last().unwrap_or(0)
}

/// The cards of a column that are there already, and how many of them are face down.
fn dealt(column: &Column, at: usize, flight: Option<Flight>) -> (&[Card], usize) {
    let Some(Flight::Dealing { dealt, .. }) = flight else { return (&column.cards, column.hidden) };
    let count = dealt.saturating_sub(before(at)).min(column.cards.len());
    (&column.cards[..count], if count == column.cards.len() { column.hidden } else { count })
}
