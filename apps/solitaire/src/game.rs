// SPDX-License-Identifier: GPL-3.0-only

//! The rules, and where the keys go. They follow those of Momentum's app, but for what is a mistake there: an ace goes
//! on a two, a king only goes on an empty column, and nobody changes the order of the waste by drawing with a card in
//! the hand. A card that is left on top of its column also turns by itself.

use oxiflipper_cards::{Card, Deck, Pile, Rank, Suit};
use oxiflipper_design::Key;

pub const COLUMNS: usize = 7;
pub const HOMES: usize = 4;
/// How many cards go to the columns, one more in each.
pub const DEALT: usize = 28;

/// The most that are under a column, and a whole suit on them.
const MOST: usize = COLUMNS - 1 + 13;

#[derive(Clone, Copy)]
pub struct Column {
    pub cards: Pile<MOST>,
    /// How many of them, from the bottom, are still face down.
    pub hidden: usize,
}

/// What the cards in the hand came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Stock,
    Waste,
    Column(usize),
}

/// What the cursor is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Stock,
    Waste,
    Home(usize),
    Column(usize),
}

/// The cursor keeps its column when it goes to the top row and back.
#[derive(Clone, Copy)]
pub struct Cursor {
    column: usize,
    is_on_top: bool,
    /// How many cards of a column it holds, from the last one.
    pub depth: usize,
}

/// What a key did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did {
    Done,
    /// The rules do not have it.
    Refused,
    /// The person asked for the rest to be done by itself.
    Finish,
}

#[derive(Clone, Copy)]
pub struct Table {
    /// The next one to draw is the last.
    pub stock: Pile<24>,
    pub waste: Pile<24>,
    /// The highest card of each. Those under it are the ones of its suit.
    pub homes: [Option<Card>; HOMES],
    pub columns: [Column; COLUMNS],
    pub hand: Pile<13>,
    /// Where the hand goes when nothing else takes it.
    from: Source,
    pub cursor: Cursor,
}

impl Column {
    pub const EMPTY: Self = Self { cards: Pile::EMPTY, hidden: 0 };

    fn exposed(&self) -> usize {
        self.cards.len() - self.hidden
    }
}

impl Cursor {
    pub const START: Self = Self { column: 0, is_on_top: true, depth: 1 };

    pub const fn place(self) -> Place {
        match self {
            Self { column, is_on_top: false, .. } => Place::Column(column),
            Self { column: 0, .. } => Place::Stock,
            // Nothing is over the third column, and the cursor does not stop there.
            Self { column: 1 | 2, .. } => Place::Waste,
            Self { column, .. } => Place::Home(column - 3),
        }
    }

    /// Nothing is between the waste and the first home.
    fn step_over_the_gap(&mut self, to: usize) {
        if self.is_on_top && self.column == 2 {
            self.column = to;
        }
    }
}

impl Table {
    pub const EMPTY: Self = Self {
        stock: Pile::EMPTY,
        waste: Pile::EMPTY,
        homes: [None; HOMES],
        columns: [Column::EMPTY; COLUMNS],
        hand: Pile::EMPTY,
        from: Source::Waste,
        cursor: Cursor::START,
    };

    pub fn deal(mut deck: Deck) -> Self {
        let mut table = Self::EMPTY;
        for (at, column) in table.columns.iter_mut().enumerate() {
            column.hidden = at;
            (0..=at).for_each(|_| _ = deck.deal().map(|card| column.cards.push(card)));
        }
        let mut rest = Pile::<24>::EMPTY;
        while let Some(card) = deck.deal() {
            rest.push(card);
        }
        while let Some(card) = rest.pop() {
            table.stock.push(card);
        }
        table
    }

    pub fn press(&mut self, key: Key) -> Did {
        let place = self.cursor.place();
        let cursor = &mut self.cursor;
        match (key, place) {
            (Key::Left, _) => {
                (cursor.column, cursor.depth) = (cursor.column.saturating_sub(1), 1);
                cursor.step_over_the_gap(1);
            }
            (Key::Right, _) => {
                (cursor.column, cursor.depth) = ((cursor.column + 1).min(COLUMNS - 1), 1);
                cursor.step_over_the_gap(3);
            }
            (Key::Up, Place::Column(column)) => {
                if self.hand.is_empty() && cursor.depth < self.columns[column].exposed() {
                    cursor.depth += 1;
                } else {
                    self.rise();
                }
            }
            (Key::Down, Place::Column(_)) => cursor.depth = (cursor.depth - 1).max(1),
            (Key::Down, _) => (cursor.is_on_top, cursor.depth) = (false, 1),
            (Key::Ok, _) => return self.use_place(place),
            (Key::Up | Key::Back, _) => {}
        }
        Did::Done
    }

    /// The key is still down. What it did as it went down is done already.
    pub fn hold(&mut self, key: Key) -> Did {
        let cursor = &mut self.cursor;
        match key {
            Key::Left => (cursor.column, cursor.depth) = (0, 1),
            Key::Right => (cursor.column, cursor.depth) = (COLUMNS - 1, 1),
            Key::Up => self.rise(),
            Key::Down => (cursor.is_on_top, cursor.depth) = (false, 1),
            Key::Ok if self.can_finish() => {
                self.put_back();
                return Did::Finish;
            }
            // It was not held for a card.
            Key::Ok if self.hand.is_empty() => {}
            Key::Ok => {
                let home = self.hand.first().and_then(|card| self.home_for(*card));
                let Some(home) = home.filter(|_| self.hand.len() == 1) else { return Did::Refused };
                self.homes[home] = self.hand.pop();
                self.turn_cards();
            }
            Key::Back => {}
        }
        Did::Done
    }

    fn rise(&mut self) {
        (self.cursor.is_on_top, self.cursor.depth) = (true, 1);
        self.cursor.step_over_the_gap(1);
    }

    fn use_place(&mut self, place: Place) -> Did {
        let is_free = self.hand.is_empty();
        let is_done = match place {
            Place::Stock if !is_free => false,
            Place::Stock => match self.stock.pop() {
                Some(card) => self.waste.push(card),
                None => {
                    while let Some(card) = self.waste.pop() {
                        self.stock.push(card);
                    }
                    !self.stock.is_empty()
                }
            },
            Place::Waste | Place::Column(_) if is_free => self.pick_up(place),
            Place::Waste => self.from == Source::Waste && self.put_back(),
            Place::Home(home) => match self.hand[..] {
                [card] if goes_home(card, self.homes[home]) => {
                    self.homes[home] = self.hand.pop();
                    true
                }
                _ => false,
            },
            Place::Column(column) => {
                let is_fit = goes_on(self.hand[0], self.columns[column].cards.last().copied());
                if self.from == Source::Column(column) {
                    self.put_back()
                } else {
                    is_fit && self.hand.give(self.hand.len(), &mut self.columns[column].cards)
                }
            }
        };
        self.turn_cards();
        // With no more to do, it is no mistake to ask an empty place for a card.
        let is_harmless = is_free && matches!(place, Place::Stock | Place::Column(_)) && self.can_finish();
        if is_done || is_harmless { Did::Done } else { Did::Refused }
    }

    fn pick_up(&mut self, place: Place) -> bool {
        match place {
            Place::Column(column) => {
                let depth = self.cursor.depth.min(self.columns[column].exposed());
                self.columns[column].cards.give(depth, &mut self.hand);
                self.from = Source::Column(column);
            }
            _ => {
                self.waste.give(1, &mut self.hand);
                self.from = Source::Waste;
            }
        }
        self.cursor.depth = 1;
        !self.hand.is_empty()
    }

    /// Whatever is in the hand goes where it was.
    pub fn put_back(&mut self) -> bool {
        let count = self.hand.len();
        match self.from {
            Source::Column(column) => self.hand.give(count, &mut self.columns[column].cards),
            Source::Waste | Source::Stock => self.hand.give(count, &mut self.waste),
        }
    }

    /// The hand found a place, so what was under its cards can be seen.
    fn turn_cards(&mut self) {
        if self.hand.is_empty() {
            for column in &mut self.columns {
                column.hidden = column.hidden.min(column.cards.len().saturating_sub(1));
            }
        }
    }

    fn home_for(&self, card: Card) -> Option<usize> {
        self.homes.iter().position(|top| goes_home(card, *top))
    }

    /// Every card can be seen, or drawn, so the rest is only work.
    pub fn can_finish(&self) -> bool {
        !self.is_solved() && self.columns.iter().all(|column| column.hidden == 0)
    }

    pub fn is_solved(&self) -> bool {
        self.homes.iter().all(|top| top.is_some_and(|card| card.rank == Rank::King))
    }

    /// Takes the lowest card that is not home yet from wherever it is, and says which home it is for. It is on its way
    /// until it is put there.
    pub fn take_next(&mut self) -> Option<(Card, Source, usize)> {
        let is_missing = |suit: &Suit| !self.homes.iter().flatten().any(|top| top.suit == *suit);
        let aces = Suit::ALL.into_iter().filter(is_missing).map(|suit| Card::new(Rank::Ace, suit));
        let others = self.homes.iter().flatten().filter_map(|top| Some(Card::new(top.rank.next()?, top.suit)));
        let card = aces.chain(others).min_by_key(|card| card.rank)?;
        let home = self.home_for(card)?;
        let at = |cards: &[Card]| cards.iter().position(|other| *other == card);
        if let Some(at) = at(&self.stock) {
            return Some((self.stock.remove(at)?, Source::Stock, home));
        }
        if let Some(at) = at(&self.waste) {
            return Some((self.waste.remove(at)?, Source::Waste, home));
        }
        let (column, at) =
            self.columns.iter().enumerate().find_map(|(place, column)| Some((place, at(&column.cards)?)))?;
        Some((self.columns[column].cards.remove(at)?, Source::Column(column), home))
    }

    /// Whether each of the 52 cards is there once, which nothing says of a table from a file.
    pub fn is_whole(&self) -> bool {
        let mut seen = 0_u64;
        let mut count = 0;
        let mut see = |card: Card| {
            seen |= 1 << card.place();
            count += 1;
        };
        let columns = self.columns.iter().flat_map(|column| column.cards.iter());
        self.stock.iter().chain(self.waste.iter()).chain(self.hand.iter()).chain(columns).for_each(|card| see(*card));
        for top in self.homes.iter().flatten() {
            Rank::ALL.into_iter().filter(|rank| *rank <= top.rank).for_each(|rank| see(Card::new(rank, top.suit)));
        }
        let is_shown = |column: &Column| column.hidden < column.cards.len().max(1);
        count == 52 && seen.count_ones() == 52 && self.columns.iter().all(is_shown)
    }
}

/// Whether a card goes on this one in a column. The first of an empty one is a king.
pub fn goes_on(card: Card, last: Option<Card>) -> bool {
    match last {
        Some(last) => card.suit.is_red() != last.suit.is_red() && card.rank.next() == Some(last.rank),
        None => card.rank == Rank::King,
    }
}

/// Whether it is the next one of its suit there. Any suit can begin.
pub fn goes_home(card: Card, top: Option<Card>) -> bool {
    match top {
        Some(top) => card.suit == top.suit && top.rank.next() == Some(card.rank),
        None => card.rank == Rank::Ace,
    }
}

#[cfg(test)]
mod tests;
